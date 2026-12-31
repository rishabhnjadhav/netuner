//! Menu settings, shared by the tray and the engine (key=value beside the limits file).
use std::{fs, path::PathBuf};

pub const CHECKS: [(&str, &str, [&[&str]; 2]); 4] = [
    ("default", "Cloudflare + Google", [&["1.1.1.1:443", "8.8.8.8:443"], &["[2606:4700:4700::1111]:443", "[2001:4860:4860::8888]:443"]]),
    ("msapple", "Microsoft + Apple", [&["13.107.42.14:443", "17.253.144.10:443"], &[]]),
    ("network", "Network's Own DNS", [&[], &[]]),
    ("alidns", "AliDNS (China)", [&["223.5.5.5:443", "223.6.6.6:443"], &["[2400:3200::1]:443", "[2400:3200:baba::1]:443"]]),
];

fn path() -> PathBuf { crate::limit::path().with_file_name("settings") }

pub fn get(key: &str) -> Option<String> {
    fs::read_to_string(path()).ok()?.lines().filter_map(|l| l.split_once('='))
        .find(|(k, _)| *k == key).map(|(_, v)| v.to_string())
}

/// Settings that are ticked until the user unticks them.
pub fn on(key: &str) -> bool { get(key).as_deref() != Some("off") }

pub fn set(key: &str, value: &str) {
    let mut text: String = fs::read_to_string(path()).unwrap_or_default().lines()
        .filter(|l| l.split_once('=').map_or(true, |(k, _)| k != key)).map(|l| format!("{l}\n")).collect();
    text += &format!("{key}={value}\n");
    if let Some(dir) = path().parent() { let _ = fs::create_dir_all(dir); }
    if let Err(e) = fs::write(path(), text) { eprintln!("netuner: {e}"); }
}

pub fn targets(family: usize) -> &'static [&'static str] {
    let id = get("check").unwrap_or_default();
    CHECKS.iter().find(|c| c.0 == id).unwrap_or(&CHECKS[0]).2[family]
}
