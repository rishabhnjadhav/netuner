//! ISP names and the update check, both through curl.
use std::process::Command;

fn curl(args: &[&str]) -> Option<String> {
    let out = Command::new("curl").args(["-fsS", "--max-time", "6"]).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Asks ipinfo.io through one adapter; it sees that adapter's public IP.
pub fn isp(adapter: &str) -> Option<String> {
    let org = curl(&["--interface", adapter, "https://ipinfo.io/org"])?;
    Some(org.split_once(' ').map_or(org.as_str(), |(_, name)| name).chars().take(24).collect())
}

/// The newest release tag on GitHub, if it is newer than this build.
pub fn newer_release() -> Option<String> {
    let body = curl(&["https://api.github.com/repos/rishabhnjadhav/netuner/releases/latest"])?;
    let tag = body.split("\"tag_name\"").nth(1)?.split('"').nth(1)?.to_string();
    let parts = |v: &str| v.trim_start_matches('v').split('.').map(|p| p.parse().unwrap_or(0)).collect::<Vec<u32>>();
    (parts(&tag) > parts(env!("CARGO_PKG_VERSION"))).then_some(tag)
}
