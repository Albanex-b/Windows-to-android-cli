# Migration d'un `.exe` Windows

Un fichier PE/`.exe` peut être identifié par `w2a inspect`, mais il ne peut pas être exécuté tel quel dans l'APK. Android n'est pas Windows : les DLL, l'ABI, le registre, Win32, les chemins et le modèle de processus diffèrent.

## Parcours recommandé

1. retrouver le projet source correspondant au binaire ;
2. inspecter ce projet avec `w2a inspect` ;
3. traiter les findings `blocker` et `warning` ;
4. choisir une cible Android native ou un runtime documenté ;
5. construire et vérifier sur chaque ABI cible.

Si seul le binaire PE est disponible, l'analyse reste limitée aux métadonnées et aux chaînes détectables. `w2a` ne promet pas de décompilation ni de traduction automatique du code machine.

## Compatibilité

- POSIX/C standard : souvent recompilable après adaptation des chemins et du terminal ;
- WinSock : généralement remplaçable par les sockets Android/POSIX ;
- Win32, registre, services Windows, DLL propriétaires : réécriture ou remplacement requis ;
- GUI Windows : hors périmètre du runtime terminal ;
- dépendances natives : à reconstruire pour chaque ABI Android.

Le rapport d'inspection doit être considéré comme une aide à la décision, pas comme une preuve de compatibilité finale. La preuve finale est `w2a verify` avec un scénario représentatif.
