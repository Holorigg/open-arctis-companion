<p align="center">
  <img src="../assets/logo.png" alt="Open Arctis Companion" width="112" height="112" />
</p>

<h1 align="center">Open Arctis Companion</h1>

<p align="center">
  <strong>Native Windows-Bluetooth-Begleit-App für SteelSeries Arctis Headsets — ohne Smartphone, ohne SteelSeries GG / Sonar.</strong>
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.uk.md">Українська</a> ·
  <strong>Deutsch</strong> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a>
</p>

---

SteelSeries GG / Sonar unterstützt keine Bluetooth-Konfiguration unter Windows. **Open Arctis Companion** kommuniziert direkt über natives Windows-Bluetooth (RFCOMM / GATT) mit deinem Headset — ohne das laufende A2DP-Audio zu unterbrechen.

<p align="center">
  <img src="../screenshots/main.png" alt="Open Arctis Companion" width="820" />
</p>

## Funktionen

- **Natives Windows-Bluetooth** — Winsock2 RFCOMM + WinRT BLE GATT, 100 % lokal, keine Telemetrie.
- **EU-Lautstärkebegrenzung** — sofort umschaltbar im Audio-Tab und im System-Tray.
- **424 lokale EQ-Presets + 10-Band-Parametrischer EQ-Editor** — interaktive Kurve, Live-Bluetooth-Anwendung, Sonar-JSON-Import/Export.
- **Automatische Spielprofile** — wechselt den EQ automatisch beim Start eines Spiels (`.exe`).
- **Komplette Headset-Steuerung** — Mikrofon, Sidetone, Mute-LED, ChatMix, ANC / Transparenz, Wear Sense, Inaktivitäts-Timer, Firmware-Check, **13 Sprachen**.

## Kompilieren

```powershell
npm ci
npm run build
cd src-tauri
cargo build --release
```

Lizenz: **GPL-3.0** ([LICENSE](../../LICENSE)). Inoffizielles Open-Source-Community-Projekt, nicht verbunden mit SteelSeries ApS.
