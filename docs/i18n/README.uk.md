<p align="center">
  <img src="../assets/logo.png" alt="Open Arctis Companion" width="112" height="112" />
</p>

<h1 align="center">Open Arctis Companion</h1>

<p align="center">
  <strong>Нативний Windows-застосунок для керування гарнітурами SteelSeries Arctis через Bluetooth — без телефона та SteelSeries GG / Sonar.</strong>
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.ru.md">Русский</a> ·
  <strong>Українська</strong> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a>
</p>

---

**Open Arctis Companion** керує гарнітурами Arctis напряму через нативний Bluetooth Windows (RFCOMM / GATT) без переривання звуку A2DP.

<p align="center">
  <img src="../screenshots/main.png" alt="Open Arctis Companion" width="820" />
</p>

## Можливості

- **Нативний Bluetooth Windows** — Winsock2 RFCOMM + WinRT BLE GATT, 100% локально без телеметрії.
- **Обмежувач гучності (EU)** — швидкий перемикач на вкладці Аудіо та в треї.
- **424 локальні пресети EQ + 10-смуговий параметричний редактор** — інтерактивна крива, імпорт/експорт Sonar JSON.
- **Автопрофілі для ігор** — автоматична зміна EQ при запуску `.exe` гри.
- **Повний контроль** — мікрофон, Sidetone, LED, ChatMix, ANC / Прозорість, Wear Sense, таймер живлення, **13 мов інтерфейсу**.

## Збірка

```powershell
npm ci
npm run build
cd src-tauri
cargo build --release
```

Ліцензія: **GPL-3.0** ([LICENSE](../../LICENSE)). Неофіційний open-source проєкт, не афілійований зі SteelSeries ApS.
