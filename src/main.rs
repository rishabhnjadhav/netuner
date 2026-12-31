//! Netuner: per-connection load balancing, a Rust port of Net-Merge (MIT, Rohit Mahto). Linux core.
#[cfg(target_os = "linux")]
mod autopause;
#[cfg(target_os = "linux")]
mod control;
#[cfg(target_os = "linux")]
mod install;
mod limit;
#[cfg(target_os = "linux")]
mod logo;
mod sched;
#[cfg(target_os = "linux")]
mod settings;
#[cfg(target_os = "linux")]
mod i18n;
#[cfg(target_os = "linux")]
mod online;
mod socks;
#[cfg_attr(target_os = "linux", path = "net_linux.rs")]
#[cfg_attr(not(target_os = "linux"), path = "net_other.rs")]
mod net;
use net::{dial_pinned, discover};
#[cfg(target_os = "linux")]
mod tray;
#[cfg(target_os = "linux")]
mod tun_linux;
#[cfg(target_os = "linux")]
mod tun_run;

use sched::{Sched, Slot, State};
use std::io;
use std::net::TcpListener;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex};
use std::{thread, time::{Duration, Instant}};


type Shared = Arc<Mutex<Sched>>;

/// Rescan every 3 s; probe down links every 4 s, up links every 15 s; tick every 1 s.
fn monitor(sched: Shared, include: Vec<String>) {
    for second in 0u64.. {
        let found = (second % 3 == 0).then(|| discover(&include));
        let mut s = sched.lock().unwrap();
        if let Some(found) = found {
            let live: Vec<_> = found.into_iter().filter(|a| a.2.is_none()).collect();
            s.slots.retain(|s| live.iter().any(|a| a.1 == s.index));
            for (name, index, _) in live {
                if !s.slots.iter().any(|s| s.index == index) { s.slots.push(Slot::new(name, index)); }
            }
        }
        #[cfg(target_os = "linux")]
        {
            s.cool = settings::get("cool").as_deref() == Some("on");
            s.game_mode = settings::get("game").as_deref() == Some("on");
            if second % 3 == 0 {
                for slot in &mut s.slots { slot.phone = net::is_phone(&slot.name); }
            }
        }
        s.tick();
        let caps = limit::load(); // picks up `netuner limit` while running
        for slot in &s.slots {
            let mbit = caps.get(&slot.name).copied().unwrap_or(0.0);
            let mut rate = (mbit * 125_000.0) as u64;
            if slot.cooling && (rate == 0 || rate as f64 > sched::COOL_RATE) { rate = sched::COOL_RATE as u64; }
            slot.limit.rate.store(rate, SeqCst);
        }
        for slot in &mut s.slots {
            for f in 0..2 {
                // 5 s for unprobed links only stops a second probe while the first one runs.
                let every = match slot.state[f] { State::Unknown => 5, State::Down => 4, State::Up => 15 };
                if slot.probed[f].is_some_and(|t| t.elapsed() < Duration::from_secs(every)) {
                    continue;
                }
                slot.probed[f] = Some(Instant::now());
                #[allow(unused_variables)]
                let name = slot.name.clone();
                let (index, sched) = (slot.index, sched.clone());
                thread::spawn(move || {
                    #[cfg(target_os = "linux")]
                    let targets = settings::targets(f);
                    #[cfg(not(target_os = "linux"))]
                    let targets: &[&str] = [&["1.1.1.1:443", "8.8.8.8:443"][..], &["[2606:4700:4700::1111]:443"][..]][f];
                    let up = targets.iter().any(|t| dial_pinned(index, t.parse().unwrap(), 2).is_ok());
                    #[cfg(target_os = "linux")]
                    let up = up || (settings::get("check").as_deref() == Some("network") && net::dns_probe(&name, index, f == 1));
                    sched.lock().unwrap().probe_result(index, f, up);
                });
            }
        }
        drop(s);
        thread::sleep(Duration::from_secs(1));
    }
}

const USAGE: &str = "usage: netuner install | uninstall | run | tray | on | off | quit | status | list | cleanup | limit [name mbit] | socks [-listen 127.0.0.1:1080] [-include a,b] [-weight name=3]";

fn main() -> io::Result<()> {
    let bad = || io::Error::new(io::ErrorKind::InvalidInput, USAGE);
    let mut args = std::env::args().skip(1);
    let cmd = args.next().ok_or_else(bad)?;
    #[cfg(target_os = "linux")]
    if cmd == "cleanup" { tun_linux::cleanup(); return Ok(()); }
    if cmd == "limit" { return limit::command(&args.collect::<Vec<_>>()); }
    let mut listen = "127.0.0.1:1080".to_string();
    let (mut include, mut sched) = (Vec::new(), Sched::default());
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(bad)?;
        match flag.as_str() {
            "-listen" => listen = value,
            "-include" => include = value.split(',').map(str::to_string).collect(),
            "-weight" => {
                let (name, w) = value.split_once('=').ok_or_else(bad)?;
                let w: f64 = w.parse().ok().filter(|w| *w > 0.0).ok_or_else(bad)?;
                sched.fixed.insert(name.to_string(), w);
            }
            _ => return Err(bad()),
        }
    }
    match cmd.as_str() {
        "list" => for (name, _, skip) in discover(&include) {
            println!("{name}: {}", skip.unwrap_or("used"));
        },
        #[cfg(target_os = "linux")]
        "on" | "off" | "quit" => control::send(&cmd)?,
        #[cfg(target_os = "linux")]
        "status" => control::status(),
        #[cfg(target_os = "linux")]
        "install" => install::install()?,
        #[cfg(target_os = "linux")]
        "uninstall" => install::uninstall()?,
        #[cfg(target_os = "linux")]
        "tray" => tray::run()?,
        #[cfg(target_os = "linux")]
        "run" => {
            if control::running() { return Err(io::Error::other("netuner is already running")); }
            control::prepare()?;
            if std::path::Path::new("/sys/class/net/net-merge").exists() {
                return Err(io::Error::other("Net-Merge is running; quit it first"));
            }
            let sched = Arc::new(Mutex::new(sched));
            let s = sched.clone();
            thread::spawn(move || monitor(s, include));
            thread::sleep(Duration::from_secs(4)); // let the first health probes finish
            if sched.lock().unwrap().slots.is_empty() {
                return Err(io::Error::other("no usable adapter"));
            }
            tokio::runtime::Runtime::new()?.block_on(tun_run::run(sched))?;
        }
        "socks" => {
            let listener = TcpListener::bind(&listen)?;
            let sched = Arc::new(Mutex::new(sched));
            let s = sched.clone();
            thread::spawn(move || monitor(s, include));
            println!("netuner: SOCKS5 on {listen}");
            for c in listener.incoming() {
                let Ok(c) = c else { thread::sleep(Duration::from_millis(100)); continue };
                let s = sched.clone();
                thread::spawn(move || socks::serve(c, s));
            }
        }
        _ => return Err(bad()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn two() -> Sched {
        Sched { slots: vec![Slot::new("a".into(), 1), Slot::new("b".into(), 2)], ..Default::default() }
    }
    #[test]
    fn spreads_flows() {
        let mut s = two();
        let a = s.pick(0, &[]).unwrap();
        let b = s.pick(0, &[]).unwrap();
        assert_ne!(a.0, b.0);
    }
    #[test]
    fn down_link_is_last_resort() {
        let mut s = two();
        s.set_state(1, 0, State::Down);
        let _a = s.pick(0, &[]).unwrap();
        assert_eq!(s.pick(0, &[]).unwrap().0, 2);
        assert_eq!(s.pick(0, &[2]).unwrap().0, 1);
    }
}
