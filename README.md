<p align="center">
  <img src="docs/assets/banner.svg" alt="w2a — Windows vers Android" width="100%">
</p>

<p align="center">
  🇫🇷 <b>Français</b> · <a href="docs/i18n/README.en.md">🇬🇧 English</a> · <a href="docs/i18n/README.es.md">🇪🇸 Español</a> · <a href="docs/i18n/README.de.md">🇩🇪 Deutsch</a> · <a href="docs/i18n/README.it.md">🇮🇹 Italiano</a> · <a href="docs/i18n/README.pt-BR.md">🇧🇷 Português</a> · <a href="docs/i18n/README.ru.md">🇷🇺 Русский</a> · <a href="docs/i18n/README.zh-CN.md">🇨🇳 简体中文</a> · <a href="docs/i18n/README.ja.md">🇯🇵 日本語</a> · <a href="docs/i18n/README.ko.md">🇰🇷 한국어</a> · <a href="docs/i18n/README.ar.md">🇸🇦 العربية</a> · <a href="docs/i18n/README.hi.md">🇮🇳 हिन्दी</a>
</p>

<h1 align="center">Windows-to-Android CLI <code>w2a</code></h1>

<p align="center">
  <b>Transformez vos programmes Windows en ligne de commande en applications Android autonomes, signées et vérifiées.</b><br>
  Sans Gradle, sans root, sans Termux.
</p>

<p align="center">
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Albanex-b/Windows-to-android-cli/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Version" src="https://img.shields.io/badge/version-0.2.0-3ddc84">
  <a href="LICENSE-MIT"><img alt="Licence MIT ou Apache-2.0" src="https://img.shields.io/badge/licence-MIT%20%7C%20Apache--2.0-blue"></a>
  <img alt="Rust 1.85+" src="https://img.shields.io/badge/rust-1.85%2B-orange?logo=rust">
  <img alt="Android API 24-36" src="https://img.shields.io/badge/Android-API%2024--36-3DDC84?logo=android&logoColor=white">
  <img alt="Sans Gradle" src="https://img.shields.io/badge/build-sans%20Gradle-success">
  <img alt="MCP" src="https://img.shields.io/badge/MCP-6%20outils-8A2BE2">
  <br>
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/stargazers"><img alt="Étoiles" src="https://img.shields.io/github/stars/Albanex-b/Windows-to-android-cli?style=social"></a>
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/commits/main"><img alt="Dernier commit" src="https://img.shields.io/github/last-commit/Albanex-b/Windows-to-android-cli"></a>
  <a href="https://github.com/Albanex-b/Windows-to-android-cli/issues"><img alt="Issues" src="https://img.shields.io/github/issues/Albanex-b/Windows-to-android-cli"></a>
  <img alt="Plateforme hôte Windows" src="https://img.shields.io/badge/hôte-Windows%2010%2F11-0078D6?logo=windows&logoColor=white">
  <img alt="README en 12 langues" src="https://img.shields.io/badge/README-12%20langues-ff69b4">
  <img alt="PRs bienvenues" src="https://img.shields.io/badge/PRs-bienvenues-brightgreen">
</p>

<p align="center">
  <img alt="C" src="https://img.shields.io/badge/C%2FC%2B%2B-vérifié-00599C?logo=c&logoColor=white">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-vérifié-000000?logo=rust">
  <img alt="Go" src="https://img.shields.io/badge/Go-vérifié-00ADD8?logo=go&logoColor=white">
  <img alt="Python" src="https://img.shields.io/badge/Python%203.14-vérifié-3776AB?logo=python&logoColor=white">
  <img alt="Node" src="https://img.shields.io/badge/Node-prévu-lightgrey?logo=nodedotjs">
</p>

---

## Pourquoi

Beaucoup d'outils utiles n'existent qu'en ligne de commande Windows. `w2a` veut les rendre utilisables sur un téléphone Android, **dans une vraie application**, sans demander à l'utilisateur d'installer Termux ou une distribution Linux.

**Feuille de route :**

1. ✅ **Applications console portables** : C, C++, Rust, Go et Python, avec rendu terminal (ANSI, TUI, menus interactifs).
2. 🔜 **Applications graphiques** : logiciels uniquement, pas de jeux.

## Démo

Le projet Python réel [f-ck_data_brokers](https://databrokers.dev/) ([GitHub](https://github.com/gary23w/f-ck_data_brokers)) (81 fichiers, menu interactif) converti en APK et vérifié sur émulateur Android 14 :

<p align="center">
  <img src="docs/assets/demo-python-menu.png" alt="f-ck_data_brokers sur Android" width="260">
  &nbsp;&nbsp;
  <img src="docs/assets/demo-python-hello.png" alt="python-hello sur Android : json, hashlib, sqlite3, ssl" width="260">
</p>

```text
$ w2a verify ../f-ck_data_brokers --keys "WAIT:6000,SHOT,0,ENTER,WAIT:800,y,ENTER" --expect "Get started"
- Appareil : emulator-5554 (x86_64, API 34)
- Code de sortie : 0
- Texte attendu « Get started » : trouvé
```

## Comment ça marche

<p align="center">
  <img src="docs/assets/pipeline.svg" alt="inspect → plan → build → verify" width="100%">
</p>

| Langage | Méthode | Ce que contient l'APK |
|---|---|---|
| C / C++ | `ndk` | binaire natif compilé avec le NDK |
| Rust | `ndk` | binaire `cargo build --target *-linux-android` |
| Go | `ndk` | binaire `GOOS=android` (cgo + NDK) |
| Python | `runtime` | CPython 3.14 officiel pour Android, bibliothèque standard et votre code |
| `.exe` console sans sources | `w2a reconstruct` → `ndk` | reconstruction assistée par REA + tests différentiels (voir [docs/migration-exe.md](docs/migration-exe.md)) |

Chaque APK embarque un **terminal Android natif** (PTY, couleurs 24 bits, rangée de touches ESC/TAB/CTRL/flèches). Elle est construite pour `arm64-v8a` (téléphones) et `x86_64` (émulateur), signée en v2/v3 et alignée sur 16 Kio (exigence d'Android 15+).

## Démarrage rapide

```powershell
# 1. Outils Android (SDK, NDK, émulateur) dans ~/.w2a/android-sdk
pwsh ./scripts/setup-android-sdk.ps1
# 2. Pour les projets Python : CPython officiel pour Android (SHA-256 vérifiés)
pwsh ./scripts/setup-python-android.ps1
# 3. Compiler w2a
cargo build --release
```

```powershell
w2a doctor       # vérifie la chaîne d'outils
w2a inspect C:\projets\hello   # rapport de compatibilité (lecture seule)
w2a plan    C:\projets\hello --yes    # plan confirmé, lié au hash des sources
w2a build   C:\projets\hello          # → .w2a/out/hello.apk
w2a verify  C:\projets\hello --expect "Bonjour"   # preuve sur émulateur
```

Programme interactif : `w2a verify <projet> --keys "UP,DOWN,SHOT,ENTER,q"`.

Les rapports, journaux et captures sont conservés sous `.w2a/` dans le projet. **Les sources ne sont jamais modifiées.**

## Pour les agents IA (MCP)

`w2a-mcp` est un serveur MCP (JSON-RPC sur stdio) qui expose 6 outils : `w2a_inspect`, `w2a_get_report`, `w2a_list_targets`, `w2a_plan_conversion`, `w2a_build_apk` et `w2a_get_artifact`.

```json
{ "mcpServers": { "w2a": { "command": "C:\\chemin\\vers\\target\\release\\w2a-mcp.exe" } } }
```

Le build exige `confirm: true`, et les sorties restent dans le dossier du projet. [`SKILL.md`](SKILL.md) donne à un agent la marche à suivre complète.

Il existe aussi une console web locale : `w2a ui --port 7878`. Elle écoute en local uniquement, vérifie `Host` et `Origin`, applique une CSP stricte et protège contre le CSRF.

## Garde-fous

- Aucun build sans plan **confirmé**.
- Si les sources changent après le plan, le build est refusé (`PLAN_STALE`).
- Si les sources changent pendant le build, l'APK n'est pas publiée.
- Les chemins sont confinés au projet (MCP et web), et les écritures sont atomiques.
- Les erreurs ont des codes stables (`TOOLCHAIN_MISSING`, `OUTPUT_MISMATCH`, `TIMEOUT`…), chacun avec une piste de correction.

## Limites actuelles

- **Python** : bibliothèque standard et code pur Python du projet uniquement. Les dépendances pip ne sont pas encore installées dans l'APK. Une APK Python pèse environ 32 Mio pour deux ABI.
- **Node** : détecté et analysé, pas encore construisible.
- **GUI Windows** (Win32, WinForms, WPF) : pas encore pris en charge, c'est l'étape 2 de la feuille de route.
- Un programme interactif doit être piloté par `--keys` pour que `verify` se termine.
- La signature debug sert aux tests. Pour une release, utilisez une keystore externe (`W2A_KEYSTORE`…).

## Documentation

| | |
|---|---|
| [Guide utilisateur](docs/user-guide.md) | parcours complet, méthode runtime Python, dépannage |
| [Architecture](docs/architecture.md) | Clean Architecture, ports et adaptateurs, 8 crates |
| [MCP et web](docs/mcp-web.md) | serveur MCP stdio, console web, sécurité |
| [Exécutables PE](docs/migration-exe.md) | porter un `.exe` sans sources : REA, cas de référence, comparaison |
| [Développement](docs/development.md) | commandes, contrôles, contribution |

## Licence

Double licence **MIT** ou **Apache-2.0**, au choix : voir [`LICENSE-MIT`](LICENSE-MIT) et [`LICENSE-APACHE`](LICENSE-APACHE). Les APK Python redistribuent CPython, sous licence PSF : voir [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md).
