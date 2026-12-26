<p align="center">
  <img src="../assets/logo.png" alt="Open Arctis Companion" width="112" height="112" />
</p>

<h1 align="center">Open Arctis Companion</h1>

<p align="center">
  <strong>Application Windows Bluetooth native pour les casques SteelSeries Arctis — sans téléphone, sans SteelSeries GG / Sonar.</strong>
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <strong>Français</strong> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a>
</p>

---

**Open Arctis Companion** configure directement votre casque Arctis via Bluetooth natif sous Windows (RFCOMM / GATT) sans couper l'audio A2DP.

<p align="center">
  <img src="../screenshots/main.png" alt="Open Arctis Companion" width="820" />
</p>

## Fonctionnalités

- **Bluetooth Windows natif** — Winsock2 RFCOMM + WinRT BLE GATT, 100 % local, zéro télémétrie.
- **Limiteur de volume (UE)** — interrupteur rapide dans l'onglet Audio et la barre système.
- **424 préréglages EQ + Éditeur paramétrique 10 bandes** — courbe interactive, application Bluetooth en direct, import/export JSON Sonar.
- **Profils automatiques de jeux** — bascule l'EQ au lancement d'un jeu (`.exe`).
- **Contrôle complet** — micro, Sidetone, LED muet, ChatMix, ANC / Transparence, mise en veille, **13 langues**.

## Compilation

```powershell
npm ci
npm run build
cd src-tauri
cargo build --release
```

Licence : **GPL-3.0** ([LICENSE](../../LICENSE)). Projet communautaire non officiel, non affilié à SteelSeries ApS.
