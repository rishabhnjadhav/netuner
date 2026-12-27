//! Windows and macOS adapter discovery and pinned connects.
use socket2::{Domain, Protocol, Socket, Type};
use std::io;
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

pub fn discover(include: &[String]) -> Vec<(String, u32, Option<&'static str>)> {
    netdev::get_interfaces().into_iter().map(|i| {
        let name = i.friendly_name.clone().unwrap_or_else(|| i.name.clone());
        let own = name.starts_with("utun") || name.contains("netuner") || name.contains("net-merge");
        let skip = if i.is_loopback() || own { Some("not a hardware adapter") }
            else if i.gateway.is_none() { Some("no default gateway") }
            else if !include.is_empty() && !include.contains(&name) { Some("not in -include") }
            else { None };
        (name, i.index, skip)
    }).collect()
}

#[cfg(target_os = "macos")]
fn pin(s: &Socket, index: u32, v6: bool) -> io::Result<()> {
    let index = std::num::NonZeroU32::new(index);
    if v6 { s.bind_device_by_index_v6(index) } else { s.bind_device_by_index_v4(index) }
}

/// IP_UNICAST_IF takes network byte order for IPv4 and host order for IPv6.
#[cfg(windows)]
fn pin(s: &Socket, index: u32, v6: bool) -> io::Result<()> {
    use std::os::windows::io::AsRawSocket;
    #[link(name = "ws2_32")]
    extern "system" {
        fn setsockopt(s: usize, level: i32, name: i32, val: *const u8, len: i32) -> i32;
    }
    let (level, value) = if v6 { (41, index.to_ne_bytes()) } else { (0, index.to_be_bytes()) };
    // SAFETY: a live socket and a 4-byte option value.
    if unsafe { setsockopt(s.as_raw_socket() as usize, level, 31, value.as_ptr(), 4) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn dial_pinned(index: u32, to: SocketAddr, timeout: u64) -> io::Result<TcpStream> {
    let s = Socket::new(Domain::for_address(to), Type::STREAM, Some(Protocol::TCP))?;
    pin(&s, index, to.is_ipv6())?;
    s.connect_timeout(&to.into(), Duration::from_secs(timeout))?;
    Ok(s.into())
}
