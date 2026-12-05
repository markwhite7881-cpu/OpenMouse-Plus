<div align="center">

# OpenMouse Desktop

**A fast, native, open-source desktop app for configuring gaming mice and keyboards.**

Built with [GPUI](https://www.gpui.rs/) and Rust on top of [`@openmouse/protocol`](https://github.com/OpenMouse-Project/mouse-protocol) and [`@openmouse/keyboard-protocol`](https://github.com/OpenMouse-Project/keyboard-protocol).

[![Latest Release](https://img.shields.io/github/v/release/OpenMouse-Project/Desktop?style=flat-square&color=5dde89)](https://github.com/OpenMouse-Project/Desktop/releases/latest)
[![License](https://img.shields.io/github/license/OpenMouse-Project/Desktop?style=flat-square)](LICENSE)
[![Windows](https://img.shields.io/badge/Windows-x86__64-0078d4?style=flat-square)](https://github.com/OpenMouse-Project/Desktop/releases/latest/download/OpenMouseDesktopSetup.exe)
[![macOS](https://img.shields.io/badge/macOS-Apple%20Silicon-000000?style=flat-square)](https://github.com/OpenMouse-Project/Desktop/releases/latest/download/OpenMouse.dmg)
[![Linux](https://img.shields.io/badge/Linux-x86__64-fcc624?style=flat-square&logoColor=black)](#linux)

<br />

<img src="docs/screenshots/overview.jpg" alt="OpenMouse Desktop Overview" width="900" />

</div>

---

## Features

This local Turnscale edition adds **Games → game profile → Performance → Match sensitivity**.
On Windows, OpenMouse can match a game's horizontal hip-fire sensitivity from ordinary play, including games with no known conversion formula.

1. Choose a game that already feels right and click **Use this game as reference** in its mouse profile. You can skip this step if the panel already shows your preferred reference.
2. Open the target game's mouse profile and click **Auto-match DPI**. Use **Games → Add game or app** to add a missing executable.
3. For Deadlock and Counter-Strike 2, OpenMouse checks the active Steam account's saved sensitivity when you click. With readable standard horizontal settings it can save a reference or match DPI without launching the game. If you have changed settings in a game that is still open, ensure it has saved them first.
4. When the game has no usable saved settings, switch to it and play. The panel shows capture progress. OpenMouse compares horizontal mouse movement with visible camera rotation in both directions at different speeds. Before saving, it checks the result against at least one turn with the mouse briefly stationary before and after it. It saves the closest supported DPI to the game profile and restores the previous settings on exit.

Capture allows up to three minutes with the game in the foreground and up to fifteen minutes overall, including launch time. Frames are processed in memory and discarded. If capture times out, the panel explains which signals were available and keeps the previous profile. Repeat the match after changing the game's look settings.

The calculator also supports direct conversions for Counter-Strike 2, Deadlock and VALORANT with standard horizontal settings, importing saved Steam sensitivity for CS2 and Deadlock on Windows. It accepts existing Turnscale calibrations and a manually specified reference distance in cm/360°.

- **100+ Gaming Mice & Keyboards** - Powered by [`@openmouse/protocol`](https://github.com/OpenMouse-Project/mouse-protocol) (109+ mouse drivers) and [`@openmouse/keyboard-protocol`](https://github.com/OpenMouse-Project/keyboard-protocol), covering DPI stages, polling rate, lift-off distance, motion sync, macros, button remapping, onboard profiles, HE actuation / rapid trigger, and lighting.
- **Native Performance** - GPU-accelerated Rust UI via GPUI with direct native HID access and an embedded QuickJS driver runtime. No Electron, no background bloat.
- **Automatic Game Profiles** - Detects installed Steam, Epic, and Proton/Wine games and automatically switches mouse settings when you launch a game.
- **Marketplace & Theme Studio** - Browse and install community CSS themes or design your own in the built-in visual **Theme Studio** with live app preview, color pickers, and synced CSS editing.
- **Cross-Platform Tray & Updates** - System tray with live battery status on Windows, macOS, and Linux (`StatusNotifierItem`), plus SHA-256 verified automatic in-app updates across Windows, macOS, and Linux.
- **Safe & Transparent** - Re-reads device state after writes, asks before destructive resets, and keeps serial numbers and personal paths out of local logs.

## Screenshots

| Device Tuning & Per-Game Profiles | Automatic Game Detection |
| :---: | :---: |
| <img src="docs/screenshots/device-performance.jpg" alt="Per-game device performance tuning" /> | <img src="docs/screenshots/games.jpg" alt="Games library with running game detection" /> |
| **Community Theme Marketplace** | **Visual Theme Studio** |
| <img src="docs/screenshots/marketplace.jpg" alt="Community CSS Theme Marketplace" /> | <img src="docs/screenshots/theme-studio.jpg" alt="OpenMouse Desktop Theme Studio" /> |

---

## Download & Install

### Windows
Download and run the installer from the latest release:
- **[OpenMouseDesktopSetup.exe](https://github.com/OpenMouse-Project/Desktop/releases/latest/download/OpenMouseDesktopSetup.exe)** (x86_64)

### macOS
Download the disk image and drag **OpenMouse.app** to Applications:
- **[OpenMouse.dmg](https://github.com/OpenMouse-Project/Desktop/releases/latest/download/OpenMouse.dmg)** (Apple Silicon / arm64)

### Linux
`x86_64` portable build (compiled on Ubuntu 22.04 / `glibc 2.35`, compatible with Ubuntu 22.04+, Debian 12+, Fedora, Arch/CachyOS, and openSUSE).

Run the interactive CLI installer - it detects your distro (`pacman`, `apt`, `dnf`, `zypper`), installs missing runtime libraries, verifies the SHA-256 checksum, sets up the mouse-only `udev` rule so no root is needed at runtime, and adds an app-menu launcher:

```bash
curl -fsSL https://raw.githubusercontent.com/OpenMouse-Project/Desktop/main/install-linux.sh | bash
```

Pass flags after `--` (e.g. `--autostart`, `--system`, `--tag v1.1.2`, `--uninstall`, or `--help`):
```bash
curl -fsSL https://raw.githubusercontent.com/OpenMouse-Project/Desktop/main/install-linux.sh | bash -s -- --autostart
```

Or download `openmouse-desktop-linux-x86_64.tar.gz` and its `.sha256` directly from [GitHub Releases](https://github.com/OpenMouse-Project/Desktop/releases/latest). Re-run the installer anytime to update.

---

## Project Layout

| Path | Purpose |
|---|---|
| `gpui/` | Native GPUI desktop app (`gpui/js/` holds the bundled TypeScript driver bridge, layouts, and game profiles; `gpui/installer/` builds the Windows setup exe). |
| `crates/openmouse-hid` | Native cross-platform HID transport. |
| `crates/openmouse-presence` | Discord Rich Presence integration. |
| `marketplace-worker/` | Cloudflare Worker + R2 backend for community Marketplace themes and Discord OAuth publishing. |
| `public/` | `games.json` catalog and fallback device artwork. |
| `install-linux.sh` | Portable Linux x86_64 CLI installer. |

---

## Building from Source

Requires [Rust](https://rustup.rs/) and [Node.js](https://nodejs.org/).

```bash
npm ci                 # installs esbuild + protocol drivers (used by gpui/build.rs)
cd gpui
cargo run              # debug build
cargo test
cargo build --release
```

> **Profiling note:** Debug builds keep ~3× the resident memory of optimized builds. For realistic memory/CPU measurements, build the CI profile:
> ```bash
> cargo build --profile ci
> ./target/ci/openmouse-gpui
> ```

**UI testing without hardware:** Set `OPENMOUSE_MOCK=slx` (or `ulx`, `x3`, comma-separated; append `!` to hide real devices) to populate mock devices.

Releases are cut by pushing a `v*.*.*` tag (see `.github/workflows/release.yml`).

---

<details>
<summary><strong>Roadmap &amp; Engineering Checklist</strong> (click to expand)</summary>

The goal is to support every device in the mouse and keyboard protocols with its controls, and to let the app update itself cleanly across platforms.

### Mice

`@openmouse/protocol` 0.62.0 has 109 driver entries. The app picks them up automatically, but each control has to be wired in by hand.

- [x] Edit DPI stages (value, X and Y, count, colour, active stage) on the 48 drivers that can write them; six write-only SteelSeries drivers stay read-only
- [x] Wire up the settings that need no editor of their own: 32 of 618 driver setting methods have no control
- [x] Macro editors (ATK, K'snake, WALLHACK, Xiaomi) and Xiaomi keyboard shortcuts
- [x] Names (Logitech, Finalmouse profiles), Logitech stored DPI stages and bunny hop, SteelSeries button maps and proximity
- [x] DPI on the Instant A825, and separate axes on Incott
- [ ] Not possible yet, for want of support in the protocol library:
  - [ ] LEOBOG macros: the driver refuses uploads
  - [ ] Finalmouse profile contents: the units of two fields are unconfirmed
- Every other setter without a control is internal or duplicates one that exists
- [x] Live magnetic button travel, Keychron Nape key and dial remapping, and factory or button resets where a driver has them
- [x] Wooting needs nothing here: it is a keyboard, and is found as one
- [ ] Check each brand on real hardware or a mock, and track which are verified

### Keyboards

Keyboards come from `@openmouse/keyboard-protocol` 1.8.0. Each shows what it reports about itself. Wuque Studio boards can also change polling rate, per-key actuation and rapid trigger sensitivity, key assignments and lighting (checked on a BABAO60 HE).

- [x] Detect keyboards using its driver registry
- [x] Detect VIA boards (not yet tried on one)
- [x] Add keyboard cards and pages to the UI
- [ ] Build shared controls, as each driver allows:
  - [x] Actuation, rapid trigger sensitivity, key remapping, layers and lighting (Wuque Studio)
  - [ ] Switching rapid trigger on and off, which needs the Wuque mode values
  - [ ] Profiles, macros and advanced keys
  - [ ] The same for other brands, including VIA remapping (needs each board's definition file)
- [ ] Support each driver:
  - [ ] Wooting
  - [ ] Razer
  - [ ] Logitech
  - [ ] SteelSeries
  - [ ] Keychron
  - [ ] ATK
  - [ ] MCHOSE
  - [ ] Glorious
  - [ ] Arbiter Studio
  - [x] Wuque Studio
  - [ ] Kochi
  - [ ] VIA
- [x] Add keyboard mocks and tests

### Desktop app updates

- [x] Publish releases with SHA-256 checksums (`latest.json`)
- [x] Download the installer inside the app, with progress
- [x] Verify its SHA-256 before running it
- [x] Close the app, install and relaunch (Windows + macOS automatic `.app` swap)
- [x] Handle failed or interrupted updates
- [ ] Code-sign the Windows build
- [ ] Sign and notarize macOS `.dmg` builds (currently ad-hoc signed)
- [x] Fix "View release" on macOS
- [x] Add an automatic updates setting

### Logging and crash reporting

- [x] Write log files with a size limit, including device connections, failed reads and writes, and update checks
- [x] Capture errors from the embedded JavaScript drivers
- [x] Add a panic handler that saves a crash report with the app version, OS and backtrace
- [x] Offer to show or export the report on the next launch; send nothing without the user's consent
- [x] Add an "Open logs folder" button
- [x] Keep serial numbers and personal file paths out of logs and reports
- [x] Keep function names in release backtraces

### Safe device writes

- [x] Show an error when a write fails or is unsupported
- [x] Re-read the setting after a write, so the UI shows what the device has
- [x] Ask for confirmation before resets and other risky changes
- [ ] Check writes and read-backs on real hardware, brand by brand

### Report my device

- [ ] Add a "Report my device" button for hardware we do not own
- [ ] Export the vendor and product IDs, HID descriptors and app version, without serial numbers
- [ ] Show the report to the user before anything is shared

### Linux

- [x] Build and run the app on Linux
- [x] Get HID access without root, with udev rules
- [x] System tray (`ksni`), Steam/Proton game detection, and autostart
- [x] Add a Linux build workflow
- [x] Package it and include it in every stable release (`openmouse-desktop-linux-x86_64.tar.gz`)
- [x] Automatic in-app self-updates on Linux (extracts verified tarball, atomically swaps the binary, and relaunches)

</details>

---

## License

Licensed under [AGPL-3.0-or-later](LICENSE).
