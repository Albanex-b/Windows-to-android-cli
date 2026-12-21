<p align="center">
  <img src="../assets/banner.svg" alt="w2a — из Windows в Android" width="100%">
</p>

<p align="center">
  <a href="../../README.md">🇫🇷 Français</a> · <a href="README.en.md">🇬🇧 English</a> · <a href="README.es.md">🇪🇸 Español</a> · <a href="README.de.md">🇩🇪 Deutsch</a> · <a href="README.it.md">🇮🇹 Italiano</a> · <a href="README.pt-BR.md">🇧🇷 Português</a> · 🇷🇺 <b>Русский</b> · <a href="README.zh-CN.md">🇨🇳 简体中文</a> · <a href="README.ja.md">🇯🇵 日本語</a> · <a href="README.ko.md">🇰🇷 한국어</a> · <a href="README.ar.md">🇸🇦 العربية</a> · <a href="README.hi.md">🇮🇳 हिन्दी</a>
</p>

<h1 align="center">Windows-to-Android CLI <code>w2a</code></h1>

<p align="center">
  <b>Превращает консольные программы Windows в самостоятельные, подписанные и проверенные Android-приложения.</b><br>
  Без Gradle, без root, без Termux.
</p>

<p align="center">
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Версия" src="https://img.shields.io/badge/version-0.2.0-3ddc84">
  <img alt="Лицензия" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-blue">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust">
  <img alt="Android" src="https://img.shields.io/badge/Android-API%2024--36-3DDC84?logo=android&logoColor=white">
  <img alt="MCP" src="https://img.shields.io/badge/MCP-6%20tools-8A2BE2">
</p>

> Это перевод. Эталонная версия — [README на французском](../../README.md).

## Зачем

Многие полезные инструменты существуют только как консольные программы для Windows. `w2a` позволяет пользоваться ими на Android-телефоне **в настоящем приложении**, без установки Termux или дистрибутива Linux.

**Дорожная карта:**

1. ✅ **Переносимые консольные приложения**: C, C++, Rust, Go и Python, с отрисовкой терминала (ANSI, TUI, интерактивные меню).
2. 🔜 **Графические приложения**: только программы, без игр.

## Демонстрация

<p align="center">
  <img src="../assets/demo-python-menu.png" alt="f-ck_data_brokers на Android" width="260">
  &nbsp;&nbsp;
  <img src="../assets/demo-python-hello.png" alt="python-hello на Android" width="260">
</p>

Реальный Python-проект [f-ck_data_brokers](https://databrokers.dev/) ([GitHub](https://github.com/gary23w/f-ck_data_brokers)) (81 файл, интерактивное меню) собран в APK и проверен на эмуляторе Android 14.

## Как это работает

<p align="center"><img src="../assets/pipeline.svg" alt="inspect → plan → build → verify" width="100%"></p>

| Язык | Метод | Содержимое APK |
|---|---|---|
| C / C++ | `ndk` | нативный бинарный файл, собранный NDK |
| Rust | `ndk` | бинарный файл `cargo build --target *-linux-android` |
| Go | `ndk` | бинарный файл `GOOS=android` (cgo + NDK) |
| Python | `runtime` | официальный CPython 3.14 для Android, стандартная библиотека и ваш код |
| `.exe` без исходников | `hybrid` | только анализ |

Каждый APK содержит **нативный терминал Android** (PTY, 24-битный цвет, ряд клавиш ESC/TAB/CTRL/стрелки). Сборка для `arm64-v8a` и `x86_64`, подпись v2/v3, выравнивание 16 КиБ (требование Android 15+).

## Быстрый старт

```powershell
pwsh ./scripts/setup-android-sdk.ps1      # Android SDK, NDK, эмулятор
pwsh ./scripts/setup-python-android.ps1   # только для Python-проектов
cargo build --release

w2a doctor
w2a inspect C:\projects\hello
w2a plan    C:\projects\hello --yes
w2a build   C:\projects\hello
w2a verify  C:\projects\hello --expect "Привет"
```

Отчёты, журналы и скриншоты хранятся в `.w2a/` внутри проекта. **Исходники никогда не изменяются.**

## Для ИИ-агентов (MCP)

`w2a-mcp` — MCP-сервер (JSON-RPC через stdio) с 6 инструментами: `w2a_inspect`, `w2a_get_report`, `w2a_list_targets`, `w2a_plan_conversion`, `w2a_build_apk`, `w2a_get_artifact`. Для сборки нужен `confirm: true`. См. [`SKILL.md`](../../SKILL.md).

## Защитные механизмы

- Никакой сборки без **подтверждённого** плана. Если исходники изменились после плана, сборка отклоняется (`PLAN_STALE`).
- Пути ограничены проектом, запись атомарна.
- Стабильные коды ошибок (`TOOLCHAIN_MISSING`, `OUTPUT_MISMATCH`, `TIMEOUT`…), у каждого есть подсказка по исправлению.

## Текущие ограничения

- **Python**: только стандартная библиотека и чистый Python-код проекта. Зависимости pip пока не включаются (около 32 МиБ на две ABI).
- **Node**: распознаётся, но пока не собирается.
- **GUI Windows** (Win32, WinForms, WPF): этап 2 дорожной карты.

## Лицензия

**MIT** или **Apache-2.0** на ваш выбор. Python-APK распространяют CPython (лицензия PSF): см. [`THIRD_PARTY_LICENSES.md`](../../THIRD_PARTY_LICENSES.md).
