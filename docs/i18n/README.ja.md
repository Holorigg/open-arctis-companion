<p align="center">
  <img src="../assets/logo.png" alt="Open Arctis Companion" width="112" height="112" />
</p>

<h1 align="center">Open Arctis Companion</h1>

<p align="center">
  <strong>SteelSeries Arctis ヘッドセット向けのネイティブ Windows Bluetooth コンパニオンアプリ（SteelSeries GG / Sonar 不要）。</strong>
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <strong>日本語</strong> ·
  <a href="README.ko.md">한국어</a>
</p>

---

**Open Arctis Companion** は Windows ネイティブの Bluetooth（RFCOMM / GATT）経由で Arctis ヘッドセットを直接制御し、A2DP オーディオを途切れさせずに EQ や各種設定を変更できます。

<p align="center">
  <img src="../screenshots/main.png" alt="Open Arctis Companion" width="820" />
</p>

## 主な機能

- **Windows ネイティブ Bluetooth 制御** — Rust + Tauri v2、完全ローカル動作・テレメトリなし。
- **EU 音量リミッター切替** — オーディオ画面およびタスクトレイからワンクリック切替。
- **424 種類の内蔵 EQ プリセット + 10 バンドパラメトリック EQ エディター** — リアルタイム適用、Sonar JSON インポート/エクスポート対応。
- **ゲーム自動プロファイル** — ゲーム `.exe` の起動を検知して EQ を自動切替。
- **フル機能対応** — マイク音量、サイドトーン、ミュート LED、ChatMix、ANC / 外音取り込み、自動電源オフ、**13 言語対応**。

## ソースからビルド

```powershell
npm ci
npm run build
cd src-tauri
cargo build --release
```

ライセンス: **GPL-3.0** ([LICENSE](../../LICENSE))。非公式オープンソースプロジェクトであり、SteelSeries ApS とは無関係です。
