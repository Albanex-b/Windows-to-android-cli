<p align="center">
  <img src="../assets/banner.svg" alt="w2a — Windows to Android" width="100%">
</p>

<p align="center">
  <a href="../../README.md">🇫🇷 Français</a> · 🇬🇧 <b>English</b> · <a href="README.es.md">🇪🇸 Español</a> · <a href="README.de.md">🇩🇪 Deutsch</a> · <a href="README.it.md">🇮🇹 Italiano</a> · <a href="README.pt-BR.md">🇧🇷 Português</a> · <a href="README.ru.md">🇷🇺 Русский</a> · <a href="README.zh-CN.md">🇨🇳 简体中文</a> · <a href="README.ja.md">🇯🇵 日本語</a> · <a href="README.ko.md">🇰🇷 한국어</a> · <a href="README.ar.md">🇸🇦 العربية</a> · <a href="README.hi.md">🇮🇳 हिन्दी</a>
</p>

<h1 align="center">Windows-to-Android CLI <code>w2a</code></h1>

<p align="center">
  <b>Turn your Windows command-line programs into standalone, signed and verified Android apps.</b><br>
  No Gradle, no root, no Termux.
</p>

<p align="center">
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Version" src="https://img.shields.io/badge/version-0.2.0-3ddc84">
  <img alt="License" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-blue">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust">
  <img alt="Android" src="https://img.shields.io/badge/Android-API%2024--36-3DDC84?logo=android&logoColor=white">
  <img alt="MCP" src="https://img.shields.io/badge/MCP-6%20tools-8A2BE2">
</p>

> This is a translation. The [French README](../../README.md) is the reference version.

## Why

Many useful tools only exist as Windows command-line programs. `w2a` makes them usable on an Android phone, **inside a real app**, without asking the user to install Termux or a Linux distribution.

**Roadmap:**

1. ✅ **Portable console apps**: C, C++, Rust, Go and Python, with terminal rendering (ANSI, TUI, interactive menus).
2. 🔜 **Graphical apps**: software only, no games.

## Demo

<p align="center">
  <img src="../assets/demo-python-menu.png" alt="f-ck_data_brokers on Android" width="260">
  &nbsp;&nbsp;
  <img src="../assets/demo-python-hello.png" alt="python-hello on Android" width="260">
</p>

The real Python project [f-ck_data_brokers](https://databrokers.dev/) ([GitHub](https://github.com/gary23w/f-ck_data_brokers)) (81 files, interactive menu) converted to an APK and verified on an Android 14 emulator.

## How it works

<p align="center"><img src="../assets/pipeline.svg" alt="inspect → plan → build → verify" width="100%"></p>

| Language | Method | APK contents |
|---|---|---|
| C / C++ | `ndk` | native binary built with the NDK |
| Rust | `ndk` | `cargo build --target *-linux-android` binary |
| Go | `ndk` | `GOOS=android` binary (cgo + NDK) |
| Python | `runtime` | official CPython 3.14 for Android, standard library and your code |
| `.exe` without sources | `hybrid` | analysis only |

Each APK ships a **native Android terminal** (PTY, 24-bit colors, ESC/TAB/CTRL/arrow key row). It is built for `arm64-v8a` and `x86_64`, signed with v2/v3 and 16 KiB aligned (Android 15+ requirement).

## Quick start

```powershell
pwsh ./scripts/setup-android-sdk.ps1      # Android SDK, NDK, emulator
pwsh ./scripts/setup-python-android.ps1   # Python projects only
cargo build --release

w2a doctor
w2a inspect C:\projects\hello
w2a plan    C:\projects\hello --yes
w2a build   C:\projects\hello
w2a verify  C:\projects\hello --expect "Hello"
```

Reports, logs and screenshots stay in `.w2a/` inside the project. **Sources are never modified.**

## For AI agents (MCP)

`w2a-mcp` is an MCP server (JSON-RPC over stdio) with 6 tools: `w2a_inspect`, `w2a_get_report`, `w2a_list_targets`, `w2a_plan_conversion`, `w2a_build_apk`, `w2a_get_artifact`. Building requires `confirm: true`. See [`SKILL.md`](../../SKILL.md).

## Safeguards

- No build without a **confirmed** plan; stale plans are refused (`PLAN_STALE`).
- Paths are confined to the project; writes are atomic.
- Stable error codes (`TOOLCHAIN_MISSING`, `OUTPUT_MISMATCH`, `TIMEOUT`…) with a hint.

## Current limits

- **Python**: standard library and pure-Python project code only; pip dependencies are not bundled yet (~32 MiB for two ABIs).
- **Node**: detected, not buildable yet.
- **Windows GUI** (Win32, WinForms, WPF): roadmap step 2.

## License

**MIT** or **Apache-2.0**, at your option. Python APKs redistribute CPython (PSF license): see [`THIRD_PARTY_LICENSES.md`](../../THIRD_PARTY_LICENSES.md).
