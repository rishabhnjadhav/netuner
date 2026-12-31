//! Status tray (after internal/tray), run as the desktop user; it controls `netuner run`.
use crate::{control, i18n::{self, tr}, install, limit, logo, online, settings};
use std::{collections::HashMap, sync::{Arc, Mutex}};
use std::os::{linux::net::SocketAddrExt, unix::net::{SocketAddr, UnixListener}};
use ksni::{blocking::TrayMethods, menu::*, MenuItem};
use std::{io, thread, time::Duration};

const PRESETS: [f64; 7] = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0];

struct Tray { status: Option<String>, speeds: Vec<(String, f64, f64)>, online: Arc<Mutex<Online>> }

#[derive(Default)]
struct Online { isp: HashMap<String, String>, update: Option<String> }

fn toggle(label: &str, key: &'static str, default: bool) -> MenuItem<Tray> {
    let ticked = settings::get(key).map_or(default, |v| v == "on");
    CheckmarkItem {
        label: tr(label), checked: ticked,
        activate: Box::new(move |_| settings::set(key, if ticked { "off" } else { "on" })),
        ..Default::default()
    }.into()
}

fn check_menu() -> Vec<MenuItem<Tray>> {
    let current = settings::get("check").unwrap_or_else(|| "default".into());
    settings::CHECKS.iter().map(|&(id, label, _)| CheckmarkItem {
        label: label.into(), checked: current == id,
        activate: Box::new(move |_: &mut Tray| settings::set("check", id)),
        ..Default::default()
    }.into()).collect()
}

/// Looks up ISP names every 10 minutes and releases every 6 hours, while ticked.
fn watch_online(shared: Arc<Mutex<Online>>) {
    thread::spawn(move || for tick in 0u64.. {
        if settings::on("isp") {
            for (name, _, _) in counters() {
                let known = shared.lock().unwrap().isp.contains_key(&name);
                if !known || tick % 120 == 0 {
                    if let Some(isp) = online::isp(&name) { shared.lock().unwrap().isp.insert(name, isp); }
                }
            }
        }
        if settings::on("updates") && tick % 4320 == 0 {
            let update = online::newer_release();
            shared.lock().unwrap().update = update;
        }
        thread::sleep(Duration::from_secs(5));
    });
}

/// OS byte counters (received, sent) of every usable adapter.
fn counters() -> Vec<(String, u64, u64)> {
    let read = |n: &str, f: &str| -> u64 { std::fs::read_to_string(format!("/sys/class/net/{n}/statistics/{f}_bytes"))
        .ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0) };
    crate::discover(&[]).into_iter().filter(|a| a.2.is_none())
        .map(|a| { let (rx, tx) = (read(&a.0, "rx"), read(&a.0, "tx")); (a.0, rx, tx) }).collect()
}

fn item(label: &str, icon: &str, enabled: bool) -> StandardItem<Tray> {
    StandardItem { label: tr(label), icon_name: icon.into(), enabled, ..Default::default() }
}

fn language_menu() -> Vec<MenuItem<Tray>> {
    let current = i18n::current();
    i18n::LANGUAGES.iter().enumerate().map(|(n, &(id, name))| CheckmarkItem {
        label: name.into(), checked: n == current,
        activate: Box::new(move |_: &mut Tray| settings::set("lang", id)),
        ..Default::default()
    }.into()).collect()
}

/// (adapter, Mbit/s, active flows) from the status text.
fn rows(status: &str) -> Vec<(String, f64, u32)> {
    status.lines().filter_map(|l| {
        let w: Vec<&str> = l.split_whitespace().collect();
        let after = |key: &str| w.iter().position(|x| *x == key).and_then(|i| w.get(i + 1));
        Some((w.first()?.to_string(), after("netuner")?.parse().ok()?, after("active")?.parse().ok()?))
    }).collect()
}

fn send(name: &'static str) {
    thread::spawn(move || { if let Err(e) = control::send(name) { eprintln!("netuner: {e}"); } });
}

fn limit_menu(name: &str) -> Vec<MenuItem<Tray>> {
    let current = limit::load().get(name).copied();
    std::iter::once(None).chain(PRESETS.into_iter().map(Some)).map(|cap| {
        let name = name.to_string();
        CheckmarkItem {
            label: cap.map_or(tr("Unlimited"), |c| format!("{c} Mbit/s")),
            checked: cap == current,
            activate: Box::new(move |_: &mut Tray| {
                let value = cap.map_or("unlimited".into(), |c| c.to_string());
                if let Err(e) = limit::command(&[name.clone(), value]) { eprintln!("netuner: {e}"); }
            }),
            ..Default::default()
        }.into()
    }).collect()
}

impl ksni::Tray for Tray {
    fn id(&self) -> String { "netuner".into() }
    fn title(&self) -> String { "Netuner".into() }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        [22, 48, 64].into_iter()
            .map(|n| ksni::Icon { width: n, height: n, data: logo::draw(n, self.status.is_some()) })
            .collect()
    }
    /// Shown on hover: state, then each adapter's speed.
    fn tool_tip(&self) -> ksni::ToolTip {
        let adapters = self.status.as_deref().map(rows).unwrap_or_default();
        let state = match &self.status {
            Some(_) => format!("Merging  ·  {:.1} Mbps", adapters.iter().map(|a| a.1).sum::<f64>()),
            None if control::running() => "Paused".into(),
            None => "Not running".into(),
        };
        let description = adapters.iter()
            .map(|(name, mbps, flows)| format!("{name}:  {mbps:.1} Mbps  ({flows} flows)"))
            .collect::<Vec<_>>().join("\n");
        ksni::ToolTip { title: format!("Netuner: {state}"), description, ..Default::default() }
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let on = self.status.is_some();
        let alive = control::running();
        let (down, up) = self.speeds.iter().fold((0.0, 0.0), |t, a| (t.0 + a.1, t.1 + a.2));
        let header = match (alive, on) {
            (false, _) => "netuner is not running".into(),
            (true, false) => tr("Paused"),
            (true, true) => format!("{}  ·  ↓{down:.1} ↑{up:.1} Mbps", tr("Merging")),
        };
        let mut menu: Vec<MenuItem<Self>> = vec![item(&header, "speedometer", false).into(), MenuItem::Separator];
        for (name, down, up) in &self.speeds {
            menu.push(SubMenu {
                label: match self.online.lock().unwrap().isp.get(name).filter(|_| settings::on("isp")) {
                    Some(isp) => format!("{name} · {isp}   ↓{down:.1} ↑{up:.1}"),
                    None => format!("{name}   ↓{down:.1} ↑{up:.1}"),
                }.replace('_', "__"),
                icon_name: if name.starts_with('w') { "network-wireless" } else { "network-wired" }.into(),
                submenu: limit_menu(name),
                ..Default::default()
            }.into());
        }
        let auto = alive && control::auto_pause();
        menu.extend([
            MenuItem::Separator,
            toggle("Show ISP Names", "isp", true),
            toggle("Use All Adapters", "all_adapters", true),
            toggle("Game Mode", "game", false),
            CheckmarkItem {
                label: tr("Auto-Pause"), enabled: alive, checked: auto,
                activate: Box::new(move |_| control::mark(if auto { "auto-off" } else { "auto-on" })),
                ..Default::default()
            }.into(),
            SubMenu { label: tr("Internet Check"), icon_name: "utilities-system-monitor".into(), submenu: check_menu(), ..Default::default() }.into(),
            toggle("Cool Down Phone", "cool", false),
            CheckmarkItem {
                label: tr("Start at Sign-In"), enabled: install::installed(), checked: install::at_sign_in(),
                activate: Box::new(|_| {
                    if let Err(e) = install::set_at_sign_in(!install::at_sign_in()) { eprintln!("netuner: {e}"); }
                }),
                ..Default::default()
            }.into(),
            toggle("Check For Updates", "updates", true),
            SubMenu { label: tr("Language"), icon_name: "preferences-desktop-locale".into(), submenu: language_menu(), ..Default::default() }.into(),
            StandardItem {
                activate: Box::new(move |_| send(if on { "off" } else { "on" })),
                ..if on { item("Pause Merging", "media-playback-pause", alive) }
                  else { item("Start Merging", "media-playback-start", alive) }
            }.into(),
            item(concat!("v", env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR")), "help-about", false).into(),
            StandardItem {
                activate: Box::new(|_| {
                    if control::running() { let _ = control::send("quit"); }
                    std::process::exit(0);
                }),
                ..item("Quit", "system-shutdown", true)
            }.into(),
        ]);
        if let Some(tag) = self.online.lock().unwrap().update.clone().filter(|_| settings::on("updates")) {
            menu.push(StandardItem {
                activate: Box::new(|_| { let _ = std::process::Command::new("xdg-open").arg("https://github.com/rishabhnjadhav/netuner/releases/latest").spawn(); }),
                ..item(&format!("Update available: {tag}"), "system-software-update", true)
            }.into());
        }
        menu
    }
}

pub fn run() -> io::Result<()> {
    // One tray per user: the lock is freed when the process exits.
    let id = format!("netuner-tray:{}", std::env::var("HOME").unwrap_or_default());
    let _lock = UnixListener::bind_addr(&SocketAddr::from_abstract_name(id)?)
        .map_err(|_| io::Error::other("the tray is already running"))?;
    if !control::running() { install::start_engine(); }
    let shared: Arc<Mutex<Online>> = Default::default();
    watch_online(shared.clone());
    let handle = Tray { online: shared, status: control::state(), speeds: Vec::new() }.spawn().map_err(io::Error::other)?;
    let mut last = counters();
    loop {
        thread::sleep(Duration::from_secs(1));
        let (status, now) = (control::state(), counters());
        let speeds: Vec<_> = now.iter().map(|(n, rx, tx)| {
            let (r0, t0) = last.iter().find(|a| &a.0 == n).map_or((*rx, *tx), |a| (a.1, a.2));
            let mbps = |new: u64, old: u64| new.saturating_sub(old) as f64 * 8.0 / 1e6;
            (n.clone(), mbps(*rx, r0), mbps(*tx, t0))
        }).collect();
        last = now;
        if handle.update(|t| (t.status, t.speeds) = (status, speeds)).is_none() { return Ok(()); }
    }
}
