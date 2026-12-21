<p align="center">
  <img src="../assets/banner.svg" alt="w2a — Windows zu Android" width="100%">
</p>

<p align="center">
  <a href="../../README.md">🇫🇷 Français</a> · <a href="README.en.md">🇬🇧 English</a> · <a href="README.es.md">🇪🇸 Español</a> · 🇩🇪 <b>Deutsch</b> · <a href="README.it.md">🇮🇹 Italiano</a> · <a href="README.pt-BR.md">🇧🇷 Português</a> · <a href="README.ru.md">🇷🇺 Русский</a> · <a href="README.zh-CN.md">🇨🇳 简体中文</a> · <a href="README.ja.md">🇯🇵 日本語</a> · <a href="README.ko.md">🇰🇷 한국어</a> · <a href="README.ar.md">🇸🇦 العربية</a> · <a href="README.hi.md">🇮🇳 हिन्दी</a>
</p>

<h1 align="center">Windows-to-Android CLI <code>w2a</code></h1>

<p align="center">
  <b>Verwandelt Windows-Kommandozeilenprogramme in eigenständige, signierte und verifizierte Android-Apps.</b><br>
  Ohne Gradle, ohne Root, ohne Termux.
</p>

<p align="center">
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Version" src="https://img.shields.io/badge/version-0.2.0-3ddc84">
  <img alt="Lizenz" src="https://img.shields.io/badge/lizenz-MIT%20%7C%20Apache--2.0-blue">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust">
  <img alt="Android" src="https://img.shields.io/badge/Android-API%2024--36-3DDC84?logo=android&logoColor=white">
  <img alt="MCP" src="https://img.shields.io/badge/MCP-6%20Tools-8A2BE2">
</p>

> Dies ist eine Übersetzung. Maßgeblich ist die [französische README](../../README.md).

## Warum

Viele nützliche Werkzeuge gibt es nur als Windows-Konsolenprogramme. `w2a` macht sie auf einem Android-Telefon nutzbar, **in einer echten App**, ohne dass Termux oder eine Linux-Distribution installiert werden muss.

**Roadmap:**

1. ✅ **Portable Konsolen-Apps**: C, C++, Rust, Go und Python, mit Terminal-Darstellung (ANSI, TUI, interaktive Menüs).
2. 🔜 **Grafische Anwendungen**: nur Software, keine Spiele.

## Demo

<p align="center">
  <img src="../assets/demo-python-menu.png" alt="f-ck_data_brokers auf Android" width="260">
  &nbsp;&nbsp;
  <img src="../assets/demo-python-hello.png" alt="python-hello auf Android" width="260">
</p>

Das echte Python-Projekt [f-ck_data_brokers](https://databrokers.dev/) ([GitHub](https://github.com/gary23w/f-ck_data_brokers)) (81 Dateien, interaktives Menü), als APK gebaut und auf einem Android-14-Emulator verifiziert.

## Funktionsweise

<p align="center"><img src="../assets/pipeline.svg" alt="inspect → plan → build → verify" width="100%"></p>

| Sprache | Methode | Inhalt der APK |
|---|---|---|
| C / C++ | `ndk` | mit dem NDK kompiliertes natives Binary |
| Rust | `ndk` | Binary aus `cargo build --target *-linux-android` |
| Go | `ndk` | Binary mit `GOOS=android` (cgo + NDK) |
| Python | `runtime` | offizielles CPython 3.14 für Android, Standardbibliothek und Ihr Code |
| `.exe` ohne Quellen | `hybrid` | nur Analyse |

Jede APK enthält ein **natives Android-Terminal** (PTY, 24-Bit-Farben, Tastenleiste mit ESC/TAB/CTRL/Pfeilen). Sie wird für `arm64-v8a` und `x86_64` gebaut, mit v2/v3 signiert und auf 16 KiB ausgerichtet (Anforderung ab Android 15).

## Schnellstart

```powershell
pwsh ./scripts/setup-android-sdk.ps1      # Android-SDK, NDK, Emulator
pwsh ./scripts/setup-python-android.ps1   # nur für Python-Projekte
cargo build --release

w2a doctor
w2a inspect C:\projekte\hallo
w2a plan    C:\projekte\hallo --yes
w2a build   C:\projekte\hallo
w2a verify  C:\projekte\hallo --expect "Hallo"
```

Berichte, Protokolle und Screenshots bleiben in `.w2a/` im Projekt. **Die Quellen werden nie verändert.**

## Für KI-Agenten (MCP)

`w2a-mcp` ist ein MCP-Server (JSON-RPC über stdio) mit 6 Werkzeugen: `w2a_inspect`, `w2a_get_report`, `w2a_list_targets`, `w2a_plan_conversion`, `w2a_build_apk` und `w2a_get_artifact`. Ein Build erfordert `confirm: true`. Siehe [`SKILL.md`](../../SKILL.md).

## Schutzmechanismen

- Kein Build ohne **bestätigten** Plan. Ändern sich die Quellen danach, wird der Build abgelehnt (`PLAN_STALE`).
- Pfade bleiben auf das Projekt beschränkt, Schreibvorgänge sind atomar.
- Stabile Fehlercodes (`TOOLCHAIN_MISSING`, `OUTPUT_MISMATCH`, `TIMEOUT`…), jeweils mit Lösungshinweis.

## Aktuelle Grenzen

- **Python**: nur Standardbibliothek und reiner Python-Code des Projekts. pip-Abhängigkeiten werden noch nicht eingebunden (ca. 32 MiB für zwei ABIs).
- **Node**: wird erkannt, ist aber noch nicht baubar.
- **Windows-GUI** (Win32, WinForms, WPF): Schritt 2 der Roadmap.

## Lizenz

**MIT** oder **Apache-2.0**, nach Wahl. Python-APKs enthalten CPython (PSF-Lizenz): siehe [`THIRD_PARTY_LICENSES.md`](../../THIRD_PARTY_LICENSES.md).
