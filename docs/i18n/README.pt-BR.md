<p align="center">
  <img src="../assets/banner.svg" alt="w2a — do Windows para o Android" width="100%">
</p>

<p align="center">
  <a href="../../README.md">🇫🇷 Français</a> · <a href="README.en.md">🇬🇧 English</a> · <a href="README.es.md">🇪🇸 Español</a> · <a href="README.de.md">🇩🇪 Deutsch</a> · <a href="README.it.md">🇮🇹 Italiano</a> · 🇧🇷 <b>Português</b> · <a href="README.ru.md">🇷🇺 Русский</a> · <a href="README.zh-CN.md">🇨🇳 简体中文</a> · <a href="README.ja.md">🇯🇵 日本語</a> · <a href="README.ko.md">🇰🇷 한국어</a> · <a href="README.ar.md">🇸🇦 العربية</a> · <a href="README.hi.md">🇮🇳 हिन्दी</a>
</p>

<h1 align="center">Windows-to-Android CLI <code>w2a</code></h1>

<p align="center">
  <b>Transforme seus programas de linha de comando do Windows em apps Android autônomos, assinados e verificados.</b><br>
  Sem Gradle, sem root, sem Termux.
</p>

<p align="center">
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Versão" src="https://img.shields.io/badge/versão-0.2.0-3ddc84">
  <img alt="Licença" src="https://img.shields.io/badge/licença-MIT%20%7C%20Apache--2.0-blue">
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust">
  <img alt="Android" src="https://img.shields.io/badge/Android-API%2024--36-3DDC84?logo=android&logoColor=white">
  <img alt="MCP" src="https://img.shields.io/badge/MCP-6%20ferramentas-8A2BE2">
</p>

> Esta é uma tradução. A versão de referência é o [README em francês](../../README.md).

## Por quê

Muitas ferramentas úteis só existem como programas de console do Windows. O `w2a` as torna utilizáveis em um celular Android, **dentro de um app de verdade**, sem pedir ao usuário que instale o Termux ou uma distribuição Linux.

**Roteiro:**

1. ✅ **Apps de console portáteis**: C, C++, Rust, Go e Python, com renderização de terminal (ANSI, TUI, menus interativos).
2. 🔜 **Apps gráficos**: apenas software, sem jogos.

## Demonstração

<p align="center">
  <img src="../assets/demo-python-menu.png" alt="f-ck_data_brokers no Android" width="260">
  &nbsp;&nbsp;
  <img src="../assets/demo-python-hello.png" alt="python-hello no Android" width="260">
</p>

O projeto Python real [f-ck_data_brokers](https://databrokers.dev/) ([GitHub](https://github.com/gary23w/f-ck_data_brokers)) (81 arquivos, menu interativo), convertido em APK e verificado em um emulador Android 14.

## Como funciona

<p align="center"><img src="../assets/pipeline.svg" alt="inspect → plan → build → verify" width="100%"></p>

| Linguagem | Método | Conteúdo do APK |
|---|---|---|
| C / C++ | `ndk` | binário nativo compilado com o NDK |
| Rust | `ndk` | binário `cargo build --target *-linux-android` |
| Go | `ndk` | binário `GOOS=android` (cgo + NDK) |
| Python | `runtime` | CPython 3.14 oficial para Android, biblioteca padrão e seu código |
| `.exe` sem código-fonte | `hybrid` | apenas análise |

Cada APK inclui um **terminal Android nativo** (PTY, cores de 24 bits, fileira de teclas ESC/TAB/CTRL/setas). É compilado para `arm64-v8a` e `x86_64`, assinado com v2/v3 e alinhado a 16 KiB (exigência do Android 15+).

## Início rápido

```powershell
pwsh ./scripts/setup-android-sdk.ps1      # SDK, NDK e emulador Android
pwsh ./scripts/setup-python-android.ps1   # apenas para projetos Python
cargo build --release

w2a doctor
w2a inspect C:\projetos\ola
w2a plan    C:\projetos\ola --yes
w2a build   C:\projetos\ola
w2a verify  C:\projetos\ola --expect "Olá"
```

Relatórios, logs e capturas de tela ficam em `.w2a/` dentro do projeto. **O código-fonte nunca é modificado.**

## Para agentes de IA (MCP)

`w2a-mcp` é um servidor MCP (JSON-RPC via stdio) com 6 ferramentas: `w2a_inspect`, `w2a_get_report`, `w2a_list_targets`, `w2a_plan_conversion`, `w2a_build_apk` e `w2a_get_artifact`. O build exige `confirm: true`. Veja [`SKILL.md`](../../SKILL.md).

## Proteções

- Nenhum build sem um plano **confirmado**. Se o código-fonte mudar depois do plano, o build é recusado (`PLAN_STALE`).
- Os caminhos ficam restritos ao projeto e as gravações são atômicas.
- Códigos de erro estáveis (`TOOLCHAIN_MISSING`, `OUTPUT_MISMATCH`, `TIMEOUT`…), cada um com uma dica de correção.

## Limitações atuais

- **Python**: apenas biblioteca padrão e código Python puro do projeto. Dependências do pip ainda não são incluídas (cerca de 32 MiB para duas ABIs).
- **Node**: detectado, mas ainda não compilável.
- **GUI do Windows** (Win32, WinForms, WPF): etapa 2 do roteiro.

## Licença

**MIT** ou **Apache-2.0**, à sua escolha. Os APKs Python redistribuem o CPython (licença PSF): veja [`THIRD_PARTY_LICENSES.md`](../../THIRD_PARTY_LICENSES.md).
