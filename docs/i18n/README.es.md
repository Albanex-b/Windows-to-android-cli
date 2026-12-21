<p align="center">
  <img src="../assets/banner.svg" alt="w2a — Windows a Android" width="100%">
</p>

<p align="center">
  <a href="../../README.md">🇫🇷 Français</a> · <a href="README.en.md">🇬🇧 English</a> · 🇪🇸 <b>Español</b> · <a href="README.de.md">🇩🇪 Deutsch</a> · <a href="README.it.md">🇮🇹 Italiano</a> · <a href="README.pt-BR.md">🇧🇷 Português</a> · <a href="README.ru.md">🇷🇺 Русский</a> · <a href="README.zh-CN.md">🇨🇳 简体中文</a> · <a href="README.ja.md">🇯🇵 日本語</a> · <a href="README.ko.md">🇰🇷 한국어</a> · <a href="README.ar.md">🇸🇦 العربية</a> · <a href="README.hi.md">🇮🇳 हिन्दी</a>
</p>

<h1 align="center">Windows-to-Android CLI <code>w2a</code></h1>

<p align="center">
  <b>Convierte tus programas de línea de comandos de Windows en aplicaciones Android autónomas, firmadas y verificadas.</b><br>
  Sin Gradle, sin root, sin Termux.
</p>

<p align="center">
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Versión" src="https://img.shields.io/badge/versión-0.2.0-3ddc84">
  <img alt="Licencia" src="https://img.shields.io/badge/licencia-MIT%20%7C%20Apache--2.0-blue">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust">
  <img alt="Android" src="https://img.shields.io/badge/Android-API%2024--36-3DDC84?logo=android&logoColor=white">
  <img alt="MCP" src="https://img.shields.io/badge/MCP-6%20herramientas-8A2BE2">
</p>

> Esto es una traducción. La versión de referencia es el [README en francés](../../README.md).

## Por qué

Muchas herramientas útiles solo existen como programas de consola de Windows. `w2a` las hace utilizables en un teléfono Android, **dentro de una aplicación real**, sin pedir al usuario que instale Termux ni una distribución Linux.

**Hoja de ruta:**

1. ✅ **Aplicaciones de consola portables**: C, C++, Rust, Go y Python, con renderizado de terminal (ANSI, TUI, menús interactivos).
2. 🔜 **Aplicaciones gráficas**: solo software, sin juegos.

## Demostración

<p align="center">
  <img src="../assets/demo-python-menu.png" alt="f-ck_data_brokers en Android" width="260">
  &nbsp;&nbsp;
  <img src="../assets/demo-python-hello.png" alt="python-hello en Android" width="260">
</p>

El proyecto Python real [f-ck_data_brokers](https://databrokers.dev/) ([GitHub](https://github.com/gary23w/f-ck_data_brokers)) (81 archivos, menú interactivo), convertido en APK y verificado en un emulador Android 14.

## Cómo funciona

<p align="center"><img src="../assets/pipeline.svg" alt="inspect → plan → build → verify" width="100%"></p>

| Lenguaje | Método | Contenido del APK |
|---|---|---|
| C / C++ | `ndk` | binario nativo compilado con el NDK |
| Rust | `ndk` | binario `cargo build --target *-linux-android` |
| Go | `ndk` | binario `GOOS=android` (cgo + NDK) |
| Python | `runtime` | CPython 3.14 oficial para Android, biblioteca estándar y tu código |
| `.exe` sin fuentes | `hybrid` | solo análisis |

Cada APK incluye una **terminal Android nativa** (PTY, color de 24 bits, fila de teclas ESC/TAB/CTRL/flechas). Se compila para `arm64-v8a` y `x86_64`, firmada con v2/v3 y alineada a 16 KiB (requisito de Android 15+).

## Inicio rápido

```powershell
pwsh ./scripts/setup-android-sdk.ps1      # SDK, NDK y emulador de Android
pwsh ./scripts/setup-python-android.ps1   # solo para proyectos Python
cargo build --release

w2a doctor
w2a inspect C:\proyectos\hola
w2a plan    C:\proyectos\hola --yes
w2a build   C:\proyectos\hola
w2a verify  C:\proyectos\hola --expect "Hola"
```

Los informes, registros y capturas se guardan en `.w2a/` dentro del proyecto. **Las fuentes nunca se modifican.**

## Para agentes de IA (MCP)

`w2a-mcp` es un servidor MCP (JSON-RPC sobre stdio) con 6 herramientas: `w2a_inspect`, `w2a_get_report`, `w2a_list_targets`, `w2a_plan_conversion`, `w2a_build_apk` y `w2a_get_artifact`. La compilación exige `confirm: true`. Consulta [`SKILL.md`](../../SKILL.md).

## Salvaguardas

- Ninguna compilación sin un plan **confirmado**. Si las fuentes cambian después del plan, se rechaza (`PLAN_STALE`).
- Las rutas quedan confinadas al proyecto y las escrituras son atómicas.
- Códigos de error estables (`TOOLCHAIN_MISSING`, `OUTPUT_MISMATCH`, `TIMEOUT`…), cada uno con una pista de solución.

## Límites actuales

- **Python**: solo la biblioteca estándar y el código Python puro del proyecto. Las dependencias de pip aún no se incluyen (unos 32 MiB para dos ABI).
- **Node**: se detecta, pero aún no se puede compilar.
- **GUI de Windows** (Win32, WinForms, WPF): etapa 2 de la hoja de ruta.

## Licencia

**MIT** o **Apache-2.0**, a tu elección. Los APK de Python redistribuyen CPython (licencia PSF): consulta [`THIRD_PARTY_LICENSES.md`](../../THIRD_PARTY_LICENSES.md).
