//! on / off / quit / status, as in cmdControl and cmdStatus: marker files in, a state file out.
use std::os::unix::fs::PermissionsExt;
use std::{fs, io, thread, time::Duration};

const DIR: &str = "/run/netuner";

fn path(name: &str) -> String { format!("{DIR}/{name}") }

/// True while a `netuner run` has refreshed its heartbeat recently.
pub fn running() -> bool {
    fs::metadata(path("alive")).and_then(|m| m.modified()).ok()
        .and_then(|t| t.elapsed().ok()).is_some_and(|age| age < Duration::from_secs(3))
}

/// Root side: the directory is root-only, markers go in a sticky world-writable ctl/ inside it.
pub fn prepare() -> io::Result<()> {
    fs::create_dir_all(path("ctl"))?;
    fs::set_permissions(DIR, fs::Permissions::from_mode(0o755))?;
    fs::set_permissions(path("ctl"), fs::Permissions::from_mode(0o1777))?;
    for m in ["on", "off", "quit", "auto-on", "auto-off"] { take(m); }
    Ok(())
}

/// Consumes a marker if one was sent.
pub fn take(name: &str) -> bool { fs::remove_file(path(&format!("ctl/{name}"))).is_ok() }

/// Writes the heartbeat, and the status text only while on.
pub fn publish(status: Option<String>, auto: bool) {
    let _ = fs::write(path("alive"), if auto { "1" } else { "0" });
    match status {
        Some(s) => { let _ = fs::write(path("status"), s); }
        None => { let _ = fs::remove_file(path("status")); }
    }
}

/// Whether the running engine has Auto-Pause enabled.
pub fn auto_pause() -> bool { fs::read_to_string(path("alive")).is_ok_and(|s| s == "1") }

pub fn mark(name: &str) { let _ = fs::write(path(&format!("ctl/{name}")), ""); }

pub fn clear() {
    let _ = (fs::remove_file(path("alive")), fs::remove_file(path("status")));
}

pub fn state() -> Option<String> {
    if running() { fs::read_to_string(path("status")).ok() } else { None }
}

pub fn status() {
    match state() { Some(s) => print!("{s}"), None => println!("netuner is OFF.") }
}

pub fn send(name: &str) -> io::Result<()> {
    if !running() {
        if name == "on" {
            return Err(io::Error::other("netuner is not running; start it with `sudo netuner run`"));
        }
        println!("netuner is not running (already off).");
        return Ok(());
    }
    fs::write(path(&format!("ctl/{name}")), "")?;
    for _ in 0..60 {
        thread::sleep(Duration::from_millis(150));
        let on = state().is_some();
        if on == (name == "on") {
            println!("netuner is {}.", if on { "ON" } else { "OFF" });
            return Ok(());
        }
    }
    Err(io::Error::other(format!("sent \"{name}\" but it did not take effect")))
}
