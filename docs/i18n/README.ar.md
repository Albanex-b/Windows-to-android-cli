<p align="center">
  <img src="../assets/banner.svg" alt="w2a — من Windows إلى Android" width="100%">
</p>

<p align="center">
  <a href="../../README.md">🇫🇷 Français</a> · <a href="README.en.md">🇬🇧 English</a> · <a href="README.es.md">🇪🇸 Español</a> · <a href="README.de.md">🇩🇪 Deutsch</a> · <a href="README.it.md">🇮🇹 Italiano</a> · <a href="README.pt-BR.md">🇧🇷 Português</a> · <a href="README.ru.md">🇷🇺 Русский</a> · <a href="README.zh-CN.md">🇨🇳 简体中文</a> · <a href="README.ja.md">🇯🇵 日本語</a> · <a href="README.ko.md">🇰🇷 한국어</a> · 🇸🇦 <b>العربية</b> · <a href="README.hi.md">🇮🇳 हिन्दी</a>
</p>

<h1 align="center">Windows-to-Android CLI <code>w2a</code></h1>

<div dir="rtl">

<p align="center">
  <b>حوِّل برامج سطر الأوامر في Windows إلى تطبيقات Android مستقلة وموقَّعة ومُتحقَّق منها.</b><br>
  بدون Gradle، وبدون صلاحيات root، وبدون Termux.
</p>

<p align="center">
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="الإصدار" src="https://img.shields.io/badge/version-0.2.0-3ddc84">
  <img alt="الترخيص" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-blue">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust">
  <img alt="Android" src="https://img.shields.io/badge/Android-API%2024--36-3DDC84?logo=android&logoColor=white">
  <img alt="MCP" src="https://img.shields.io/badge/MCP-6%20tools-8A2BE2">
</p>

> هذه ترجمة. النسخة المرجعية هي [ملف README بالفرنسية](../../README.md).

## لماذا

كثير من الأدوات المفيدة لا توجد إلا كبرامج سطر أوامر في Windows. يتيح `w2a` استخدامها على هاتف Android **داخل تطبيق حقيقي**، دون أن يُطلب من المستخدم تثبيت Termux أو توزيعة Linux.

**خارطة الطريق:**

1. ✅ **تطبيقات طرفية قابلة للنقل**: C وC++ وRust وGo وPython، مع عرض طرفي (ANSI وTUI وقوائم تفاعلية).
2. 🔜 **تطبيقات رسومية**: البرمجيات فقط، دون الألعاب.

## عرض توضيحي

<p align="center">
  <img src="../assets/demo-python-menu.png" alt="f-ck_data_brokers على Android" width="260">
  &nbsp;&nbsp;
  <img src="../assets/demo-python-hello.png" alt="python-hello على Android" width="260">
</p>

مشروع Python حقيقي هو [f-ck_data_brokers](https://databrokers.dev/) ([GitHub](https://github.com/gary23w/f-ck_data_brokers)) (81 ملفًا، قائمة تفاعلية)، حُوِّل إلى APK وتم التحقق منه على محاكي Android 14.

## طريقة العمل

<p align="center"><img src="../assets/pipeline.svg" alt="inspect → plan → build → verify" width="100%"></p>

| اللغة | الطريقة | محتوى ملف APK |
|---|---|---|
| C / C++ | `ndk` | ملف تنفيذي أصلي مُترجَم باستخدام NDK |
| Rust | `ndk` | ملف تنفيذي من `cargo build --target *-linux-android` |
| Go | `ndk` | ملف تنفيذي `GOOS=android` (cgo + NDK) |
| Python | `runtime` | CPython 3.14 الرسمي لـ Android، والمكتبة القياسية، وشيفرتك |
| `.exe` بدون مصادر | `hybrid` | تحليل فقط |

يتضمن كل APK **طرفية Android أصلية** (PTY، ألوان 24 بت، صف مفاتيح ESC/TAB/CTRL/الأسهم). يُبنى لمعماريتَي `arm64-v8a` و`x86_64`، ويُوقَّع بالإصدارين v2/v3، ويُحاذى على 16 KiB (متطلب Android 15+).

## البدء السريع

</div>

```powershell
pwsh ./scripts/setup-android-sdk.ps1      # Android SDK, NDK, emulator
pwsh ./scripts/setup-python-android.ps1   # Python projects only
cargo build --release

w2a doctor
w2a inspect C:\projects\hello
w2a plan    C:\projects\hello --yes
w2a build   C:\projects\hello
w2a verify  C:\projects\hello --expect "مرحبا"
```

<div dir="rtl">

تُحفظ التقارير والسجلات ولقطات الشاشة في `.w2a/` داخل المشروع. **لا تُعدَّل الشيفرة المصدرية أبدًا.**

## لوكلاء الذكاء الاصطناعي (MCP)

`w2a-mcp` خادم MCP (‏JSON-RPC عبر stdio) يوفّر 6 أدوات: `w2a_inspect` و`w2a_get_report` و`w2a_list_targets` و`w2a_plan_conversion` و`w2a_build_apk` و`w2a_get_artifact`. يتطلب البناء `confirm: true`. راجع [`SKILL.md`](../../SKILL.md).

## ضمانات الأمان

- لا بناء دون خطة **مؤكَّدة**. وإذا تغيّرت المصادر بعد الخطة يُرفض البناء (`PLAN_STALE`).
- المسارات محصورة داخل المشروع، والكتابة ذرّية.
- رموز أخطاء ثابتة (`TOOLCHAIN_MISSING` و`OUTPUT_MISMATCH` و`TIMEOUT`…) مع تلميح للإصلاح لكل منها.

## القيود الحالية

- **Python**: المكتبة القياسية وشيفرة Python الخالصة في المشروع فقط. لا تُضمَّن تبعيات pip بعد (نحو 32 MiB لمعماريتين).
- **Node**: يُكتشف لكنه غير قابل للبناء بعد.
- **واجهات Windows الرسومية** (Win32 وWinForms وWPF): المرحلة 2 من خارطة الطريق.

## الترخيص

**MIT** أو **Apache-2.0** حسب اختيارك. تعيد ملفات APK الخاصة بـ Python توزيع CPython (ترخيص PSF): راجع [`THIRD_PARTY_LICENSES.md`](../../THIRD_PARTY_LICENSES.md).

</div>
