<p align="center">
  <img src="../assets/logo.png" alt="Open Arctis Companion" width="112" height="112" />
</p>

<h1 align="center">Open Arctis Companion</h1>

<p align="center">
  <strong>Aplicación nativa de Windows por Bluetooth para auriculares SteelSeries Arctis — sin móvil y sin SteelSeries GG / Sonar.</strong>
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a> ·
  <strong>Español</strong> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a>
</p>

---

**Open Arctis Companion** configura tus auriculares Arctis directamente mediante Bluetooth nativo de Windows (RFCOMM / GATT) sin interrumpir el audio A2DP.

<p align="center">
  <img src="../screenshots/main.png" alt="Open Arctis Companion" width="820" />
</p>

## Características

- **Bluetooth nativo en Windows** — Winsock2 RFCOMM + WinRT BLE GATT, 100 % local y sin telemetría.
- **Limitador de volumen (UE)** — acceso rápido en la pestaña Audio y en la bandeja del sistema.
- **424 preajustes EQ + Editor paramétrico de 10 bandas** — curva interactiva, aplicación en vivo por Bluetooth e importación/exportación Sonar JSON.
- **Perfiles automáticos de juegos** — cambia el EQ automáticamente al abrir cualquier juego (`.exe`).
- **Control total** — micrófono, Sidetone, LED silencio, ChatMix, ANC / Transparencia, temporizador, **13 idiomas**.

## Compilación

```powershell
npm ci
npm run build
cd src-tauri
cargo build --release
```

Licencia: **GPL-3.0** ([LICENSE](../../LICENSE)). Proyecto comunitario no oficial, sin afiliación con SteelSeries ApS.
