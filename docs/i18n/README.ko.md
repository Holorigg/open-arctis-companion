<p align="center">
  <img src="../assets/logo.png" alt="Open Arctis Companion" width="112" height="112" />
</p>

<h1 align="center">Open Arctis Companion</h1>

<p align="center">
  <strong>SteelSeries Arctis 헤드셋용 네이티브 Windows 블루투스 컴패니언 앱 — 스마트폰 및 SteelSeries GG / Sonar 불필요.</strong>
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <strong>한국어</strong>
</p>

---

**Open Arctis Companion**은 A2DP 오디오를 끊지 않고 Windows 네이티브 블루투스(RFCOMM / GATT)로 Arctis 헤드셋을 직접 설정합니다.

<p align="center">
  <img src="../screenshots/main.png" alt="Open Arctis Companion" width="820" />
</p>

## 주요 기능

- **Windows 네이티브 블루투스 제어** — Rust + Tauri v2, 100% 로컬 동작, 텔레메트리 없음.
- **EU 볼륨 제한기 토글** — 오디오 탭 및 시스템 트레이에서 즉시 전환.
- **424개 내장 EQ 프리셋 + 10밴드 파라메트릭 EQ 편집기** — 실시간 블루투스 적용 및 Sonar JSON 가져오기/내보내기.
- **게임 자동 프로필** — 게임 `.exe` 실행 시 EQ 자동 전환 및 종료 시 복원.
- **전체 하드웨어 제어** — 마이크, 사이드톤, 음소거 LED, ChatMix, ANC / 주변음 허용, 자동 전원 끄기, **13개 언어 지원**.

## 소스에서 빌드

```powershell
npm ci
npm run build
cd src-tauri
cargo build --release
```

라이선스: **GPL-3.0** ([LICENSE](../../LICENSE)). 비공식 오픈소스 커뮤니티 프로젝트이며 SteelSeries ApS와 무관합니다.
