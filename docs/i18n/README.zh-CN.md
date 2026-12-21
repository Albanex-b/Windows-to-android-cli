<p align="center">
  <img src="../assets/banner.svg" alt="w2a — 从 Windows 到 Android" width="100%">
</p>

<p align="center">
  <a href="../../README.md">🇫🇷 Français</a> · <a href="README.en.md">🇬🇧 English</a> · <a href="README.es.md">🇪🇸 Español</a> · <a href="README.de.md">🇩🇪 Deutsch</a> · <a href="README.it.md">🇮🇹 Italiano</a> · <a href="README.pt-BR.md">🇧🇷 Português</a> · <a href="README.ru.md">🇷🇺 Русский</a> · 🇨🇳 <b>简体中文</b> · <a href="README.ja.md">🇯🇵 日本語</a> · <a href="README.ko.md">🇰🇷 한국어</a> · <a href="README.ar.md">🇸🇦 العربية</a> · <a href="README.hi.md">🇮🇳 हिन्दी</a>
</p>

<h1 align="center">Windows-to-Android CLI <code>w2a</code></h1>

<p align="center">
  <b>将 Windows 命令行程序转换为独立、已签名并经过验证的 Android 应用。</b><br>
  无需 Gradle，无需 root，无需 Termux。
</p>

<p align="center">
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="版本" src="https://img.shields.io/badge/version-0.2.0-3ddc84">
  <img alt="许可证" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-blue">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust">
  <img alt="Android" src="https://img.shields.io/badge/Android-API%2024--36-3DDC84?logo=android&logoColor=white">
  <img alt="MCP" src="https://img.shields.io/badge/MCP-6%20tools-8A2BE2">
</p>

> 本文为译文，以[法语 README](../../README.md) 为准。

## 为什么

许多实用工具只有 Windows 命令行版本。`w2a` 让它们能在 Android 手机上**以真正的应用形式**运行，用户无需安装 Termux 或 Linux 发行版。

**路线图：**

1. ✅ **可移植的控制台应用**：C、C++、Rust、Go 和 Python，支持终端渲染（ANSI、TUI、交互式菜单）。
2. 🔜 **图形界面应用**：仅限软件，不含游戏。

## 演示

<p align="center">
  <img src="../assets/demo-python-menu.png" alt="Android 上的 f-ck_data_brokers" width="260">
  &nbsp;&nbsp;
  <img src="../assets/demo-python-hello.png" alt="Android 上的 python-hello" width="260">
</p>

真实的 Python 项目 [f-ck_data_brokers](https://databrokers.dev/)（[GitHub](https://github.com/gary23w/f-ck_data_brokers)）（81 个文件，交互式菜单）被转换为 APK，并在 Android 14 模拟器上通过验证。

## 工作原理

<p align="center"><img src="../assets/pipeline.svg" alt="inspect → plan → build → verify" width="100%"></p>

| 语言 | 方法 | APK 内容 |
|---|---|---|
| C / C++ | `ndk` | 使用 NDK 编译的原生二进制文件 |
| Rust | `ndk` | `cargo build --target *-linux-android` 生成的二进制文件 |
| Go | `ndk` | `GOOS=android` 二进制文件（cgo + NDK） |
| Python | `runtime` | 官方 Android 版 CPython 3.14、标准库和你的代码 |
| 无源码的 `.exe` | `hybrid` | 仅分析 |

每个 APK 都内置一个**原生 Android 终端**（PTY、24 位色彩、ESC/TAB/CTRL/方向键按键栏）。构建目标为 `arm64-v8a` 和 `x86_64`，使用 v2/v3 签名，并按 16 KiB 对齐（Android 15+ 的要求）。

## 快速开始

```powershell
pwsh ./scripts/setup-android-sdk.ps1      # Android SDK、NDK、模拟器
pwsh ./scripts/setup-python-android.ps1   # 仅 Python 项目需要
cargo build --release

w2a doctor
w2a inspect C:\projects\hello
w2a plan    C:\projects\hello --yes
w2a build   C:\projects\hello
w2a verify  C:\projects\hello --expect "你好"
```

报告、日志和截图保存在项目内的 `.w2a/` 目录中。**源代码永远不会被修改。**

## 面向 AI 智能体（MCP）

`w2a-mcp` 是一个 MCP 服务器（基于 stdio 的 JSON-RPC），提供 6 个工具：`w2a_inspect`、`w2a_get_report`、`w2a_list_targets`、`w2a_plan_conversion`、`w2a_build_apk`、`w2a_get_artifact`。构建需要 `confirm: true`。参见 [`SKILL.md`](../../SKILL.md)。

## 安全措施

- 没有**已确认**的计划就不会构建；计划之后源码若有变动，构建会被拒绝（`PLAN_STALE`）。
- 路径限制在项目内，写入是原子操作。
- 稳定的错误码（`TOOLCHAIN_MISSING`、`OUTPUT_MISMATCH`、`TIMEOUT`…），每个都附带修复提示。

## 当前限制

- **Python**：仅支持标准库和项目中的纯 Python 代码，暂不打包 pip 依赖（两个 ABI 约 32 MiB）。
- **Node**：可识别，但暂不能构建。
- **Windows 图形界面**（Win32、WinForms、WPF）：路线图第 2 步。

## 许可证

**MIT** 或 **Apache-2.0**，任选其一。Python APK 会再分发 CPython（PSF 许可证）：参见 [`THIRD_PARTY_LICENSES.md`](../../THIRD_PARTY_LICENSES.md)。
