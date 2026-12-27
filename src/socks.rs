//! Port of internal/engine/balancer.go (dial and relay) and socks5.go.
use crate::{dial_pinned, limit::Limiter, sched::{now, Flow, Sched}};
use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::{thread, time::Duration};

type Dialed = (TcpStream, Flow, Arc<AtomicU64>, Arc<Limiter>);

/// (SOCKS5 reply, try another link, this link is broken)
fn classify(e: &io::Error) -> (u8, bool, bool) {
    use io::ErrorKind::*;
    match e.kind() {
        AddrNotAvailable | NetworkDown | NetworkUnreachable => (3, true, true),
        TimedOut | HostUnreachable | WouldBlock => (4, true, false),
        ConnectionRefused => (5, false, false),
        // Linux EINPROGRESS: the connect timeout set on the socket expired.
        _ if cfg!(target_os = "linux") && e.raw_os_error() == Some(115) => (4, true, false),
        _ => (1, false, false),
    }
}

/// Connects over one link, failing over to the others on link-level errors.
pub fn dial(sched: &Mutex<Sched>, host: &str, port: u16) -> Result<Dialed, u8> {
    // A literal IPv6 destination uses IPv6; a host name stays IPv4.
    let v6 = host.parse::<IpAddr>().is_ok_and(|ip| ip.is_ipv6() && !ip.to_string().starts_with("::ffff:"));
    let f = v6 as usize;
    let addrs: Vec<SocketAddr> = (host, port).to_socket_addrs().map_err(|_| 4u8)?
        .filter(|a| a.is_ipv6() == v6).collect();
    if addrs.is_empty() { return Err(4); }
    let mut reply = if v6 { 3 } else { 1 };
    let mut tried = Vec::new();
    loop {
        let picked = sched.lock().unwrap().pick(f, &tried);
        let Some((index, flow, bytes, limit)) = picked else { return Err(reply) };
        tried.push(index);
        let mut result = dial_pinned(index, addrs[0], 8);
        for &a in &addrs[1..] {
            if result.is_ok() { break; }
            result = dial_pinned(index, a, 8);
        }
        match result {
            Ok(c) => { flow.store(now(), SeqCst); return Ok((c, flow, bytes, limit)); }
            Err(e) => {
                let (rep, retry, down) = classify(&e);
                reply = rep;
                if down { sched.lock().unwrap().fail(index, f); }
                if !retry { return Err(reply); }
            }
        }
    }
}

/// Copies one direction. EOF half-closes the other side; an error closes both.
fn pipe(mut from: TcpStream, mut to: TcpStream, flow: Flow, bytes: Arc<AtomicU64>, limit: Arc<Limiter>, dir: usize) {
    let mut buf = vec![0; 128 * 1024];
    let clean = loop {
        let max = limit.chunk();
        let n = match from.read(&mut buf[..max]) {
            Ok(0) => break true,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break false,
        };
        bytes.fetch_add(n as u64, SeqCst);
        let _ = flow.try_update(SeqCst, SeqCst, |v| (v != 0).then(now));
        limit.pace(dir, n);
        if to.write_all(&buf[..n]).is_err() { break false; }
    };
    flow.store(0, SeqCst); // the balancing slot is released at the first half-close
    if clean {
        let _ = to.shutdown(Shutdown::Write);
    } else {
        let _ = (to.shutdown(Shutdown::Both), from.shutdown(Shutdown::Both));
    }
}

fn read_n<const N: usize>(c: &mut TcpStream) -> io::Result<[u8; N]> {
    let mut b = [0; N];
    c.read_exact(&mut b)?;
    Ok(b)
}

fn reply(c: &mut TcpStream, code: u8) -> io::Result<()> {
    c.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0])
}

/// Replies, ends our side, then drains the client so the reply is not lost to a reset.
fn refuse(mut c: TcpStream, code: u8) -> io::Result<()> {
    reply(&mut c, code)?;
    c.shutdown(Shutdown::Write)?;
    c.set_read_timeout(Some(Duration::from_secs(2)))?;
    let end = std::time::Instant::now() + Duration::from_secs(2);
    let mut buf = [0; 4096];
    while std::time::Instant::now() < end && matches!(c.read(&mut buf), Ok(1..)) {}
    Ok(())
}

/// SOCKS5, no authentication, CONNECT only (as in the original).
pub fn serve(mut c: TcpStream, sched: Arc<Mutex<Sched>>) -> io::Result<()> {
    c.set_read_timeout(Some(Duration::from_secs(15)))?;
    let [ver, n] = read_n::<2>(&mut c)?;
    if ver != 5 || n == 0 { return Ok(()); }
    let mut methods = vec![0; n as usize];
    c.read_exact(&mut methods)?;
    if !methods.contains(&0) { return c.write_all(&[5, 0xff]); }
    c.write_all(&[5, 0])?;
    let [ver, cmd, reserved, atyp] = read_n::<4>(&mut c)?;
    if ver != 5 || reserved != 0 { return Ok(()); }
    if cmd != 1 { return refuse(c, 7); }
    let host = match atyp {
        1 => IpAddr::from(read_n::<4>(&mut c)?).to_string(),
        4 => IpAddr::from(read_n::<16>(&mut c)?).to_string(),
        3 => {
            let len = read_n::<1>(&mut c)?[0];
            if len == 0 { return Ok(()); }
            let mut name = vec![0; len as usize];
            c.read_exact(&mut name)?;
            String::from_utf8_lossy(&name).into_owned()
        }
        _ => return refuse(c, 8),
    };
    let port = u16::from_be_bytes(read_n::<2>(&mut c)?);
    let (up, flow, bytes, limit) = match dial(&sched, &host, port) {
        Ok(d) => d,
        Err(code) => return refuse(c, code),
    };
    c.set_read_timeout(None)?;
    reply(&mut c, 0)?;
    let (c2, up2, f2, b2, l2) = (c.try_clone()?, up.try_clone()?, flow.clone(), bytes.clone(), limit.clone());
    let t = thread::spawn(move || pipe(c2, up2, f2, b2, l2, 0));
    pipe(up, c, flow, bytes, limit, 1);
    let _ = t.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sched::Slot;
    use std::net::TcpListener;

    /// Needs Linux 5.7+: the upstream socket is bound to loopback (interface index 1).
    #[cfg(not(windows))]
    #[test]
    fn connects_and_relays_through_loopback() {
        let echo = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = echo.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut s, _) = echo.accept().unwrap();
            let b = read_n::<4>(&mut s).unwrap();
            s.write_all(&b).unwrap();
        });
        let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut c = TcpStream::connect(proxy.local_addr().unwrap()).unwrap();
        let sched = Arc::new(Mutex::new(Sched { slots: vec![Slot::new("lo".into(), 1)], ..Default::default() }));
        thread::spawn(move || serve(proxy.accept().unwrap().0, sched));
        c.write_all(&[5, 1, 0]).unwrap();
        assert_eq!(read_n::<2>(&mut c).unwrap(), [5, 0]);
        let [hi, lo] = port.to_be_bytes();
        c.write_all(&[5, 1, 0, 1, 127, 0, 0, 1, hi, lo]).unwrap();
        assert_eq!(read_n::<10>(&mut c).unwrap()[1], 0);
        c.write_all(b"ping").unwrap();
        assert_eq!(&read_n::<4>(&mut c).unwrap(), b"ping");
    }
}
