# Windows-to-Android CLI (`w2a`)

`w2a` inspecte un programme Windows en ligne de commande, propose un plan de portage, construit une APK Android sans Gradle, puis fournit une preuve d'exécution sur émulateur ou appareil.

## État du projet

Version actuelle : **0.2.0**.

Le parcours réellement validé est :

```text
inspect → plan --yes → build → verify
```

Des preuves ont été obtenues pour des programmes C, Go et Rust/TUI sur un émulateur Android API 34 x86_64. Le build produit deux ABI par défaut (`arm64-v8a` et `x86_64`), une APK signée en debug et alignée sur 16 Kio.

## Installation depuis les sources

Pré-requis :

- Rust stable avec les cibles Android nécessaires ;
- JDK 11 ou plus récent ;
- Android SDK command-line tools ;
- Platform-Tools, Build-Tools, une plateforme Android et le NDK ;
- `adb` pour `verify` ;
- Go ou Cargo pour les projets correspondants.

Le script Windows prépare un SDK local :

```powershell
pwsh ./scripts/setup-android-sdk.ps1
$env:ANDROID_HOME = "$HOME/.w2a/android-sdk"
```

Construire les binaires :

```powershell
cargo build --workspace
```

## Utilisation

```powershell
w2a inspect C:\projets\hello --format markdown
w2a plan C:\projets\hello --yes
w2a build C:\projets\hello
w2a verify C:\projets\hello --expect "Hello, Android!"
w2a builds C:\projets\hello
w2a doctor
```

Pour un programme interactif, utilisez la liste blanche d'actions :

```powershell
w2a verify C:\projets\tui --keys "UP,UP,SHOT,DOWN,SHOT,q" --timeout 40
```

Les sorties, rapports, journaux et captures sont conservés sous `.w2a/` dans le projet. Les sources ne sont jamais modifiées par `inspect`, `plan` ou `build`.

## MCP et interface web

Le serveur MCP stdio se lance avec :

```powershell
cargo run -p w2a-mcp
```

Il expose six outils : inspection, rapport, cibles, plan, build et récupération d'artefact. La confirmation explicite est obligatoire avant le build.

L'interface web locale se lance avec :

```powershell
cargo run -p w2a-cli -- ui --port 7878
```

Elle est limitée à la boucle locale, vérifie `Host` et `Origin`, et ne remplace pas l'authentification d'un service distant.

## Limites connues

- Les projets Python et Node sont détectés et analysés, mais leur méthode runtime complète n'est pas encore fournie par le builder Android.
- `verify` est non interactif par défaut ; les programmes qui attendent une entrée doivent utiliser `--keys`.
- La transcription est récupérée depuis le runtime debug et ne constitue pas un système de logs de production.
- La signature debug est destinée aux tests. Pour distribuer une APK, fournir les variables de keystore documentées dans `docs/user-guide.md`.
- Aucun fichier n'est publié si l'empreinte des sources change ou si une invariant de sécurité échoue.

## Documentation

- [`docs/user-guide.md`](docs/user-guide.md) — parcours utilisateur et dépannage ;
- [`docs/architecture.md`](docs/architecture.md) — Clean Architecture et ports/adaptateurs ;
- [`docs/mcp-web.md`](docs/mcp-web.md) — MCP stdio et console web ;
- [`docs/migration-exe.md`](docs/migration-exe.md) — limites spécifiques aux exécutables PE ;
- [`SKILL.md`](SKILL.md) — guide court pour l'intégration dans un agent.

## Qualité

Les contrôles de livraison incluent `cargo fmt`, Clippy avec `-D warnings`, les tests workspace, des builds APK C/Go/Rust, des vérifications `adb`, et une matrice responsive de l'interface web. Voir `docs/development.md` pour les commandes.

Licence double MIT ou Apache-2.0. Voir `LICENSE-MIT` et `LICENSE-APACHE`.
