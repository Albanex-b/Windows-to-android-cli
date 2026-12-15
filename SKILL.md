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
| `.exe` PE | `hybrid` | analyse seulement, pas d'APK |

Python : bibliothèque standard uniquement (+ code pur Python du projet). Les dépendances pip ne sont **pas** installées dans l'APK ; les modules Windows (`msvcrt`, `ctypes.windll`) ne marchent que si le code les protège par un test de plateforme. ABI possibles : `arm64-v8a`, `x86_64`.

## Séquence obligatoire

1. `w2a doctor` si l'environnement Android est inconnu ;
2. `w2a inspect <path>` — lire le type, les cibles, les constats `blocker` ;
3. `w2a plan <path> --yes` après lecture du rapport (Python : `--rendering tui` pour un menu interactif, `--permission INTERNET` si le programme utilise le réseau) ;
4. `w2a build <path>` ;
5. `w2a verify <path> --expect <texte>` ou `--keys <liste>` (émulateur démarré, `adb devices` en `device`).

Via MCP (`w2a-mcp`, JSON-RPC stdio) : `w2a_inspect` → `w2a_plan_conversion` (`confirm: true`, `force: true` pour remplacer un plan) → `w2a_build_apk` (`confirm: true`, `overwrite: true`) → `w2a_get_artifact`. Le paramètre s'appelle `confirm`, pas `confirmed`. `verify` n'existe qu'en CLI.

Ne pas sauter l'inspection. Ne pas lancer le build sans confirmation de l'utilisateur. Après toute modification des sources, recréer le plan.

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
