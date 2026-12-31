//! Linux adapter discovery and pinned connects.
use std::fs;
use std::io;
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::Duration;

extern "C" {
    fn socket(domain: i32, kind: i32, protocol: i32) -> i32;
    fn setsockopt(fd: i32, level: i32, name: i32, val: *const u8, len: u32) -> i32;
    fn connect(fd: i32, addr: *const u8, len: u32) -> i32;
}

/// Every adapter, with the reason it is skipped (if any).
pub fn discover(include: &[String]) -> Vec<(String, u32, Option<&'static str>)> {
    let v4 = fs::read_to_string("/proc/net/route").unwrap_or_default();
    let v6 = fs::read_to_string("/proc/net/ipv6_route").unwrap_or_default();
    let mut out = Vec::new();
    for e in fs::read_dir("/sys/class/net").into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let index = fs::read_to_string(e.path().join("ifindex")).ok()
            .and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        let default4 = v4.lines().map(|l| l.split_whitespace().collect::<Vec<_>>())
            .any(|c| c.len() > 7 && c[0] == name && c[1] == "00000000" && c[7] == "00000000");
        let default6 = v6.lines().map(|l| l.split_whitespace().collect::<Vec<_>>())
            .any(|c| c.len() > 9 && c[9] == name && c[1] == "00" && c[0].bytes().all(|b| b == b'0'));
        let skip = if !e.path().join("device").exists() { Some("not a hardware adapter") }
            else if !default4 && !default6 { Some("no default gateway") }
            else if !include.is_empty() && !include.contains(&name) { Some("not in -include") }
            else { None };
        out.push((name, index, skip));
    }
    out
}

/// TCP connect forced out of one adapter with SO_BINDTOIFINDEX (x86 and ARM constants).
pub fn dial_pinned(index: u32, to: SocketAddr, timeout: u64) -> io::Result<TcpStream> {
    let mut sa = Vec::with_capacity(28);
    let family: u16 = if to.is_ipv4() { 2 } else { 10 };
    sa.extend_from_slice(&family.to_ne_bytes());
    sa.extend_from_slice(&to.port().to_be_bytes());
    match to.ip() {
        IpAddr::V4(ip) => { sa.extend_from_slice(&ip.octets()); sa.extend_from_slice(&[0; 8]); }
        IpAddr::V6(ip) => { sa.extend_from_slice(&[0; 4]); sa.extend_from_slice(&ip.octets()); sa.extend_from_slice(&[0; 4]); }
    }
    // SAFETY: plain libc calls; `sa` outlives connect and the fd is owned as soon as it is valid.
    let stream = unsafe {
        let fd = socket(family as i32, 1 | 0o2000000, 0);
        if fd < 0 { return Err(io::Error::last_os_error()); }
        let stream = TcpStream::from(OwnedFd::from_raw_fd(fd));
        if setsockopt(stream.as_raw_fd(), 1, 62, index.to_ne_bytes().as_ptr(), 4) != 0 {
            return Err(io::Error::last_os_error());
        }
        stream.set_write_timeout(Some(Duration::from_secs(timeout)))?; // bounds connect on Linux
        if connect(fd, sa.as_ptr(), sa.len() as u32) != 0 { return Err(io::Error::last_os_error()); }
        stream
    };
    stream.set_write_timeout(None)?;
    Ok(stream)
}


/// An iPhone tether: the ipheth driver, or an address in Apple's 172.20.10.0/28 hotspot.
pub fn is_phone(name: &str) -> bool {
    let driver = fs::read_link(format!("/sys/class/net/{name}/device/driver"));
    if driver.is_ok_and(|d| d.ends_with("ipheth")) { return true; }
    let out = std::process::Command::new("ip").args(["-o", "-4", "addr", "show", "dev", name]).output();
    out.is_ok_and(|o| {
        let text = String::from_utf8_lossy(&o.stdout).into_owned();
        (2..15).any(|n| text.contains(&format!("172.20.10.{n}/28")))
    })
}

/// Network's Own DNS check: ask the adapter's resolvers (router, ISP, phone) for a
/// random name, so a cached answer cannot pass.
pub fn dns_probe(name: &str, index: u32, v6: bool) -> bool {
    use std::hash::{BuildHasher, Hasher};
    use std::net::{Ipv6Addr, SocketAddrV6, UdpSocket};
    let field = if v6 { "IP6.DNS" } else { "IP4.DNS" };
    let Ok(out) = std::process::Command::new("nmcli").args(["-e", "no", "-g", field, "device", "show", name]).output() else { return false };
    let random = std::collections::hash_map::RandomState::new().build_hasher().finish();
    let id = (random as u16).to_be_bytes();
    // Header: id, recursion wanted, one question.
    let mut query = vec![id[0], id[1], 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in [format!("{random:016x}").as_str(), "check", "example", "com"] {
        query.push(label.len() as u8);
        query.extend_from_slice(label.as_bytes());
    }
    query.extend_from_slice(&[0, 0, 1, 0, 1]);
    String::from_utf8_lossy(&out.stdout).split(['|', '\n']).filter_map(|s| s.trim().parse::<IpAddr>().ok()).any(|server| {
        let (bind, to) = match server {
            IpAddr::V4(_) => ("0.0.0.0:0", SocketAddr::new(server, 53)),
            // Link-local resolvers need the interface as their scope.
            IpAddr::V6(ip) => ("[::]:0", SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::from(ip.octets()), 53, 0, index))),
        };
        let ask = || -> io::Result<bool> {
            let socket = UdpSocket::bind(bind)?;
            // SAFETY: a valid descriptor and a 4-byte value (SOL_SOCKET, SO_BINDTOIFINDEX).
            if unsafe { setsockopt(socket.as_raw_fd(), 1, 62, index.to_ne_bytes().as_ptr(), 4) } != 0 {
                return Err(io::Error::last_os_error());
            }
            socket.set_read_timeout(Some(Duration::from_secs(2)))?;
            socket.connect(to)?;
            socket.send(&query)?;
            let mut reply = [0; 512];
            let n = socket.recv(&mut reply)?;
            // Same id, a response, and either an answer or "no such name".
            Ok(n >= 12 && reply[..2] == id && reply[2] & 0x80 != 0 && matches!(reply[3] & 0x0f, 0 | 3))
        };
        ask().unwrap_or(false)
    })
}
