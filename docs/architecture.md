# Architecture

`w2a` suit une séparation Clean Architecture :

```text
w2a-domain ← w2a-app ← w2a-infra / w2a-android ← w2a-core
                                      ↑
                         w2a-cli / w2a-mcp / w2a-web
```

## Domaine

`w2a-domain` ne lance aucun processus et ne dépend ni du réseau ni du système de fichiers. Il contient les modèles, la détection de langage, les règles de portabilité, les empreintes, les plans et les rapports.

Les erreurs possèdent un code stable, un code de sortie CLI et une remédiation lisible. Les invariants importants sont notamment `PLAN_STALE`, `CONFIRMATION_REQUIRED`, `PATH_OUTSIDE_ROOT`, `OUTPUT_MISMATCH` et `INVARIANT_VIOLATED`.

## Application

`w2a-app` orchestre les cas d'usage : inspection, planification, build, vérification, rapports et artefacts. Les dépendances externes sont des ports :

- `SourceTreeFactory` pour lire l'arbre source ;
- `Store` pour les écritures atomiques ;
- `ApkBuilder` pour la construction ;
- `DeviceRunner` pour l'exécution sur appareil.

Le moteur vérifie l'empreinte avant le build et après le build. Une divergence empêche la publication de l'APK.

## Infrastructure

`w2a-infra` fournit les adaptateurs concrets : découverte SDK/JDK/NDK, exécution des commandes, compilation native, génération de ressources Android, dex, empaquetage, alignement, signature, vérification et `adb`.

Les commandes sont journalisées étape par étape sous `.w2a/builds/<id>/logs/`. Les écritures passent par un fichier temporaire puis un renommage atomique.

## Runtime Android

`w2a-android` fournit le template minimal : activité Java, vue terminal, émulateur ANSI, PTY JNI, capture de transcription et emballage de l'exécutable dans les bibliothèques natives. Le programme est installé depuis `nativeLibraryDir` et lancé avec l'environnement Android adapté.

## Interfaces

- `w2a-cli` est l'interface humaine et scriptable ;
- `w2a-mcp` est un serveur JSON-RPC stdio sans état de session complexe ;
- `w2a-web` sert une console locale et réutilise les mêmes outils applicatifs.

Aucune interface ne contourne les préconditions du domaine : la confirmation et la protection des chemins restent obligatoires.
