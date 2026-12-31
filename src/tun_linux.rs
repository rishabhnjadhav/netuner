//! Port of pickNet (internal/tun/tun.go) and internal/tun/tun_linux.go.
//! `configure` is not reachable yet: routing into a TUN with no packet forwarder would cut the network.
use std::io;
use std::net::Ipv4Addr;
use std::process::Command;

const NAME: &str = "netuner";
const IP6: &str = "fd6e:6d65:7267::1/64";
/// Two /1 routes per family beat any default route without touching it.
const ROUTES: [(&str, &str); 4] = [("-4", "0.0.0.0/1"), ("-4", "128.0.0.0/1"), ("-6", "::/1"), ("-6", "8000::/1")];

/// .1 of the first /24 in 198.18.0.0/15 that overlaps no used subnet, else one whose .1 is not held.
pub fn pick_net(used: &[(Ipv4Addr, u8)]) -> Ipv4Addr {
    let mut spare = None;
    for i in 0..512u32 {
        let ip = Ipv4Addr::from(u32::from(Ipv4Addr::new(198, 18, 0, 1)) + (i << 8));
        let overlaps = |&(a, len): &(Ipv4Addr, u8)| {
            let mask = u32::MAX.checked_shl(32 - u32::from(len.min(24))).unwrap_or(0);
            u32::from(a) & mask == u32::from(ip) & mask
        };
        if !used.iter().any(overlaps) { return ip; }
        if spare.is_none() && !used.iter().any(|u| u.0 == ip) { spare = Some(ip); }
    }
    spare.unwrap_or(Ipv4Addr::new(198, 18, 0, 1))
}

fn ip(args: &[&str]) -> io::Result<()> {
    let out = Command::new("ip").args(args).output()?;
    if out.status.success() { return Ok(()); }
    let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(io::Error::other(format!("{msg} (ip {})", args.join(" "))))
}

/// Gives the adapter its addresses and routes. IPv6 is best-effort.
pub fn configure(addr: Ipv4Addr, ipv6: bool) -> io::Result<()> {
    ip(&["addr", "replace", &format!("{addr}/24"), "dev", NAME])?;
    ip(&["link", "set", NAME, "up"])?;
    let v6 = if ipv6 { ip(&["-6", "addr", "replace", IP6, "dev", NAME, "nodad"]) }
        else { Err(io::Error::other("off")) };
    if let (true, Err(e)) = (ipv6, &v6) { eprintln!("warning: IPv6 not captured: {e}"); }
    for (family, dst) in ROUTES {
        if family == "-6" && v6.is_err() { continue; }
        let done = ip(&[family, "route", "replace", dst, "dev", NAME, "scope", "link"]);
        match done {
            Err(e) if family == "-6" => eprintln!("warning: IPv6 route {dst}: {e}"),
            other => other?,
        }
    }
    Ok(())
}

/// What happens to IPv6 while merging.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum V6 {
    /// Left on its normal path (no adapter has it).
    Direct,
    /// Fails at once, so apps fall back to IPv4, which every adapter carries.
    Blocked,
    /// Goes through the TUN and is balanced.
    Captured,
}

pub fn set_v6(mode: V6) {
    if mode == V6::Captured {
        if let Err(e) = ip(&["-6", "addr", "replace", IP6, "dev", NAME, "nodad"]) { eprintln!("warning: IPv6 not captured: {e}"); }
    }
    for dst in ["::/1", "8000::/1"] {
        let done = match mode {
            V6::Captured => ip(&["-6", "route", "replace", dst, "dev", NAME]),
            V6::Blocked => ip(&["-6", "route", "replace", "unreachable", dst]),
            V6::Direct => { let _ = ip(&["-6", "route", "del", "unreachable", dst]); let _ = ip(&["-6", "route", "del", dst, "dev", NAME]); Ok(()) }
        };
        if let Err(e) = done { eprintln!("warning: IPv6 route {dst}: {e}"); }
    }
}

/// Removes the capturing routes. Already gone is fine.
pub fn cleanup() {
    set_v6(V6::Direct);
    for (family, dst) in ROUTES {
        let _ = ip(&[family, "route", "del", dst, "dev", NAME]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skips_used_subnets() {
        assert_eq!(pick_net(&[]), Ipv4Addr::new(198, 18, 0, 1));
        assert_eq!(pick_net(&[(Ipv4Addr::new(198, 18, 0, 5), 24)]), Ipv4Addr::new(198, 18, 1, 1));
        // Inside another app's /15, take an address nobody holds.
        assert_eq!(pick_net(&[(Ipv4Addr::new(198, 18, 0, 1), 15)]), Ipv4Addr::new(198, 18, 1, 1));
    }
}
