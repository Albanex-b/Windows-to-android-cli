<p align="center">
  <img src="../assets/banner.svg" alt="w2a — Windows から Android へ" width="100%">
</p>

<p align="center">
  <a href="../../README.md">🇫🇷 Français</a> · <a href="README.en.md">🇬🇧 English</a> · <a href="README.es.md">🇪🇸 Español</a> · <a href="README.de.md">🇩🇪 Deutsch</a> · <a href="README.it.md">🇮🇹 Italiano</a> · <a href="README.pt-BR.md">🇧🇷 Português</a> · <a href="README.ru.md">🇷🇺 Русский</a> · <a href="README.zh-CN.md">🇨🇳 简体中文</a> · 🇯🇵 <b>日本語</b> · <a href="README.ko.md">🇰🇷 한국어</a> · <a href="README.ar.md">🇸🇦 العربية</a> · <a href="README.hi.md">🇮🇳 हिन्दी</a>
</p>

<h1 align="center">Windows-to-Android CLI <code>w2a</code></h1>

<p align="center">
  <b>Windows のコマンドラインプログラムを、署名・検証済みの独立した Android アプリに変換します。</b><br>
  Gradle も root も Termux も不要です。
</p>

<p align="center">
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="バージョン" src="https://img.shields.io/badge/version-0.2.0-3ddc84">
  <img alt="ライセンス" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-blue">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust">
  <img alt="Android" src="https://img.shields.io/badge/Android-API%2024--36-3DDC84?logo=android&logoColor=white">
  <img alt="MCP" src="https://img.shields.io/badge/MCP-6%20tools-8A2BE2">
</p>

> これは翻訳です。正式版は[フランス語の README](../../README.md) です。

## なぜ作ったか

便利なツールの多くは Windows のコマンドライン版しかありません。`w2a` を使えば、Termux や Linux ディストリビューションをインストールしなくても、Android スマートフォン上で**本物のアプリとして**利用できます。

**ロードマップ：**

1. ✅ **移植可能なコンソールアプリ**：C、C++、Rust、Go、Python。ターミナル描画（ANSI、TUI、対話型メニュー）に対応。
2. 🔜 **GUI アプリ**：ソフトウェアのみ。ゲームは対象外。

## デモ

<p align="center">
  <img src="../assets/demo-python-menu.png" alt="Android 上の f-ck_data_brokers" width="260">
  &nbsp;&nbsp;
  <img src="../assets/demo-python-hello.png" alt="Android 上の python-hello" width="260">
</p>

実在の Python プロジェクト [f-ck_data_brokers](https://databrokers.dev/)（[GitHub](https://github.com/gary23w/f-ck_data_brokers)）（81 ファイル、対話型メニュー）を APK に変換し、Android 14 エミュレーターで検証しました。

## 仕組み

<p align="center"><img src="../assets/pipeline.svg" alt="inspect → plan → build → verify" width="100%"></p>

| 言語 | 方式 | APK の中身 |
|---|---|---|
| C / C++ | `ndk` | NDK でビルドしたネイティブバイナリ |
| Rust | `ndk` | `cargo build --target *-linux-android` のバイナリ |
| Go | `ndk` | `GOOS=android` のバイナリ（cgo + NDK） |
| Python | `runtime` | Android 向け公式 CPython 3.14、標準ライブラリ、あなたのコード |
| ソースのない `.exe` | `hybrid` | 解析のみ |

各 APK には**ネイティブの Android ターミナル**（PTY、24 ビットカラー、ESC/TAB/CTRL/矢印キーの行）が組み込まれています。`arm64-v8a` と `x86_64` 向けにビルドされ、v2/v3 で署名し、16 KiB アラインメント（Android 15 以降の要件）を満たします。

## クイックスタート

```powershell
pwsh ./scripts/setup-android-sdk.ps1      # Android SDK、NDK、エミュレーター
pwsh ./scripts/setup-python-android.ps1   # Python プロジェクトのみ
cargo build --release

w2a doctor
w2a inspect C:\projects\hello
w2a plan    C:\projects\hello --yes
w2a build   C:\projects\hello
w2a verify  C:\projects\hello --expect "こんにちは"
```

レポート、ログ、スクリーンショットはプロジェクト内の `.w2a/` に保存されます。**ソースコードは一切変更しません。**

## AI エージェント向け（MCP）

`w2a-mcp` は MCP サーバー（stdio 上の JSON-RPC）で、6 つのツールを提供します：`w2a_inspect`、`w2a_get_report`、`w2a_list_targets`、`w2a_plan_conversion`、`w2a_build_apk`、`w2a_get_artifact`。ビルドには `confirm: true` が必要です。[`SKILL.md`](../../SKILL.md) を参照してください。

## 安全対策

- **確認済み**のプランがなければビルドしません。プラン作成後にソースが変わるとビルドを拒否します（`PLAN_STALE`）。
- パスはプロジェクト内に限定され、書き込みはアトミックです。
- 安定したエラーコード（`TOOLCHAIN_MISSING`、`OUTPUT_MISMATCH`、`TIMEOUT`…）。それぞれに対処のヒント付き。

## 現在の制限

- **Python**：標準ライブラリとプロジェクト内の純粋な Python コードのみ。pip の依存関係はまだ同梱されません（2 ABI で約 32 MiB）。
- **Node**：検出はできますが、まだビルドできません。
- **Windows GUI**（Win32、WinForms、WPF）：ロードマップのステップ 2。

## ライセンス

**MIT** または **Apache-2.0** から選択できます。Python の APK には CPython（PSF ライセンス）が含まれます：[`THIRD_PARTY_LICENSES.md`](../../THIRD_PARTY_LICENSES.md) を参照してください。
