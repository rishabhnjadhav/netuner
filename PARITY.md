# Netuner parity with Net-Merge

Builds on CachyOS with rustc 1.100.1 and passes its 5 tests. Not yet tried with real network adapters.

`src/sched.rs` and `src/socks.rs` follow the real `sched.go`, `balancer.go` and `socks5.go`. The rest still comes from docs and summaries and needs checking against the source.

## Ported (Linux only)
- Adapter discovery and 3 s rescan (default route read from the main table only)
- Scheduler, per IPv4/IPv6 weights, fixed `-weight`, idle-estimate recovery
- Health probes, TCP failover,
- SOCKS5 CONNECT, `list`, `-include`
- `limit` speed caps (saved; applied to a running proxy)
- Auto-pause rules (tested module, not wired up yet)
- TUN address selection, route setup and `cleanup` (setup is not switched on). Uses the `ip` command, so a file capability alone is not enough; the original uses netlink.
- `run`: system-wide IPv4 TCP and UDP, in the foreground (tested on CachyOS).
- `on`, `off`, `quit`, `status` (tested on CachyOS); state lives in /run/netuner, unlike the original. IPv6 is not captured; UDP handling is not checked against `forward.go`.
- `tray` (not yet tested): totals, per-adapter limits, Start/Stop Merging, Quit. It cannot start the engine, and lacks the other menu settings, translations and original icons.

- Tray menu follows Net-Merge's layout; greyed entries are not implemented. Auto-Pause is wired in (not tested, not saved between runs).

- `install`, `uninstall`, Start at Sign-In (not tested): a systemd service plus a polkit rule, unlike the original.

- Windows and macOS: `list`, `limit`, `socks` only (not compiled or tested). Android: app plus Rust engine (not compiled or tested; no per-app grouping or link-speed seeding).

- Use All Adapters, Internet Check (Network's Own DNS needs NetworkManager), ISP names (from ipinfo.io), Check For Updates: not tested. The update check finds nothing while the repository is private.

- Game Mode, iPhone standby and Cool Down, menu translations: not tested. Android tethers are not detected as phones; the game check ignores the peer count.

- IPv6 capture for TCP and UDP (not tested). When no adapter has IPv6 it is left on its normal path.

## Known differences
Probe failures are set aside only while a link receives data (the original also considers uploads and recent timeouts).
Limit file format and location, auto-pause timing need checking.
No Suspect re-probing or TCP keepalive tuning. Sockets are not bound to a source IP and there is no SO_BINDTODEVICE fallback. The 15 s handshake limit is per read. Go's scheduler tests are not ported.

## Not yet ported
TUN device and packet forwarding, UDP, IPv6 mode setting, Windows, macOS, Android, tray UI, auto-pause wiring,
status/on/off/quit, autostart, other saved settings, update check, `-mtu`, `-log`, `install`, packaging.
Address-change estimate reset and OS byte counters (Netuner counts relayed bytes).
Also in the source, not ported: Game Mode, phone detection/standby/data saver, translations, adapter aliases, provider names, custom internet check, Waybar output.


The Android app is in its own repository, netuner-android.
