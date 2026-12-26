<p align="center">
  <img src="../assets/logo.png" alt="Open Arctis Companion" width="112" height="112" />
</p>

<h1 align="center">Open Arctis Companion</h1>

<p align="center">
  <strong>Нативное Windows-приложение для управления гарнитурами SteelSeries Arctis по Bluetooth — без телефона и без SteelSeries GG / Sonar.</strong>
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <strong>Русский</strong> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a>
</p>

---

SteelSeries GG / Sonar не умеет настраивать гарнитуры Arctis при подключении по Bluetooth к Windows — приходится каждый раз переподключать наушники к телефону ради смены EQ, отключения ограничителя громкости EU или настройки Sidetone. **Open Arctis Companion** работает напрямую через нативный Bluetooth Windows (RFCOMM / GATT), не прерывая воспроизведение звука.

<p align="center">
  <img src="../screenshots/main.png" alt="Open Arctis Companion" width="820" />
</p>

## Возможности

- **Прямое управление по Bluetooth в Windows** — нативный Winsock2 `AF_BTH` RFCOMM + WinRT BLE GATT, 100% локально, без аккаунтов и телеметрии.
- **Переключатель ограничителя громкости (EU)** — прямо на вкладке Аудио и в системном трее Windows.
- **424 локальных EQ-пресета** — поиск по играм, избранное, импорт и экспорт Sonar JSON.
- **10-полосный параметрический редактор EQ** — интерактивный график АЧХ, настройка Q-фактора колесом, мгновенное применение по Bluetooth и сохранение своих пресетов.
- **Автопрофили под игры** — автоматическое переключение EQ при запуске `.exe` игры и возврат базового пресета после выхода.
- **Все настройки гарнитуры** — громкость микрофона, Sidetone, яркость LED отключения микрофона, ChatMix, ANC / Прозрачность, Wear Sense, назначение кнопок, таймер автоотключения, проверка прошивки и сброс настроек.
- **Интеграция с Windows** — трей с живым зарядом батареи и быстрыми пресетами, автозапуск в трей, автопереподключение после сна ПК, уведомления о низком заряде (≤15% / ≤10%), **13 языков интерфейса** с автоопределением языка системы.

## Поддерживаемые гарнитуры

| Линейка | Модели | Протокол | Статус |
| :--- | :--- | :--- | :--- |
| **Arctis Nova 7** | Nova 7 Gen 2, Nova 7 / 7P / 7X | Qualcomm GAIA RFCOMM | ✅ Проверено вживую (Nova 7 Gen 2) |
| **Arctis Nova 5** | Nova 5 / 5P / 5X Wireless | Realtek BBPro SPP | 🧪 Реализовано — нужны тестеры |
| **Arctis Nova 3** | Nova 3 / 3P / 3X Wireless | Realtek BBPro SPP | 🧪 Реализовано — нужны тестеры |
| **Arctis GameBuds** | GameBuds / GameBuds X | Realtek BBPro SPP | 🧪 Реализовано — нужны тестеры |
| **Arctis Nova Elite** | Nova Elite / S&G | Airoha BLE / SPP | 🧪 Реализовано — нужны тестеры |
| **Arctis Nova Pro Omni** | Nova Pro Omni | Airoha BLE / SPP | 🧪 Реализовано — нужны тестеры |

## Быстрый старт и сборка

1. Сопрягите гарнитуру в **Настройках Bluetooth Windows**.
2. Скачайте установщик или portable `.exe` из раздела [Releases](https://github.com/Holorigg/open-arctis-companion/releases/latest) (или соберите из исходников):

```powershell
npm ci
npm run build
cd src-tauri
cargo build --release
```

## Лицензия и отказ от ответственности

Распространяется под лицензией **GNU GPL-3.0** ([LICENSE](../../LICENSE)). Шрифт `Inter` — [OFL-1.1](../../public/fonts/OFL.txt).

> Неофициальный open-source проект сообщества. Не аффилирован со SteelSeries ApS.
