<p align="center">
  <img src="../assets/banner.svg" alt="w2a — Windows से Android" width="100%">
</p>

<p align="center">
  <a href="../../README.md">🇫🇷 Français</a> · <a href="README.en.md">🇬🇧 English</a> · <a href="README.es.md">🇪🇸 Español</a> · <a href="README.de.md">🇩🇪 Deutsch</a> · <a href="README.it.md">🇮🇹 Italiano</a> · <a href="README.pt-BR.md">🇧🇷 Português</a> · <a href="README.ru.md">🇷🇺 Русский</a> · <a href="README.zh-CN.md">🇨🇳 简体中文</a> · <a href="README.ja.md">🇯🇵 日本語</a> · <a href="README.ko.md">🇰🇷 한국어</a> · <a href="README.ar.md">🇸🇦 العربية</a> · 🇮🇳 <b>हिन्दी</b>
</p>

<h1 align="center">Windows-to-Android CLI <code>w2a</code></h1>

<p align="center">
  <b>अपने Windows कमांड-लाइन प्रोग्राम को स्वतंत्र, साइन किए हुए और सत्यापित Android ऐप में बदलें।</b><br>
  न Gradle, न root, न Termux।
</p>

<p align="center">
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="संस्करण" src="https://img.shields.io/badge/version-0.2.0-3ddc84">
  <img alt="लाइसेंस" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-blue">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust">
  <img alt="Android" src="https://img.shields.io/badge/Android-API%2024--36-3DDC84?logo=android&logoColor=white">
  <img alt="MCP" src="https://img.shields.io/badge/MCP-6%20tools-8A2BE2">
</p>

> यह एक अनुवाद है। संदर्भ संस्करण [फ़्रेंच README](../../README.md) है।

## क्यों

कई उपयोगी टूल केवल Windows कमांड-लाइन प्रोग्राम के रूप में मौजूद हैं। `w2a` उन्हें Android फ़ोन पर **एक असली ऐप के भीतर** इस्तेमाल करने योग्य बनाता है, बिना Termux या कोई Linux डिस्ट्रीब्यूशन इंस्टॉल कराए।

**रोडमैप:**

1. ✅ **पोर्टेबल कंसोल ऐप**: C, C++, Rust, Go और Python, टर्मिनल रेंडरिंग (ANSI, TUI, इंटरैक्टिव मेनू) के साथ।
2. 🔜 **ग्राफ़िकल ऐप**: केवल सॉफ़्टवेयर, गेम नहीं।

## डेमो

<p align="center">
  <img src="../assets/demo-python-menu.png" alt="Android पर f-ck_data_brokers" width="260">
  &nbsp;&nbsp;
  <img src="../assets/demo-python-hello.png" alt="Android पर python-hello" width="260">
</p>

असली Python प्रोजेक्ट [f-ck_data_brokers](https://databrokers.dev/) ([GitHub](https://github.com/gary23w/f-ck_data_brokers)) (81 फ़ाइलें, इंटरैक्टिव मेनू) को APK में बदला गया और Android 14 एमुलेटर पर सत्यापित किया गया।

## यह कैसे काम करता है

<p align="center"><img src="../assets/pipeline.svg" alt="inspect → plan → build → verify" width="100%"></p>

| भाषा | तरीका | APK में क्या है |
|---|---|---|
| C / C++ | `ndk` | NDK से कंपाइल की गई नेटिव बाइनरी |
| Rust | `ndk` | `cargo build --target *-linux-android` बाइनरी |
| Go | `ndk` | `GOOS=android` बाइनरी (cgo + NDK) |
| Python | `runtime` | Android के लिए आधिकारिक CPython 3.14, स्टैंडर्ड लाइब्रेरी और आपका कोड |
| बिना सोर्स वाली `.exe` | `hybrid` | केवल विश्लेषण |

हर APK में एक **नेटिव Android टर्मिनल** (PTY, 24-बिट रंग, ESC/TAB/CTRL/तीर कुंजियों की पंक्ति) शामिल है। यह `arm64-v8a` और `x86_64` के लिए बनाया जाता है, v2/v3 से साइन होता है और 16 KiB पर अलाइन होता है (Android 15+ की आवश्यकता)।

## जल्दी शुरू करें

```powershell
pwsh ./scripts/setup-android-sdk.ps1      # Android SDK, NDK, एमुलेटर
pwsh ./scripts/setup-python-android.ps1   # केवल Python प्रोजेक्ट के लिए
cargo build --release

w2a doctor
w2a inspect C:\projects\hello
w2a plan    C:\projects\hello --yes
w2a build   C:\projects\hello
w2a verify  C:\projects\hello --expect "नमस्ते"
```

रिपोर्ट, लॉग और स्क्रीनशॉट प्रोजेक्ट के भीतर `.w2a/` में रहते हैं। **सोर्स कोड कभी नहीं बदला जाता।**

## AI एजेंट के लिए (MCP)

`w2a-mcp` एक MCP सर्वर (stdio पर JSON-RPC) है, जिसमें 6 टूल हैं: `w2a_inspect`, `w2a_get_report`, `w2a_list_targets`, `w2a_plan_conversion`, `w2a_build_apk`, `w2a_get_artifact`। बिल्ड के लिए `confirm: true` ज़रूरी है। देखें [`SKILL.md`](../../SKILL.md)।

## सुरक्षा उपाय

- **पुष्टि की गई** योजना के बिना कोई बिल्ड नहीं। योजना के बाद सोर्स बदलने पर बिल्ड अस्वीकार हो जाता है (`PLAN_STALE`)।
- पाथ प्रोजेक्ट तक सीमित रहते हैं और लेखन एटॉमिक होता है।
- स्थिर एरर कोड (`TOOLCHAIN_MISSING`, `OUTPUT_MISMATCH`, `TIMEOUT`…), हर एक के साथ सुधार का संकेत।

## मौजूदा सीमाएँ

- **Python**: केवल स्टैंडर्ड लाइब्रेरी और प्रोजेक्ट का शुद्ध Python कोड। pip डिपेंडेंसी अभी शामिल नहीं होतीं (दो ABI के लिए लगभग 32 MiB)।
- **Node**: पहचाना जाता है, पर अभी बिल्ड नहीं होता।
- **Windows GUI** (Win32, WinForms, WPF): रोडमैप का चरण 2।

## लाइसेंस

**MIT** या **Apache-2.0**, आपकी पसंद से। Python APK में CPython (PSF लाइसेंस) शामिल होता है: देखें [`THIRD_PARTY_LICENSES.md`](../../THIRD_PARTY_LICENSES.md)।
