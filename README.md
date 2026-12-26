<p align="center">
  <img src="docs/assets/logo.png" alt="Open Arctis Companion" width="112" height="112" />
</p>

<h1 align="center">Open Arctis Companion</h1>

<p align="center">
  <strong>Native Windows Bluetooth companion app for SteelSeries Arctis headsets — no phone, no SteelSeries GG / Sonar bloat.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/License-GPL--3.0-orange.svg" alt="License: GPL-3.0" />
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6.svg" alt="Platform: Windows 10/11" />
  <img src="https://img.shields.io/badge/Built%20with-Rust%20%2B%20Tauri%20v2-FC4C02.svg" alt="Rust + Tauri v2" />
  <img src="https://img.shields.io/badge/Languages-13-02DDBC.svg" alt="13 Languages" />
</p>

<p align="center">
  <strong>English</strong> ·
  <a href="docs/i18n/README.ru.md">Русский</a> ·
  <a href="docs/i18n/README.uk.md">Українська</a> ·
  <a href="docs/i18n/README.de.md">Deutsch</a> ·
  <a href="docs/i18n/README.fr.md">Français</a> ·
  <a href="docs/i18n/README.es.md">Español</a> ·
  <a href="docs/i18n/README.zh.md">简体中文</a> ·
  <a href="docs/i18n/README.ja.md">日本語</a> ·
  <a href="docs/i18n/README.ko.md">한국어</a>
</p>

---

SteelSeries GG / Sonar doesn't configure Arctis headsets over Bluetooth on Windows — forcing you to reconnect to your phone just to switch EQ, toggle the EU volume limiter, or tweak sidetone. **Open Arctis Companion** talks directly to your headset over native Windows Bluetooth (RFCOMM / GATT) without interrupting A2DP audio.

<p align="center">
  <img src="docs/screenshots/main.png" alt="Open Arctis Companion screenshot" width="820" />
</p>

## Key Features

- **Direct Windows Bluetooth Control** — Winsock2 `AF_BTH` RFCOMM + WinRT BLE GATT. Works alongside normal Bluetooth audio with zero telemetry or cloud accounts.
- **EU Volume Limiter Toggle** — instant one-click switch on the Audio tab and Windows tray menu.
- **424 Local EQ Presets + Fuzzy Search** — full built-in game/music preset library, favorites, and Sonar JSON import/export.
- **Interactive 10-Band Parametric EQ Editor** — drag frequency/gain nodes on the curve, scroll for Q factor, apply live over Bluetooth, and save custom presets.
- **Game Auto-Profiles** — automatically switches Bluetooth / 2.4 GHz EQ when a game `.exe` launches and restores your default preset on exit.
- **Full Hardware Controls** — Microphone Volume, Sidetone, Mute LED brightness, ChatMix readout, ANC / Transparency, Wear Sense, Button Mapping, Inactivity Timer, Bluetooth Call Behavior, Firmware version check, and Factory Reset.
- **Native Desktop Integration** — Windows system tray with live battery, Favorites EQ submenu, auto-start minimized, auto-reconnect after sleep, low-battery Windows Toast alerts (≤15% / ≤10%), and **13 UI languages** with OS auto-detection.

## Supported Headsets

| Family | Models | Protocol | Status |
| :--- | :--- | :--- | :--- |
| **Arctis Nova 7** | Nova 7 Gen 2, Nova 7 / 7P / 7X / Editions | Qualcomm GAIA RFCOMM | ✅ Verified live (Nova 7 Gen 2) |
| **Arctis Nova 5** | Nova 5 / 5P / 5X Wireless | Realtek BBPro SPP | 🧪 Implemented — [report test](.github/ISSUE_TEMPLATE/device_compatibility.md) |
| **Arctis Nova 3** | Nova 3 / 3P / 3X Wireless | Realtek BBPro SPP | 🧪 Implemented — testers welcome |
| **Arctis GameBuds** | GameBuds / GameBuds X | Realtek BBPro SPP | 🧪 Implemented — testers welcome |
| **Arctis Nova Elite** | Nova Elite / S&G | Airoha BLE / SPP | 🧪 Implemented — testers welcome |
| **Arctis Nova Pro Omni** | Nova Pro Omni | Airoha BLE / SPP | 🧪 Implemented — testers welcome |

> Own a Nova 5, Nova 3, GameBuds, or Nova Elite? Open a **Device Compatibility Report** issue — feedback helps verify every family!

## Quick Start

1. Pair and connect your Arctis headset in **Windows Bluetooth Settings**.
2. Download the latest installer or portable `.exe` from [Releases](https://github.com/Holorigg/open-arctis-companion/releases/latest).
3. Launch **Open Arctis Companion** — it auto-detects and connects to your active headset.

## Build from Source

**Requirements:** Windows 10/11, [Rust](https://rustup.rs/), [Node.js 20+](https://nodejs.org/), WebView2 Runtime (pre-installed on Windows 11).

```powershell
npm ci
npm run build
cd src-tauri
cargo build --release
```

Output binary: `src-tauri/target/release/open-arctis-companion.exe` (or run `npx tauri build` for the NSIS installer).

## License & Disclaimer

Licensed under the **GNU General Public License v3.0** — see [LICENSE](LICENSE). Bundled `Inter` font is licensed under [OFL-1.1](public/fonts/OFL.txt).

> **Disclaimer:** *Open Arctis Companion* is an independent, unofficial open-source community project and is **not** affiliated with, endorsed by, or sponsored by SteelSeries ApS. *SteelSeries*, *Arctis*, *Nova*, *GameBuds*, and *Sonar* are trademarks of SteelSeries ApS.
