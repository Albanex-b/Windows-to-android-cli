<p align="center">
  <img src="../assets/banner.svg" alt="w2a — Windows에서 Android로" width="100%">
</p>

<p align="center">
  <a href="../../README.md">🇫🇷 Français</a> · <a href="README.en.md">🇬🇧 English</a> · <a href="README.es.md">🇪🇸 Español</a> · <a href="README.de.md">🇩🇪 Deutsch</a> · <a href="README.it.md">🇮🇹 Italiano</a> · <a href="README.pt-BR.md">🇧🇷 Português</a> · <a href="README.ru.md">🇷🇺 Русский</a> · <a href="README.zh-CN.md">🇨🇳 简体中文</a> · <a href="README.ja.md">🇯🇵 日本語</a> · 🇰🇷 <b>한국어</b> · <a href="README.ar.md">🇸🇦 العربية</a> · <a href="README.hi.md">🇮🇳 हिन्दी</a>
</p>

<h1 align="center">Windows-to-Android CLI <code>w2a</code></h1>

<p align="center">
  <b>Windows 명령줄 프로그램을 서명되고 검증된 독립 실행형 Android 앱으로 변환합니다.</b><br>
  Gradle도, 루팅도, Termux도 필요 없습니다.
</p>

<p align="center">
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="버전" src="https://img.shields.io/badge/version-0.2.0-3ddc84">
  <img alt="라이선스" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-blue">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust">
  <img alt="Android" src="https://img.shields.io/badge/Android-API%2024--36-3DDC84?logo=android&logoColor=white">
  <img alt="MCP" src="https://img.shields.io/badge/MCP-6%20tools-8A2BE2">
</p>

> 이 문서는 번역본입니다. 기준 문서는 [프랑스어 README](../../README.md)입니다.

## 왜 만들었나

유용한 도구 중 상당수는 Windows 명령줄 프로그램으로만 존재합니다. `w2a`를 사용하면 Termux나 Linux 배포판을 설치하지 않고도 Android 휴대폰에서 **진짜 앱으로** 사용할 수 있습니다.

**로드맵:**

1. ✅ **이식 가능한 콘솔 앱**: C, C++, Rust, Go, Python. 터미널 렌더링(ANSI, TUI, 대화형 메뉴) 지원.
2. 🔜 **그래픽 앱**: 소프트웨어만 해당하며 게임은 제외.

## 데모

<p align="center">
  <img src="../assets/demo-python-menu.png" alt="Android에서 실행한 f-ck_data_brokers" width="260">
  &nbsp;&nbsp;
  <img src="../assets/demo-python-hello.png" alt="Android에서 실행한 python-hello" width="260">
</p>

실제 Python 프로젝트 [f-ck_data_brokers](https://databrokers.dev/)([GitHub](https://github.com/gary23w/f-ck_data_brokers))(파일 81개, 대화형 메뉴)를 APK로 변환하고 Android 14 에뮬레이터에서 검증했습니다.

## 작동 방식

<p align="center"><img src="../assets/pipeline.svg" alt="inspect → plan → build → verify" width="100%"></p>

| 언어 | 방식 | APK 내용 |
|---|---|---|
| C / C++ | `ndk` | NDK로 컴파일한 네이티브 바이너리 |
| Rust | `ndk` | `cargo build --target *-linux-android` 바이너리 |
| Go | `ndk` | `GOOS=android` 바이너리(cgo + NDK) |
| Python | `runtime` | Android용 공식 CPython 3.14, 표준 라이브러리, 사용자 코드 |
| 소스 없는 `.exe` | `hybrid` | 분석만 가능 |

모든 APK에는 **네이티브 Android 터미널**(PTY, 24비트 색상, ESC/TAB/CTRL/화살표 키 줄)이 포함됩니다. `arm64-v8a`와 `x86_64`용으로 빌드되며, v2/v3로 서명되고 16 KiB로 정렬됩니다(Android 15 이상 요구 사항).

## 빠른 시작

```powershell
pwsh ./scripts/setup-android-sdk.ps1      # Android SDK, NDK, 에뮬레이터
pwsh ./scripts/setup-python-android.ps1   # Python 프로젝트에만 필요
cargo build --release

w2a doctor
w2a inspect C:\projects\hello
w2a plan    C:\projects\hello --yes
w2a build   C:\projects\hello
w2a verify  C:\projects\hello --expect "안녕하세요"
```

보고서, 로그, 스크린샷은 프로젝트 안의 `.w2a/`에 저장됩니다. **소스 코드는 절대 수정되지 않습니다.**

## AI 에이전트용(MCP)

`w2a-mcp`는 MCP 서버(stdio 기반 JSON-RPC)이며 6개의 도구를 제공합니다: `w2a_inspect`, `w2a_get_report`, `w2a_list_targets`, `w2a_plan_conversion`, `w2a_build_apk`, `w2a_get_artifact`. 빌드에는 `confirm: true`가 필요합니다. [`SKILL.md`](../../SKILL.md)를 참고하세요.

## 안전장치

- **확인된** 계획 없이는 빌드하지 않습니다. 계획 이후 소스가 바뀌면 빌드를 거부합니다(`PLAN_STALE`).
- 경로는 프로젝트 내부로 제한되며 쓰기는 원자적으로 이루어집니다.
- 안정적인 오류 코드(`TOOLCHAIN_MISSING`, `OUTPUT_MISMATCH`, `TIMEOUT`…)와 각각의 해결 힌트를 제공합니다.

## 현재 제한 사항

- **Python**: 표준 라이브러리와 프로젝트의 순수 Python 코드만 지원합니다. pip 의존성은 아직 포함되지 않습니다(ABI 2개 기준 약 32 MiB).
- **Node**: 감지는 되지만 아직 빌드할 수 없습니다.
- **Windows GUI**(Win32, WinForms, WPF): 로드맵 2단계.

## 라이선스

**MIT** 또는 **Apache-2.0** 중 선택할 수 있습니다. Python APK에는 CPython(PSF 라이선스)이 포함됩니다: [`THIRD_PARTY_LICENSES.md`](../../THIRD_PARTY_LICENSES.md)를 참고하세요.
