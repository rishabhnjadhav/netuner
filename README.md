# Netuner

Use more than one internet connection at once. Netuner spreads connections across them; a single connection is not made faster. **Early beta.**

| System | State |
| --- | --- |
| Linux | System-wide mode and tray. Tested on CachyOS. IPv4 only. |
| Windows, macOS | SOCKS5 proxy only. Builds, but untested. |

## Install

**Linux** (needs systemd and polkit): extract the Linux download, then run `chmod +x netuner && sudo ./netuner install` and open Netuner from your app menu. The installer adds a system service and a rule that lets your user start that one service without a password. Remove with `sudo netuner uninstall`.

**Windows, macOS:** run `netuner socks` and point an app at `127.0.0.1:1080`.

Android version: https://github.com/rishabhnjadhav/netuner-android

## Not done yet

Several menu settings (greyed out), IPv6 on Linux, and system-wide mode on Windows and macOS.

## License

MIT, see [LICENSE](LICENSE). Based on Net-Merge.
