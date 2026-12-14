# Guide de développement

## Contrôles locaux

Depuis la racine :

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
```

Pour vérifier la variante CLI sans l'interface web :

```powershell
cargo build -p w2a-cli --no-default-features
```

## Parcours Android

Le script SDK prépare un environnement local dans `.w2a` sous le profil utilisateur. Après `doctor`, utiliser un projet fixture :

```powershell
w2a inspect tests/fixtures/c-hello
w2a plan tests/fixtures/c-hello --yes
w2a build tests/fixtures/c-hello
w2a verify tests/fixtures/c-hello --expect "Hello, Android!"
```

Les tests d'intégration Android sont coûteux et nécessitent un émulateur. Ils ne doivent pas être rendus obligatoires pour chaque itération de code purement domaine.

## Règles de contribution

- conserver la direction des dépendances ;
- ne pas introduire de processus, accès disque ou réseau dans `w2a-domain` ;
- ajouter une erreur structurée plutôt qu'un message ad hoc ;
- ne jamais écrire dans les sources ;
- protéger les chemins venant de MCP/web ;
- ajouter une preuve ou un test lorsqu'un comportement de build change ;
- ne pas enregistrer de secrets dans un plan, un rapport ou un journal.

## Interface web

Les fichiers UI sont servis tels quels par `w2a-web`. Après une modification de l'UI, lancer la matrice responsive `100x shots` sur le serveur local et vérifier qu'il n'y a aucun résultat `broken`. Les alertes `weak` doivent être examinées avant une release.
