# Migration d'un `.exe` Windows

Un fichier PE/`.exe` ne peut pas être exécuté tel quel dans l'APK : Android n'est pas Windows (DLL, ABI, registre, Win32, chemins et modèle de processus diffèrent).

## Avec le code source

1. inspecter le projet avec `w2a inspect` ;
2. traiter les findings `blocker` et `warning` ;
3. `w2a plan`, `w2a build`, `w2a verify` sur chaque ABI cible.

## Sans code source : `w2a reconstruct`

Pour un programme **console** dont on n'a que le binaire. w2a ne traduit pas le code machine automatiquement : il organise une reconstruction assistée et **prouve** l'équivalence par tests différentiels.

| Étape | Commande | Effet |
|---|---|---|
| 0 | `w2a reconstruct status [exe]` | REA (CLI, déclaration MCP) et moteurs natifs : Ghidra + Java, IDA, Kuna |
| 1 | `w2a reconstruct init app.exe` | crée `app.w2a-src/` : `w2a-reconstruct.json` (SHA-256 du binaire), `RECONSTRUCTION.md`, `src/` |
| 2 | `w2a reconstruct capture app.w2a-src --name aide --arg --help --allow-host-run` | lance le binaire d'origine et enregistre sortie + code de sortie |
| 3 | REA (skill `reverse-engineer-anything`) | décompilation, pseudocode, preuves (Evidence IDs) |
| 4 | écrire `src/*.c` | C11 + POSIX, sans `windows.h` |
| 5 | `w2a reconstruct compare app.w2a-src --candidate candidate.exe --allow-host-run` | lance le programme reconstruit sur chaque cas ; échec au premier écart |
| 6 | `w2a inspect/plan/build app.w2a-src` puis `w2a verify app.w2a-src --reference-case aide` | même comparaison sur Android (lignes attendues dans l'ordre) |

### Garde-fous

- **Exécution sur l'hôte** : `capture` et `compare` lancent un programme réel sur le PC, **sans bac à sable**, seulement avec `--allow-host-run` (`allow_host_run: true` en MCP). La console web locale n'expose pas ces deux outils (réponse 403).
- Le binaire d'origine n'est jamais modifié ni copié ; son SHA-256 est revérifié avant chaque capture.
- Les programmes sont lancés dans un dossier vide (`.w2a-run/`), avec délai maximal et sortie plafonnée à 4 Mio par flux.
- Les binaires GUI sont refusés (étape 2 de la feuille de route).

### Cadre légal

Ne reconstruire que des logiciels dont vous détenez les droits, ou dans les limites de leur licence et de la loi. Dans l'UE, la directive 2009/24/CE (art. 5 et 6) encadre l'étude et la décompilation à des fins d'interopérabilité. w2a ne contourne aucune protection.

### Limites

- L'équivalence n'est prouvée **que pour les cas capturés** : un cas au moins par option, entrée et message d'erreur.
- Sur Android, l'entrée standard est rejouée par `--keys` (texte simple + `ENTER`). Un programme qui lit jusqu'à la fin de l'entrée (EOF) ne se termine pas ainsi : vérifier ce cas sur l'hôte avec `compare`.
- Comparaison sur Android : sortie standard seulement (la transcription mélange l'écho des saisies, toléré en mode « dans l'ordre »).

## Compatibilité des API

- POSIX/C standard : recompilable ;
- WinSock : sockets POSIX ;
- console Win32 (`SetConsoleTextAttribute`…) : séquences ANSI ;
- registre, services Windows, DLL propriétaires : réécriture ou remplacement requis ;
- GUI Windows : hors périmètre du runtime terminal.

La preuve finale reste `w2a verify` avec des scénarios représentatifs.
