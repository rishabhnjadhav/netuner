# Netuner

<p align="center">
  <img src="assets/netuner.svg" width="110" alt="Netuner logo" />
</p>

<h3 align="center">One connection is good. Multiple are better.</h3>

<p align="center">
  Combine multiple network interfaces into one intelligent connection experience.
</p>

<p align="center">
  <a href="https://github.com/rishabhnjadhav/netuner/releases">Downloads</a> ·
  <a href="https://github.com/rishabhnjadhav/netuner/issues">Issues</a> ·
  <a href="https://github.com/rishabhnjadhav/netuner-android">Android</a>
</p>

---

## What is Netuner?

Netuner is a multi-interface network manager built in Rust. It distributes connections across available network interfaces, monitors their health, and adapts to changing network conditions.

Use Wi-Fi, Ethernet, USB tethering and other available connections together, with intelligent scheduling and automatic failover.

**One application. Multiple paths. Smarter networking.**

## Features

- **Intelligent Load Balancing** — Dynamically distributes connections across available interfaces.
- **Adaptive Scheduling** — Adjusts interface selection using observed throughput and network conditions.
- **Automatic Failover** — Detects unhealthy connections and retries through available alternatives.
- **Interface Monitoring** — Discovers network adapters and continuously checks connectivity.
- **SOCKS5 Proxy** — Route supported application traffic through Netuner.
- **System-wide Routing** — Linux TUN-based routing for system-wide traffic.
- **Bandwidth Limits** — Configure per-interface speed limits.
- **Desktop Tray** — Manage networking from the system tray.
- **Automatic Pause** — Configurable pause behaviour based on network conditions.

## Platform support

| Platform | Support |
|---|---|
| Linux | SOCKS5 + system-wide routing + tray |
| Windows | SOCKS5 |
| macOS | SOCKS5 |

Linux system-wide mode currently supports IPv4 TCP and UDP. Other platform capabilities and configurations are still evolving.

## Getting started

### Linux

Requires systemd and polkit.

1. Download the Linux release.
2. Extract the archive.
3. Run:

```bash
chmod +x netuner
sudo ./netuner install
```

Launch Netuner from your application menu.

To uninstall:

```bash
sudo netuner uninstall
```

### Windows / macOS

Start the SOCKS5 proxy:

```bash
netuner socks
```

Default proxy address:

```text
127.0.0.1:1080
```

Configure your application to use this SOCKS5 proxy.

## Architecture

Netuner is written in Rust and uses asynchronous networking for its forwarding engine.

Its core components include:

- Network interface discovery
- Adaptive connection scheduler
- Health monitoring and failover
- SOCKS5 proxy
- Linux TUN packet forwarding
- Bandwidth management

## Android

Netuner is also available on Android, with native network integration.

→ [Netuner for Android](https://github.com/rishabhnjadhav/netuner-android)

## License

MIT License. See [LICENSE](LICENSE).
