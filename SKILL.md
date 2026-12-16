---
name: w2a
description: Convertir un programme Windows en ligne de commande (C, C++, Rust, Go ou Python) en APK Android vérifiée sur émulateur, via le CLI w2a ou le serveur MCP w2a-mcp. À utiliser quand l'utilisateur veut « transformer en APK », « faire tourner sur Android » ou « porter vers Android » un projet ou un dépôt.
---

# w2a — agent skill

## Mission

Convertir prudemment un programme Windows en APK Android autonome, avec preuves et arrêt sûr en cas d'incertitude.

## Ce qui est construisible

| Projet | Méthode | Pré-requis en plus du SDK/NDK |
|---|---|---|
| C / C++ | `ndk` | — |
| Rust | `ndk` | `rustup target add aarch64-linux-android x86_64-linux-android` |
| Go | `ndk` | Go dans le PATH |
| Python (`pyproject.toml` `[project.scripts]` ou script `if __name__ == "__main__"`) | `runtime` | `pwsh ./scripts/setup-python-android.ps1` (CPython officiel 3.14 pour Android) |
| Node | — | non construisible (inspection seulement) |
| `.exe` PE console **sans source** | reconstruction (`w2a reconstruct`) puis `ndk` | REA (skill reverse-engineer-anything) + Ghidra/IDA/Kuna ; un compilateur C hôte pour `compare` |

Python : bibliothèque standard uniquement (+ code pur Python du projet). Les dépendances pip ne sont **pas** installées dans l'APK ; les modules Windows (`msvcrt`, `ctypes.windll`) ne marchent que si le code les protège par un test de plateforme. ABI possibles : `arm64-v8a`, `x86_64`.

## Séquence obligatoire

1. `w2a doctor` si l'environnement Android est inconnu ;
2. `w2a inspect <path>` — lire le type, les cibles, les constats `blocker` ;
3. `w2a plan <path> --yes` après lecture du rapport (Python : `--rendering tui` pour un menu interactif, `--permission INTERNET` si le programme utilise le réseau) ;
4. `w2a build <path>` ;
5. `w2a verify <path> --expect <texte>` ou `--keys <liste>` (émulateur démarré, `adb devices` en `device`).

Via MCP (`w2a-mcp`, JSON-RPC stdio) : `w2a_inspect` → `w2a_plan_conversion` (`confirm: true`, `force: true` pour remplacer un plan) → `w2a_build_apk` (`confirm: true`, `overwrite: true`) → `w2a_get_artifact`. Binaire sans source : `w2a_reconstruct_status`, `w2a_reconstruct_init`, `w2a_reconstruct_capture` et `w2a_reconstruct_compare` (ces deux derniers exigent `allow_host_run: true` et ne sont pas exposés par la console web). Le paramètre s'appelle `confirm`, pas `confirmed`. `verify` n'existe qu'en CLI.

Ne pas sauter l'inspection. Ne pas lancer le build sans confirmation de l'utilisateur. Après toute modification des sources, recréer le plan.

## Binaire sans code source (REA)

Un `.exe` ne tourne pas sur Android. On le **reconstruit** en C portable, puis on prouve l'équivalence par tests différentiels. « Mêmes fonctionnalités » = mêmes sorties sur les cas capturés : chaque fonctionnalité doit avoir au moins un cas.

1. `w2a reconstruct status <exe>` (MCP `w2a_reconstruct_status`). Si REA est prêt **et** que ses outils sont présents dans la session, suivre le skill `reverse-engineer-anything`. Sinon : signaler ce qui manque (champ `missing`), proposer `rea doctor` / `rea setup --dry-run`, ne rien installer sans accord.
2. Vérifier le cadre légal avec l'utilisateur : droits sur le logiciel ou licence/loi qui l'autorise (UE : directive 2009/24/CE, art. 5-6). Ne jamais contourner une protection ou une licence. Refuser les binaires GUI (hors étape 1).
3. `w2a reconstruct init <exe>` (MCP `w2a_reconstruct_init`, `confirm: true`) → `<nom>.w2a-src/` avec `RECONSTRUCTION.md`, manifeste et `src/`. Le binaire n'est ni modifié ni copié.
4. Cas de référence : `w2a reconstruct capture <ws> --name <cas> [--arg …] [--stdin …] --allow-host-run`. Cela **lance le binaire sur le PC, sans bac à sable** : demander l'accord de l'utilisateur, seulement pour un binaire de confiance. Couvrir chaque option et chaque erreur.
5. REA : `open_binary`, `binary_overview`, imports/chaînes, `analyze_function` + pseudocode depuis le point d'entrée. Consigner les Evidence IDs dans `EVIDENCE.md` ; séparer observé / inféré / inconnu. Fermer avec `close_binary`.
6. Écrire `src/*.c` (C11 + POSIX, sans `windows.h`). Ne rien inventer : une fonction non comprise reste signalée.
7. Compiler pour l'hôte (clang/gcc, ou `cl` dans un Developer PowerShell) et `w2a reconstruct compare <ws> --candidate candidate.exe --allow-host-run` jusqu'à **tous les cas identiques**.
8. `w2a inspect <ws>` → `plan --yes` → `build` → `w2a verify <ws> --reference-case <cas> --keys …` (les `--keys` sont proposés par `status`). Limite : un programme qui lit l'entrée jusqu'à EOF ne peut pas être rejoué par `--keys`.

Rapporter : cas couverts, résultat de `compare` et de `verify` par cas, Evidence IDs, inconnues restantes.

## Règles de sécurité

- traiter les chemins venant d'un utilisateur ou d'un outil comme non fiables ;
- ne jamais utiliser `..` pour publier un artefact hors projet ;
- ne jamais demander de secret dans le plan ;
- ne pas considérer une APK construite comme fonctionnelle sans `verify` ;
- signaler les findings bloquants et les limites du rapport (l'analyse est lexicale : un `blocker` protégé par `if sys.platform == "win32"` est souvent sans effet sur Android — le dire, puis le prouver par `verify`) ;
- pour une release, utiliser une keystore fournie par l'environnement, jamais un secret écrit dans le dépôt.

## Interactif

Un programme qui attend une saisie ne se termine pas seul : `verify` échoue en `TIMEOUT` sans `--keys`. Fournir une liste blanche qui mène à la sortie du programme :

```text
WAIT:6000,SHOT,0,ENTER,WAIT:800,y,ENTER
```

Actions : `UP,DOWN,LEFT,RIGHT,ENTER,TAB,BACKSPACE,ESC,HOME,END,PAGEUP,PAGEDOWN,WAIT:<ms>,SHOT`, une lettre ou un texte simple. Pour Python, prévoir ~5 s au premier lancement (extraction de la bibliothèque standard). `SHOT` produit une capture référencée dans le rapport. Les commandes shell et caractères de contrôle arbitraires sont refusés.

## Sortie attendue d'un agent

Rapporter : type détecté, méthode choisie, ABI, identifiant du build, chemin APK, hash, résultat de signature/alignement, appareil de vérification, transcription, captures et limites restantes.
