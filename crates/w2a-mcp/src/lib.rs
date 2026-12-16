//! # w2a-mcp — interface MCP (Model Context Protocol)
//!
//! Couche « interface » de la Clean Architecture : elle traduit des messages
//! JSON-RPC 2.0 en appels au moteur (`w2a_core::Engine`) et ne contient aucune
//! règle métier. Les garde-fous restent ceux du moteur ; ce module en ajoute deux
//! propres aux agents :
//!
//! - `w2a_build_apk` exige `confirm: true` (aucun build implicite) ;
//! - toute sortie d'APK est confinée à la racine du projet (`OutputPolicy::WithinProject`).
//!
//! Chaque outil renvoie `structuredContent` avec un champ `status`
//! (`success` | `partial` | `failure`) ; en cas d'erreur, `error` contient
//! l'`ErrorPayload` stable (code, message, details, remediation).

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use w2a_core::plan::{Abi, PlanRequest, Signing};
use w2a_core::{
    layout, report, BuildRequest, Engine, ErrorPayload, InspectOptions, OutputPolicy,
    Reconstructor, Status, W2aError,
};

/// Versions du protocole MCP acceptées, de la plus récente à la plus ancienne.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub const SERVER_NAME: &str = "w2a-mcp";

/// Outils qui lancent un programme sur l'ordinateur hôte. Ils exigent
/// `allow_host_run: true` et ne sont pas exposés par la console web locale.
pub const HOST_RUN_TOOLS: &[&str] = &["w2a_reconstruct_capture", "w2a_reconstruct_compare"];

// Codes JSON-RPC 2.0.
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

pub struct Server {
    engine: Engine,
    reconstructor: Reconstructor,
    default_timeout_s: u64,
}

impl Server {
    pub fn new(engine: Engine) -> Self {
        Self::with_reconstructor(engine, w2a_core::reconstructor())
    }

    // ─────────────────── Reconstruction (binaire sans source) ───────────────────

    fn tool_reconstruct_status(&mut self, args: &Map<String, Value>) -> ToolResult {
        let path = req_path(args)?;
        let st = self
            .reconstructor
            .status(&path)
            .map_err(|e| e.to_payload())?;
        let status = if st.readiness.ready {
            "success"
        } else {
            "partial"
        };
        Ok(json!({ "status": status, "reconstruct": st }))
    }

    fn tool_reconstruct_init(&mut self, args: &Map<String, Value>) -> ToolResult {
        let path = req_path(args)?;
        if opt_bool(args, "confirm")? != Some(true) {
            return Err(W2aError::ConfirmationRequired(
                "create a reconstruction workspace (confirm: true)".into(),
            )
            .to_payload());
        }
        let out = opt_str(args, "out")?.map(PathBuf::from);
        let force = opt_bool(args, "force")?.unwrap_or(false);
        let o = self
            .reconstructor
            .init(&path, out.as_deref(), force)
            .map_err(|e| e.to_payload())?;
        Ok(json!({
        "status": "success",
        "workspace": o.workspace,
        "brief": o.workspace.join(w2a_core::reconstruct::BRIEF_FILE),
        "manifest": o.manifest,
           }))
    }

    fn tool_reconstruct_capture(&mut self, args: &Map<String, Value>) -> ToolResult {
        let path = req_path(args)?;
        let name = opt_str(args, "name")?.ok_or_else(|| bad_args("'name' est obligatoire"))?;
        let case_args = opt_str_list(args, "args")?.unwrap_or_default();
        let stdin = opt_str(args, "stdin")?.unwrap_or("");
        let timeout = opt_u64(args, "timeout_s")?.unwrap_or(30);
        let allow = opt_bool(args, "allow_host_run")?.unwrap_or(false);
        let case = self
            .reconstructor
            .capture(&path, name, &case_args, stdin, timeout, allow)
            .map_err(|e| e.to_payload())?;
        Ok(json!({ "status": "success", "case": case }))
    }

    fn tool_reconstruct_compare(&mut self, args: &Map<String, Value>) -> ToolResult {
        let path = req_path(args)?;
        let candidate = opt_str(args, "candidate")?
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| bad_args("'candidate' est obligatoire"))?;
        let timeout = opt_u64(args, "timeout_s")?.unwrap_or(30);
        let allow = opt_bool(args, "allow_host_run")?.unwrap_or(false);
        let list = self
            .reconstructor
            .compare_candidate(&path, Path::new(candidate), timeout, allow)
            .map_err(|e| e.to_payload())?;
        let all_ok = list.iter().all(|c| c.ok);
        Ok(json!({
            "status": if all_ok { "success" } else { "failure" },
                   "identical": list.iter().filter(|c| c.ok).count(),
            "total": list.len(),
            "cases": list,
        }))
    }

    pub fn with_reconstructor(engine: Engine, reconstructor: Reconstructor) -> Self {
        let default_timeout_s = engine.options.step_timeout_s;
        Server {
            engine,
            reconstructor,
            default_timeout_s,
        }
    }

    /// Traite une ligne reçue ; renvoie la ligne à écrire (aucune pour une notification).
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let reply = match serde_json::from_str::<Value>(line) {
            Ok(msg) => self.handle(msg),
            Err(e) => Some(rpc_error(
                Value::Null,
                PARSE_ERROR,
                &format!("JSON invalide : {e}"),
            )),
        };
        reply.map(|v| v.to_string())
    }

    /// Traite un message JSON-RPC déjà décodé (requête, notification ou lot).
    pub fn handle(&mut self, msg: Value) -> Option<Value> {
        if let Value::Array(batch) = msg {
            if batch.is_empty() {
                return Some(rpc_error(Value::Null, INVALID_REQUEST, "lot vide"));
            }
            let replies: Vec<Value> = batch.into_iter().filter_map(|m| self.handle(m)).collect();
            return (!replies.is_empty()).then_some(Value::Array(replies));
        }
        let Some(obj) = msg.as_object() else {
            return Some(rpc_error(Value::Null, INVALID_REQUEST, "objet attendu"));
        };
        let id = obj.get("id").cloned();
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            // Réponse du client (nous n'envoyons pas de requêtes) : on l'ignore.
            return id
                .is_none()
                .then(|| rpc_error(Value::Null, INVALID_REQUEST, "champ 'method' manquant"));
        };
        let params = obj.get("params").cloned().unwrap_or(Value::Null);

        // Notification : aucune réponse, quel que soit le résultat (cas laissé explicite).
        #[allow(clippy::question_mark)]
        let Some(id) = id
        else {
            return None;
        };

        let result = match method {
            "initialize" => Ok(self.initialize(&params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tool_definitions() })),
            "tools/call" => self.tools_call(&params),
            other => Err((METHOD_NOT_FOUND, format!("méthode inconnue : {other}"))),
        };
        Some(match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err((code, msg)) => rpc_error(id, code, &msg),
        })
    }

    fn initialize(&self, params: &Value) -> Value {
        let asked = params.get("protocolVersion").and_then(Value::as_str);
        let version = asked
            .filter(|v| PROTOCOL_VERSIONS.contains(v))
            .unwrap_or(PROTOCOL_VERSIONS[0]);
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": { "listChanged": false } },
                   "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
                   "instructions": "Flux conseillé : w2a_inspect → w2a_plan_conversion (montrer le plan \
        à l'utilisateur) → w2a_build_apk avec confirm=true seulement après son accord → \
        w2a_get_artifact. Les erreurs portent un code stable et une remédiation."
        })
    }

    fn tools_call(&mut self, params: &Value) -> Result<Value, (i64, String)> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or((INVALID_PARAMS, "champ 'name' manquant".to_string()))?;
        let empty = Map::new();
        let args = params
            .get("arguments")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        self.call_tool(name, args)
            .map(tool_result)
            .ok_or_else(|| (INVALID_PARAMS, format!("outil inconnu : {name}")))
    }

    /// Appelle un outil et renvoie son contenu structuré (`status`, … ou `error`).
    /// `None` si l'outil n'existe pas. Réutilisé tel quel par l'API web (`w2a ui`).
    pub fn call_tool(&mut self, name: &str, args: &Map<String, Value>) -> Option<Value> {
        let outcome = match name {
            "w2a_inspect" => self.tool_inspect(args),
            "w2a_get_report" => self.tool_get_report(args),
            "w2a_list_targets" => self.tool_list_targets(args),
            "w2a_plan_conversion" => self.tool_plan(args),
            "w2a_build_apk" => self.tool_build(args),
            "w2a_get_artifact" => self.tool_get_artifact(args),
            "w2a_reconstruct_status" => self.tool_reconstruct_status(args),
            "w2a_reconstruct_init" => self.tool_reconstruct_init(args),
            "w2a_reconstruct_capture" => self.tool_reconstruct_capture(args),
            "w2a_reconstruct_compare" => self.tool_reconstruct_compare(args),
            _ => return None,
        };
        Some(match outcome {
            Ok(content) => content,
            Err(e) => json!({ "status": "failure", "error": e }),
        })
    }

    // ───────────────────────────── Outils ─────────────────────────────

    fn tool_inspect(&mut self, args: &Map<String, Value>) -> ToolResult {
        let path = req_path(args)?;
        let mut opts = InspectOptions::default();
        if let Some(t) = opt_str(args, "type")? {
            opts.force_kind = Some(t.parse().map_err(|e: W2aError| e.to_payload())?);
        }
        let archive = opt_bool(args, "archive")?.unwrap_or(true);
        let (ins, archived) = if archive {
            let (ins, p) = self
                .engine
                .inspect_and_archive(&path, &opts)
                .map_err(|e| e.to_payload())?;
            (ins, Some(p.display().to_string()))
        } else {
            (
                self.engine
                    .inspect(&path, &opts)
                    .map_err(|e| e.to_payload())?,
                None,
            )
        };
        Ok(json!({
               "status": ins.report.status,
        "fingerprint": ins.fingerprint,
               "archived_to": archived,
        "report": ins.report,
           }))
    }

    fn tool_get_report(&mut self, args: &Map<String, Value>) -> ToolResult {
        let path = req_path(args)?;
        let format = opt_str(args, "format")?.unwrap_or("json");
        let (report, fp) = self
            .engine
            .latest_report(&path)
            .map_err(|e| e.to_payload())?;
        match format {
            "json" => Ok(json!({ "status": report.status, "fingerprint": fp, "report": report })),
            "markdown" | "md" => Ok(json!({
                   "status": report.status,
            "fingerprint": fp,
                   "markdown": report::to_markdown(&report),
               })),
            other => Err(bad_args(&format!(
                "format '{other}' inconnu (json, markdown)"
            ))),
        }
    }

    fn tool_list_targets(&mut self, args: &Map<String, Value>) -> ToolResult {
        let path = req_path(args)?;
        let ins = self
            .engine
            .inspect(&path, &InspectOptions::default())
            .map_err(|e| e.to_payload())?;
        let r = &ins.report;
        Ok(json!({
               "status": if r.targets.is_empty() { Status::Partial } else { Status::Success },
        "project_name": r.metadata.project_name,
        "primary_kind": r.metadata.primary_kind,
        "targets": r.targets,
        "recommended_method": r.recommendation.method,
        "alternatives": r.recommendation.alternatives,
        "recommended_rendering": r.recommendation.rendering,
        "compatibility": { "score": r.compatibility.score, "level": r.compatibility.level },
           }))
    }

    fn tool_plan(&mut self, args: &Map<String, Value>) -> ToolResult {
        let path = req_path(args)?;
        let p = |e: W2aError| e.to_payload();
        let mut req = PlanRequest {
            target: opt_str(args, "target")?.map(str::to_string),
            app_id: opt_str(args, "app_id")?.map(str::to_string),
            label: opt_str(args, "label")?.map(str::to_string),
            version_name: opt_str(args, "version_name")?.map(str::to_string),
            confirm: opt_bool(args, "confirm")?.unwrap_or(false),
            ..PlanRequest::default()
        };
        if let Some(m) = opt_str(args, "method")? {
            req.method = Some(m.parse().map_err(p)?);
        }
        if let Some(r) = opt_str(args, "rendering")? {
            req.rendering = Some(r.parse().map_err(p)?);
        }
        if let Some(abis) = opt_str_list(args, "abis")? {
            req.abis = Some(
                abis.iter()
                    .map(|a| a.parse::<Abi>())
                    .collect::<w2a_core::Result<Vec<_>>>()
                    .map_err(p)?,
            );
        }
        req.permissions = opt_str_list(args, "permissions")?;
        req.args = opt_str_list(args, "args")?.unwrap_or_default();
        if let Some(s) = opt_str(args, "signing")? {
            req.signing = Some(match s {
                "debug" => Signing::Debug,
                "release" => Signing::Release,
                other => {
                    return Err(W2aError::InvalidPlan(format!(
                        "unknown signing '{other}' (debug, release)"
                    ))
                    .to_payload())
                }
            });
        }
        if let Some(v) = args.get("version_code") {
            let n = v
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| bad_args("'version_code' doit être un entier positif"))?;
            req.version_code = Some(n);
        }
        let save = opt_bool(args, "save")?.unwrap_or(true);
        let (plan, _) = self.engine.plan(&path, &req, save).map_err(p)?;
        let saved_to = if save {
            let root = self.engine.project_root(&path).map_err(p)?;
            Some(layout::plan_json(&root).display().to_string())
        } else {
            None
        };
        Ok(json!({
            "status": if plan.warnings.is_empty() { Status::Success } else { Status::Partial },
            "saved_to": saved_to,
                   "next": if plan.confirmed {
                "Plan confirmé : w2a_build_apk avec confirm=true pour construire."
            } else {
         "Montrez ce plan à l'utilisateur ; après accord, appelez w2a_build_apk avec confirm=true."
            },
            "plan": plan,
        }))
    }

    fn tool_build(&mut self, args: &Map<String, Value>) -> ToolResult {
        let path = req_path(args)?;
        let p = |e: W2aError| e.to_payload();
        // Garde-fou agent : un build n'est jamais implicite.
        if opt_bool(args, "confirm")? != Some(true) {
            return Err(W2aError::ConfirmationRequired(
                "build the APK (pass confirm=true once the user approved the plan)".into(),
            )
            .to_payload());
        }
        let mut plan = self.engine.saved_plan(&path).map_err(p)?;
        // `confirm: true` vaut validation explicite du plan enregistré. L'empreinte
        // des sources, elle, reste contrôlée par le moteur (PLAN_STALE).
        plan.confirmed = true;
        let root = self.engine.project_root(&path).map_err(p)?;
        let output = opt_str(args, "output")?.map(|o| {
            let o = PathBuf::from(o);
            if o.is_absolute() {
                o
            } else {
                root.join(o)
            }
        });
        let req = BuildRequest {
            output,
            overwrite: opt_bool(args, "overwrite")?.unwrap_or(false),
            policy: OutputPolicy::WithinProject,
        };
        self.engine.options.step_timeout_s = match args.get("timeout_s") {
            None => self.default_timeout_s,
            Some(v) => v
                .as_u64()
                .filter(|n| (1..=24 * 3600).contains(n))
                .ok_or_else(|| bad_args("'timeout_s' doit être un entier entre 1 et 86400"))?,
        };
        let outcome = self.engine.build(&path, &plan, &req).map_err(p)?;
        Ok(json!({
               "status": outcome.report.status,
        "build_id": outcome.report.build_id,
        "report_path": outcome.report_path.display().to_string(),
        "apk": outcome.report.apk,
        "error": outcome.error.map(|e| e.to_payload()),
        "report": outcome.report,
           }))
    }

    fn tool_get_artifact(&mut self, args: &Map<String, Value>) -> ToolResult {
        let path = req_path(args)?;
        let p = |e: W2aError| e.to_payload();
        let id = match opt_str(args, "build_id")? {
            Some(id) => id.to_string(),
            None => self
                .engine
                .list_builds(&path)
                .map_err(p)?
                .into_iter()
                .next()
                .map(|b| b.build_id)
                .ok_or_else(|| {
                    W2aError::NotFound {
                        what: "build".into(),
                        id: "latest".into(),
                    }
                    .to_payload()
                })?,
        };
        let report = self.engine.build_report(&path, &id).map_err(p)?;
        let root = self.engine.project_root(&path).map_err(p)?;
        let dir = layout::build_dir(&root, &id);
        let apk_exists = report
            .apk
            .as_ref()
            .is_some_and(|a| Path::new(&a.path).is_file());
        let verify = dir.join("verify.json");
        Ok(json!({
           "status": if report.status == Status::Success && !apk_exists {
        Status::Partial
           } else {
        report.status
           },
           "build_id": id,
           "build_dir": dir.display().to_string(),
           "apk": report.apk,
           "apk_exists": apk_exists,
           "logs_dir": dir.join("logs").display().to_string(),
           "verify_report": verify.is_file().then(|| verify.display().to_string()),
           "report": report,
              }))
    }
}

type ToolResult = std::result::Result<Value, ErrorPayload>;

fn tool_result(content: Value) -> Value {
    let is_error = content.get("status").and_then(Value::as_str) == Some("failure");
    json!({
           "content": [{
        "type": "text",
        "text": serde_json::to_string_pretty(&content).unwrap_or_default(),
           }],
           "structuredContent": content,
    "isError": is_error,
       })
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn bad_args(msg: &str) -> ErrorPayload {
    ErrorPayload {
        code: "INVALID_ARGUMENTS".into(),
        message: msg.into(),
        details: Value::Null,
        remediation: Some("Consultez le inputSchema de l'outil (tools/list).".into()),
    }
}

fn req_path(args: &Map<String, Value>) -> std::result::Result<PathBuf, ErrorPayload> {
    match opt_str(args, "path")? {
        Some(s) if !s.trim().is_empty() => Ok(PathBuf::from(s)),
        _ => Err(bad_args("'path' (chaîne non vide) est obligatoire")),
    }
}

fn opt_str<'a>(
    args: &'a Map<String, Value>,
    key: &str,
) -> std::result::Result<Option<&'a str>, ErrorPayload> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(bad_args(&format!("'{key}' doit être une chaîne"))),
    }
}

fn opt_bool(
    args: &Map<String, Value>,
    key: &str,
) -> std::result::Result<Option<bool>, ErrorPayload> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(bad_args(&format!("'{key}' doit être un booléen"))),
    }
}

fn opt_u64(args: &Map<String, Value>, key: &str) -> std::result::Result<Option<u64>, ErrorPayload> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .filter(|n| *n >= 1)
            .map(Some)
            .ok_or_else(|| bad_args(&format!("'{key}' doit être un entier positif"))),
    }
}

fn opt_str_list(
    args: &Map<String, Value>,
    key: &str,
) -> std::result::Result<Option<Vec<String>>, ErrorPayload> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| bad_args(&format!("'{key}' doit être une liste de chaînes")))
            })
            .collect::<std::result::Result<Vec<_>, _>>()
            .map(Some),
        Some(_) => Err(bad_args(&format!("'{key}' doit être une liste de chaînes"))),
    }
}

/// Définitions publiées par `tools/list`.
pub fn tool_definitions() -> Value {
    let path = json!({
           "type": "string",
    "description": "Dossier du projet Windows (ou fichier .exe) à traiter."
       });
    json!([
               {
            "name": "w2a_inspect",
            "title": "Inspecter un projet Windows",
            "description": "Analyse statique (lecture seule des sources) : type de projet, cibles, dépendances, API Windows, score de compatibilité Android et méthode recommandée. Archive le rapport dans <projet>/.w2a/reports/ sauf archive=false.",
            "inputSchema": {
                "type": "object",
         "properties": {
             "path": path,
             "type": { "type": "string", "enum": ["c", "cpp", "rust", "go", "python", "node", "pe"], "description": "Impose le type au lieu de le détecter." },
             "archive": { "type": "boolean", "default": true }
                },
                "required": ["path"]
                   },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
               },
        {
            "name": "w2a_get_report",
            "title": "Lire le dernier rapport",
                   "description": "Renvoie le dernier rapport archivé par w2a_inspect, sans relancer l'analyse.",
                   "inputSchema": {
         "type": "object",
                "properties": {
             "path": path,
             "format": { "type": "string", "enum": ["json", "markdown"], "default": "json" }
                },
                "required": ["path"]
                   },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
               },
        {
            "name": "w2a_list_targets",
            "title": "Lister les cibles",
            "description": "Liste les exécutables détectés et la méthode de conversion recommandée (lecture seule).",
            "inputSchema": {
         "type": "object",
                "properties": { "path": path },
         "required": ["path"]
            },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
               },
        {
            "name": "w2a_plan_conversion",
            "title": "Préparer un plan de conversion",
            "description": "Construit et enregistre (<projet>/.w2a/plan.json) le plan : méthode, rendu, ABI, permissions, signature, arguments. Le plan est lié à l'empreinte actuelle des sources. Ne construit rien.",
            "inputSchema": {
                "type": "object",
         "properties": {
             "path": path,
             "method": { "type": "string", "enum": ["ndk", "runtime", "hybrid"] },
             "rendering": { "type": "string", "enum": ["raw", "ansi", "tui", "gui"] },
             "target": { "type": "string", "description": "Nom d'une cible renvoyée par w2a_list_targets." },
             "abis": { "type": "array", "items": { "type": "string", "enum": ["arm64-v8a", "x86_64", "armeabi-v7a", "x86"] } },
             "permissions": { "type": "array", "items": { "type": "string" }, "description": "Liste fermée (INTERNET, ACCESS_NETWORK_STATE, WAKE_LOCK, VIBRATE, POST_NOTIFICATIONS)." },
             "signing": { "type": "string", "enum": ["debug", "release"] },
             "app_id": { "type": "string" },
             "label": { "type": "string" },
             "version_name": { "type": "string" },
             "version_code": { "type": "integer", "minimum": 1 },
             "args": { "type": "array", "items": { "type": "string" } },
             "confirm": { "type": "boolean", "default": false },
             "save": { "type": "boolean", "default": true }
         },
                "required": ["path"]
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
               },
               {
            "name": "w2a_build_apk",
            "title": "Construire l'APK",
            "description": "Construit l'APK à partir du plan enregistré. Exige confirm=true, à ne passer qu'après accord explicite de l'utilisateur sur le plan. Refuse un plan périmé (sources modifiées). La sortie reste sous la racine du projet. Les sources ne sont jamais modifiées.",
            "inputSchema": {
                "type": "object",
                "properties": {
             "path": path,
             "confirm": { "type": "boolean", "description": "Doit valoir true." },
             "output": { "type": "string", "description": "Chemin de l'APK, relatif à la racine du projet (défaut : .w2a/out/)." },
             "overwrite": { "type": "boolean", "default": false },
             "timeout_s": { "type": "integer", "minimum": 1, "maximum": 86400, "description": "Délai maximal par étape." }
         },
         "required": ["path", "confirm"]
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false }
               },
               {
            "name": "w2a_get_artifact",
            "title": "Récupérer un build",
            "description": "Renvoie le rapport d'un build (le plus récent par défaut) : chemin et SHA-256 de l'APK, signature, étapes, journaux, rapport de vérification s'il existe.",
            "inputSchema": {
         "type": "object",
                "properties": {
             "path": path,
             "build_id": { "type": "string" }
                },
                "required": ["path"]
                   },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
               }
        ,
        {
            "name": "w2a_reconstruct_status",
     "title": "REA et reconstruction : état",
            "description": "Programme Windows SANS code source : indique si REA (reverse-engineer-anything) et un moteur natif (Ghidra+Java, IDA, Kuna) sont installés, et l'état de l'espace de reconstruction (cas de référence capturés, --keys de vérification). path = binaire .exe ou espace <nom>.w2a-src.",
            "inputSchema": {
         "type": "object",
         "properties": { "path": path },
         "required": ["path"]
            },
     "annotations": { "readOnlyHint": true, "openWorldHint": false }
        },
        {
            "name": "w2a_reconstruct_init",
            "title": "Créer un espace de reconstruction",
            "description": "Crée <nom>.w2a-src à côté du binaire (ou dans 'out') : manifeste (SHA-256 du binaire), consignes RECONSTRUCTION.md pour l'agent, dossier src/ vide. Le binaire n'est ni modifié ni copié. Refuse les binaires GUI.",
            "inputSchema": {
         "type": "object",
         "properties": {
             "path": { "type": "string", "description": "Binaire Windows console (.exe)." },
             "out": { "type": "string", "description": "Dossier de l'espace (défaut : <nom>.w2a-src à côté du binaire)." },
             "confirm": { "type": "boolean", "description": "Doit valoir true." },
      "force": { "type": "boolean", "default": false, "description": "Réinitialise un espace existant (cas perdus)." }
         },
         "required": ["path", "confirm"]
     },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false }
        },
        {
     "name": "w2a_reconstruct_capture",
     "title": "Capturer un cas de référence",
            "description": "LANCE LE BINAIRE D'ORIGINE SUR L'ORDINATEUR (aucun bac à sable) avec les arguments et l'entrée donnés, et enregistre sa sortie comme cas de référence. Exige allow_host_run=true ; seulement pour un binaire de confiance. Vérifie d'abord que le SHA-256 du binaire n'a pas changé.",
            "inputSchema": {
         "type": "object",
         "properties": {
      "path": { "type": "string", "description": "Espace de reconstruction." },
             "name": { "type": "string", "pattern": "^[A-Za-z0-9_-]{1,48}$" },
      "args": { "type": "array", "items": { "type": "string" } },
             "stdin": { "type": "string" },
             "timeout_s": { "type": "integer", "minimum": 1, "maximum": 3600, "default": 30 },
      "allow_host_run": { "type": "boolean", "description": "Doit valoir true." }
         },
         "required": ["path", "name", "allow_host_run"]
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": true }
        },
        {
            "name": "w2a_reconstruct_compare",
            "title": "Comparer le programme reconstruit",
     "description": "LANCE LE PROGRAMME RECONSTRUIT (compilé pour Windows depuis src/) sur chaque cas de référence et compare sortie standard et code de sortie. status=success seulement si tous les cas sont identiques. Exige allow_host_run=true.",
            "inputSchema": {
         "type": "object",
         "properties": {
      "path": { "type": "string", "description": "Espace de reconstruction." },
             "candidate": { "type": "string", "description": "Exécutable reconstruit pour l'hôte." },
      "timeout_s": { "type": "integer", "minimum": 1, "maximum": 3600, "default": 30 },
      "allow_host_run": { "type": "boolean", "description": "Doit valoir true." }
         },
         "required": ["path", "candidate", "allow_host_run"]
            },
     "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": true }
        }
    ])
}
