<p align="center">
  <img src="../assets/banner.svg" alt="w2a — da Windows ad Android" width="100%">
</p>

<p align="center">
  <a href="../../README.md">🇫🇷 Français</a> · <a href="README.en.md">🇬🇧 English</a> · <a href="README.es.md">🇪🇸 Español</a> · <a href="README.de.md">🇩🇪 Deutsch</a> · 🇮🇹 <b>Italiano</b> · <a href="README.pt-BR.md">🇧🇷 Português</a> · <a href="README.ru.md">🇷🇺 Русский</a> · <a href="README.zh-CN.md">🇨🇳 简体中文</a> · <a href="README.ja.md">🇯🇵 日本語</a> · <a href="README.ko.md">🇰🇷 한국어</a> · <a href="README.ar.md">🇸🇦 العربية</a> · <a href="README.hi.md">🇮🇳 हिन्दी</a>
</p>

<h1 align="center">Windows-to-Android CLI <code>w2a</code></h1>

<p align="center">
  <b>Trasforma i tuoi programmi a riga di comando per Windows in app Android autonome, firmate e verificate.</b><br>
  Senza Gradle, senza root, senza Termux.
</p>

<p align="center">
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Versione" src="https://img.shields.io/badge/versione-0.2.0-3ddc84">
  <img alt="Licenza" src="https://img.shields.io/badge/licenza-MIT%20%7C%20Apache--2.0-blue">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust">
  <img alt="Android" src="https://img.shields.io/badge/Android-API%2024--36-3DDC84?logo=android&logoColor=white">
  <img alt="MCP" src="https://img.shields.io/badge/MCP-6%20strumenti-8A2BE2">
</p>

> Questa è una traduzione. La versione di riferimento è il [README in francese](../../README.md).

## Perché

Molti strumenti utili esistono solo come programmi da console Windows. `w2a` li rende utilizzabili su un telefono Android, **dentro una vera app**, senza chiedere all'utente di installare Termux o una distribuzione Linux.

**Roadmap:**

1. ✅ **App da console portabili**: C, C++, Rust, Go e Python, con resa da terminale (ANSI, TUI, menu interattivi).
2. 🔜 **App grafiche**: solo software, niente giochi.

## Demo

<p align="center">
  <img src="../assets/demo-python-menu.png" alt="f-ck_data_brokers su Android" width="260">
  &nbsp;&nbsp;
  <img src="../assets/demo-python-hello.png" alt="python-hello su Android" width="260">
</p>

Il vero progetto Python [f-ck_data_brokers](https://databrokers.dev/) ([GitHub](https://github.com/gary23w/f-ck_data_brokers)) (81 file, menu interattivo), convertito in APK e verificato su un emulatore Android 14.

## Come funziona

<p align="center"><img src="../assets/pipeline.svg" alt="inspect → plan → build → verify" width="100%"></p>

| Linguaggio | Metodo | Contenuto dell'APK |
|---|---|---|
| C / C++ | `ndk` | binario nativo compilato con l'NDK |
| Rust | `ndk` | binario `cargo build --target *-linux-android` |
| Go | `ndk` | binario `GOOS=android` (cgo + NDK) |
| Python | `runtime` | CPython 3.14 ufficiale per Android, libreria standard e il tuo codice |
| `.exe` senza sorgenti | `hybrid` | solo analisi |

Ogni APK include un **terminale Android nativo** (PTY, colori a 24 bit, fila di tasti ESC/TAB/CTRL/frecce). Viene compilato per `arm64-v8a` e `x86_64`, firmato v2/v3 e allineato a 16 KiB (requisito di Android 15+).

## Avvio rapido

```powershell
pwsh ./scripts/setup-android-sdk.ps1      # SDK, NDK ed emulatore Android
pwsh ./scripts/setup-python-android.ps1   # solo per progetti Python
cargo build --release

w2a doctor
w2a inspect C:\progetti\ciao
w2a plan    C:\progetti\ciao --yes
w2a build   C:\progetti\ciao
w2a verify  C:\progetti\ciao --expect "Ciao"
```

Report, log e screenshot restano in `.w2a/` all'interno del progetto. **I sorgenti non vengono mai modificati.**

## Per agenti IA (MCP)

`w2a-mcp` è un server MCP (JSON-RPC su stdio) con 6 strumenti: `w2a_inspect`, `w2a_get_report`, `w2a_list_targets`, `w2a_plan_conversion`, `w2a_build_apk` e `w2a_get_artifact`. La build richiede `confirm: true`. Vedi [`SKILL.md`](../../SKILL.md).

## Protezioni

- Nessuna build senza un piano **confermato**. Se i sorgenti cambiano dopo il piano, la build viene rifiutata (`PLAN_STALE`).
- I percorsi restano confinati al progetto e le scritture sono atomiche.
- Codici di errore stabili (`TOOLCHAIN_MISSING`, `OUTPUT_MISMATCH`, `TIMEOUT`…), ciascuno con un suggerimento.

## Limiti attuali

- **Python**: solo libreria standard e codice Python puro del progetto. Le dipendenze pip non sono ancora incluse (circa 32 MiB per due ABI).
- **Node**: rilevato, ma non ancora compilabile.
- **GUI Windows** (Win32, WinForms, WPF): fase 2 della roadmap.

## Licenza

**MIT** o **Apache-2.0**, a scelta. Gli APK Python ridistribuiscono CPython (licenza PSF): vedi [`THIRD_PARTY_LICENSES.md`](../../THIRD_PARTY_LICENSES.md).
