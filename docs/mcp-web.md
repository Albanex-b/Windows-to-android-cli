# MCP et console web

## Serveur MCP

Lancer le serveur en stdio :

```powershell
cargo run -p w2a-mcp
```

Le protocole est JSON-RPC 2.0. Le serveur traite `initialize`, `tools/list` et `tools/call`. Les outils sont :

- `w2a_inspect` ;
- `w2a_get_report` ;
- `w2a_list_targets` ;
- `w2a_plan_conversion` ;
- `w2a_build_apk` ;
- `w2a_get_artifact`.

Les paramètres de chemin sont contrôlés et les sorties sont confinées à la racine du projet. `w2a_build_apk` exige `confirm: true`; un appel sans confirmation renvoie une erreur structurée et ne lance pas de build.

Le serveur n'est pas un service réseau : il lit une requête par ligne sur stdin et écrit une réponse par ligne sur stdout. Les logs de diagnostic doivent rester sur stderr.

## Console web

```powershell
cargo run -p w2a-cli -- ui --port 7878
```

La console appelle le même protocole applicatif via HTTP local. Les routes utiles sont :

- `GET /api/health` ;
- `POST /api/tool/<nom>` ;
- `GET /api/shot/<id>`.

La sécurité par défaut est volontairement restrictive : écoute loopback, vérification de `Host`, vérification d'`Origin`, en-tête client attendu, limite de taille de requête, CSP et refus des chemins hors projet.

Cette interface est conçue pour un poste local. Pour une exposition distante, ajouter une authentification, un proxy TLS et une politique CORS explicitement revue ; ne pas publier directement le serveur de développement.

## Tests

Les tests MCP vérifient le handshake, la liste d'outils, les erreurs JSON-RPC et les garde-fous plan/build. Les tests web vérifient les fichiers statiques, les en-têtes de sécurité, le rejet des origines étrangères et le parcours inspect/plan/build.
