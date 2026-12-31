//! System-wide mode: every IPv4 TCP and UDP flow entering the TUN is re-sent over a pinned adapter.
use crate::{autopause::AutoPause, control, limit::Limiter, sched::{now, Flow, Sched}, socks, tun_linux};
use ipstack::{IpStack, IpStackConfig, IpStackStream, IpStackUdpStream};
use std::io;
use std::net::SocketAddr;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const MTU: u16 = 1500;

extern "C" {
    fn setsockopt(fd: i32, level: i32, name: i32, val: *const u8, len: u32) -> i32;
}

async fn copy(mut r: impl AsyncRead + Unpin, mut w: impl AsyncWrite + Unpin, flow: Flow,
    bytes: Arc<AtomicU64>, limit: Arc<Limiter>, dir: usize) -> io::Result<()> {
    let mut buf = vec![0; 64 * 1024];
    loop {
        let max = limit.chunk().min(buf.len());
        let n = r.read(&mut buf[..max]).await?;
        if n == 0 { break; }
        bytes.fetch_add(n as u64, SeqCst);
        let _ = flow.try_update(SeqCst, SeqCst, |v| (v != 0).then(now));
        tokio::time::sleep(limit.reserve(dir, n)).await;
        w.write_all(&buf[..n]).await?;
    }
    flow.store(0, SeqCst);
    w.shutdown().await
}

async fn udp(mut app: IpStackUdpStream, sched: Arc<Mutex<Sched>>) -> io::Result<()> {
    let to: SocketAddr = app.peer_addr();
    let f = to.is_ipv6() as usize;
    let port = app.local_addr().port();
    let picked = {
        let mut s = sched.lock().unwrap();
        // A game's new socket stays on the link the game already uses.
        let others = s.game_link(port).map(|keep| s.slots.iter().map(|x| x.index).filter(|&i| i != keep).collect::<Vec<_>>());
        s.pick(f, &others.unwrap_or_default())
    };
    let Some((index, flow, bytes, limit)) = picked else { return Ok(()) };
    let (started, mut packets, mut small, mut total) = (std::time::Instant::now(), 0u64, 0u64, 0u64);
    let sock = std::net::UdpSocket::bind(if f == 1 { "[::]:0" } else { "0.0.0.0:0" })?;
    // SAFETY: valid fd and a 4-byte option value (SOL_SOCKET, SO_BINDTOIFINDEX).
    if unsafe { setsockopt(sock.as_raw_fd(), 1, 62, index.to_ne_bytes().as_ptr(), 4) } != 0 {
        return Err(io::Error::last_os_error());
    }
    sock.connect(to)?;
    sock.set_nonblocking(true)?;
    let sock = tokio::net::UdpSocket::from_std(sock)?;
    let (mut up, mut down) = (vec![0; 65535], vec![0; 65535]);
    loop {
        let idle = tokio::time::sleep(Duration::from_secs(60));
        let (n, dir) = tokio::select! {
            r = app.read(&mut up) => (r?, 0),
            r = sock.recv(&mut down) => (r?, 1),
            _ = idle => break,
        };
        if n == 0 && dir == 0 { break; }
        (packets, small, total) = (packets + 1, small + (n < 512) as u64, total + n as u64);
        let secs = started.elapsed().as_secs_f64();
        // Steady, small packets under 1 Mbit/s: a game or a call.
        if secs >= 5.0 && packets as f64 / secs >= 5.0 && small * 2 >= packets && total as f64 * 8.0 / secs < 1e6 {
            sched.lock().unwrap().saw_game(port, index);
        }
        bytes.fetch_add(n as u64, SeqCst);
        let _ = flow.try_update(SeqCst, SeqCst, |v| (v != 0).then(now));
        tokio::time::sleep(limit.reserve(dir, n)).await;
        if dir == 0 { sock.send(&up[..n]).await?; } else { app.write_all(&down[..n]).await?; }
    }
    Ok(())
}

pub async fn run(sched: Arc<Mutex<Sched>>) -> io::Result<()> {
    let mut config = tun::Configuration::default();
    config.tun_name("netuner").mtu(MTU).up();
    let device = tun::create_as_async(&config).map_err(io::Error::other)?;
    let mut stack_config = IpStackConfig::default();
    stack_config.mtu_unchecked(MTU);
    let mut stack = IpStack::new(stack_config, device);
    // Routes go in last, so traffic is only captured once something can forward it.
    tun_linux::configure(tun_linux::pick_net(&[]), false)?;
    println!("netuner: on. Press Ctrl+C to quit.");
    let (mut on, mut since) = (true, std::time::Instant::now());
    let mut timer = tokio::time::interval(Duration::from_millis(250));
    let (mut auto, mut auto_enabled, mut user_off) = (AutoPause::new(), true, false);
    let mut checked = std::time::Instant::now();
    let (mut v6, mut v6_checked) = (tun_linux::V6::Direct, std::time::Instant::now());
    tun_linux::set_v6(tun_linux::V6::Direct); // left over from a run that was killed
    loop {
        let stream = tokio::select! {
            s = stack.accept() => s.map_err(io::Error::other)?,
            _ = timer.tick() => {
                if control::take("quit") { break; }
                let mut want = on;
                if control::take("off") { (want, user_off) = (false, true); auto.set_by_user(false); }
                if control::take("on") { (want, user_off) = (true, false); auto.set_by_user(true); }
                if control::take("auto-off") { auto_enabled = false; want = !user_off; }
                if control::take("auto-on") {
                    (auto_enabled, auto) = (true, AutoPause::new());
                    auto.set_by_user(!user_off);
                }
                if auto_enabled && checked.elapsed() >= Duration::from_secs(1) {
                    checked = std::time::Instant::now();
                    let (links, traffic) = sched.lock().unwrap().activity();
                    auto.update(checked, links, traffic);
                    want = auto.merging;
                }
                if want != on {
                    if want { tun_linux::configure(tun_linux::pick_net(&[]), false)?; since = std::time::Instant::now(); }
                    else { tun_linux::cleanup(); }
                    on = want;
                }
                if !on { v6 = tun_linux::V6::Direct; } // cleanup() removed the routes
                else if v6_checked.elapsed() >= Duration::from_secs(1) {
                    v6_checked = std::time::Instant::now();
                    let want_v6 = {
                        let s = sched.lock().unwrap();
                        let any = s.snapshot().iter().any(|row| row.3 == crate::sched::State::Up);
                        match (any, crate::settings::on("all_adapters") && !s.v6_covers_all()) {
                            (false, _) => tun_linux::V6::Direct,
                            (true, true) => tun_linux::V6::Blocked,
                            (true, false) => tun_linux::V6::Captured,
                        }
                    };
                    if want_v6 != v6 { tun_linux::set_v6(want_v6); v6 = want_v6; }
                }
                control::publish(on.then(|| format!("netuner is ON (tun, pid {}, up {}s)\nIPv6: {v6:?}\n{}",
                    std::process::id(), since.elapsed().as_secs(), sched.lock().unwrap().report())), auto_enabled);
                continue;
            }
            _ = tokio::signal::ctrl_c() => break,
        };
        let sched = sched.clone();
        match stream {
            IpStackStream::Tcp(app) => {
                tokio::spawn(async move {
                    let to = app.peer_addr();
                    let dialed = tokio::task::spawn_blocking(move || socks::dial(&sched, &to.ip().to_string(), to.port())).await;
                    let Ok(Ok((up, flow, bytes, limit))) = dialed else { return };
                    if up.set_nonblocking(true).is_err() { return; }
                    let Ok(up) = tokio::net::TcpStream::from_std(up) else { return };
                    let (app_r, app_w) = tokio::io::split(app);
                    let (up_r, up_w) = up.into_split();
                    let _ = tokio::try_join!(
                        copy(app_r, up_w, flow.clone(), bytes.clone(), limit.clone(), 0),
                        copy(up_r, app_w, flow, bytes, limit, 1));
                });
            }
            IpStackStream::Udp(app) => { tokio::spawn(udp(app, sched)); }
            _ => {}
        }
    }
    tun_linux::cleanup();
    control::clear();
    Ok(())
}
