# Guide utilisateur

## 1. Préparer l'environnement

Sous Windows, lancez :

```powershell
pwsh ./scripts/setup-android-sdk.ps1
$env:ANDROID_HOME = "$HOME/.w2a/android-sdk"
cargo run -p w2a-cli -- doctor
```

`doctor` doit trouver le SDK, les Build-Tools, une plateforme Android, le NDK et, pour `verify`, un appareil `adb` en état `device`.

## 2. Inspecter

```powershell
w2a inspect C:\projets\mon-programme
```

Cette phase est en lecture seule. Le rapport indique le type détecté, les cibles, les dépendances, les appels Windows, les preuves source et la recommandation de méthode.

Formats disponibles : `--format markdown` et `--format json`. `--type c|cpp|rust|go|python|node|pe` permet de forcer le type lorsque les marqueurs sont ambigus.

## 3. Créer un plan

```powershell
w2a plan C:\projets\mon-programme --yes
```

Le plan est enregistré dans `.w2a/plan.json`. Sans `--yes`, le plan reste non confirmé et le build est refusé. Les options de méthode, rendu, ABI, permissions, identifiant d'application et arguments sont sérialisées dans le plan.

Les méthodes natives disponibles sont `ndk` pour C/C++/Rust/Go, `runtime` pour Python/Node et `hybrid` pour une adaptation assistée. En pratique, le builder 0.2.0 prend en charge les builds natifs C/C++/Rust/Go ; Python et Node restent inspectables mais non construisibles par l'adaptateur actuel.

## 4. Construire

```powershell
w2a build C:\projets\mon-programme
```

Le build crée un dossier horodaté sous `.w2a/builds/`, un rapport JSON, les journaux des étapes et une APK sous `.w2a/out/`. Par défaut :

- ABI : `arm64-v8a`, `x86_64` ;
- min SDK : 24 ;
- target SDK : 36 ;
- signature : debug ;
- alignement : 16 Kio.

Le build refuse les sources modifiées depuis la création du plan. Utilisez `w2a plan` à nouveau après chaque modification.

## 5. Vérifier sur émulateur

Démarrez un émulateur ou branchez un appareil autorisé par `adb`, puis :

```powershell
w2a verify C:\projets\mon-programme --expect "texte attendu"
```

La commande installe l'APK, la lance, collecte la transcription finale, prend une capture et vérifie le code de sortie et le texte attendu.

Pour un programme interactif :

```powershell
w2a verify C:\projets\tui --keys "UP,UP,SHOT,DOWN,SHOT,q" --timeout 40
```

Actions autorisées : `UP`, `DOWN`, `LEFT`, `RIGHT`, `ENTER`, `TAB`, `BACKSPACE`, `ESC`, `HOME`, `END`, `PAGEUP`, `PAGEDOWN`, `WAIT:<ms>`, `SHOT`, `q` ou un texte simple. Les séquences shell, séparateurs de commande et caractères de contrôle sont refusés.

## 6. Signature release

La signature release ne copie aucun secret dans le plan. Configurez :

```text
W2A_KEYSTORE
W2A_KEYSTORE_PASS
W2A_KEY_ALIAS
W2A_KEY_PASS
```

Ne lancez pas `verify` comme preuve de distribution pour une release : la transcription de preuve est activée pour les builds debug uniquement.

## Dépannage

- `TOOLCHAIN_MISSING` : relancer `doctor` et vérifier `ANDROID_HOME`.
- `PLAN_STALE` : recréer le plan.
- `CONFIRMATION_REQUIRED` : relancer `plan --yes`.
- `TIMEOUT` : augmenter `--timeout` ou fournir `--keys`.
- `OUTPUT_MISMATCH` : comparer le texte attendu avec la transcription du rapport.
- appareil absent : vérifier `adb devices` et attendre `boot_completed=1`.
