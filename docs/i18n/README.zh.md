<p align="center">
  <img src="../assets/logo.png" alt="Open Arctis Companion" width="112" height="112" />
</p>

<h1 align="center">Open Arctis Companion</h1>

<p align="center">
  <strong>适用于 SteelSeries Arctis 赛睿寒冰耳机的原生 Windows 蓝牙控制工具 — 无需手机，无需安装 SteelSeries GG / Sonar。</strong>
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.es.md">Español</a> ·
  <strong>简体中文</strong> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a>
</p>

---

**Open Arctis Companion** 通过 Windows 原生蓝牙（RFCOMM / GATT）直接调节 Arctis 系列耳机，不中断正常蓝牙音频播放。

<p align="center">
  <img src="../screenshots/main.png" alt="Open Arctis Companion" width="820" />
</p>

## 核心特性

- **Windows 原生蓝牙直连** — Rust + Tauri v2，100% 本地运行，无账号、无遥测。
- **欧盟音量限制器开关 (EU Volume Limiter)** — 音频页与系统托盘一键开关。
- **424 个本地 EQ 预设 + 10 段参量均衡器** — 可拖拽频响曲线、蓝牙实时生效、支持 Sonar JSON 导入导出。
- **游戏自动配置** — 检测游戏 `.exe` 启动自动切换 EQ，退出自动恢复默认。
- **完整硬件控制** — 麦克风增益、侧音 (Sidetone)、静音灯亮度、ChatMix、ANC 降噪/通透、自动关机定时器、**13 种界面语言**。

## 从源码构建

```powershell
npm ci
npm run build
cd src-tauri
cargo build --release
```

许可证：**GPL-3.0** ([LICENSE](../../LICENSE))。本项目为非官方开源社区工具，与 SteelSeries ApS 无关。
