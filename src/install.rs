//! install / uninstall: the engine as a system service, the tray as an app-menu entry.
use std::{env, fs, io, path::PathBuf, process::Command};

pub const BIN: &str = "/usr/local/bin/netuner";
const UNIT: &str = "/etc/systemd/system/netuner.service";
const RULE: &str = "/etc/polkit-1/rules.d/49-netuner.rules";
const ICON: &str = "/usr/local/share/icons/hicolor/scalable/apps/netuner.svg";
const APP: &str = "/usr/local/share/applications/netuner.desktop";

fn desktop() -> String {
    format!("[Desktop Entry]\nType=Application\nName=Netuner\nExec={BIN} tray\nIcon={ICON}\nCategories=Network;\n")
}

fn put(path: &str, text: &str) -> io::Result<()> {
    if let Some(dir) = PathBuf::from(path).parent() { fs::create_dir_all(dir)?; }
    fs::write(path, text)
}

fn systemctl(args: &[&str]) { let _ = Command::new("systemctl").args(args).status(); }

pub fn install() -> io::Result<()> {
    let user = env::var("SUDO_USER").map_err(|_| io::Error::other("run this with sudo"))?;
    // The name goes into a unit file and a polkit rule, so keep it to safe characters.
    if !user.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return Err(io::Error::other("unsupported user name"));
    }
    systemctl(&["stop", "netuner"]);
    let me = env::current_exe()?;
    if me != PathBuf::from(BIN) {
        let _ = fs::remove_file(BIN);
        fs::copy(me, BIN)?;
    }
    put(UNIT, &format!("[Unit]\nDescription=Netuner\n\n[Service]\nEnvironment=SUDO_USER={user}\nExecStart={BIN} run\nExecStopPost={BIN} cleanup\nRestart=on-failure\nRestartSec=5\n"))?;
    // Lets this user start (only start) this one service without a password.
    put(RULE, &format!("polkit.addRule(function(a, s) {{\n  if (a.id == \"org.freedesktop.systemd1.manage-units\" && a.lookup(\"unit\") == \"netuner.service\" && a.lookup(\"verb\") == \"start\" && s.user == \"{user}\") return polkit.Result.YES;\n}});\n"))?;
    put(ICON, include_str!("../assets/netuner.svg"))?;
    put(APP, &desktop())?;
    systemctl(&["daemon-reload"]);
    println!("Installed. Open Netuner from your app menu.");
    Ok(())
}

pub fn uninstall() -> io::Result<()> {
    systemctl(&["stop", "netuner"]);
    for path in [UNIT, RULE, ICON, APP, BIN] {
        match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    systemctl(&["daemon-reload"]);
    println!("Removed. Turn off Start at Sign-In first if the autostart entry remains.");
    Ok(())
}

fn autostart() -> PathBuf {
    PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config/autostart/netuner.desktop")
}

pub fn installed() -> bool { PathBuf::from(BIN).exists() }

pub fn at_sign_in() -> bool { autostart().exists() }

pub fn set_at_sign_in(on: bool) -> io::Result<()> {
    if on { put(&autostart().to_string_lossy(), &desktop()) } else { fs::remove_file(autostart()) }
}

/// Starts the engine service if nothing is running yet.
pub fn start_engine() {
    if installed() { systemctl(&["start", "netuner"]); }
}
