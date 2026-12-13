//! Phase 3 : le rapport de build, avec ses preuves (étapes, journaux, signature,
//! empreintes avant/après).

use crate::error::ErrorPayload;
use crate::model::{Status, ToolInfo};
use crate::plan::ConversionPlan;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

pub const BUILD_SCHEMA_VERSION: &str = "1.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepRecord {
    pub name: String,
    /// Commande affichée telle qu'exécutée (sans secret : les mots de passe sont masqués).
    pub command: String,
    pub duration_ms: u64,
    pub exit_code: Option<i32>,
    pub ok: bool,
    /// Journal de l'étape, relatif au dossier du build.
    pub log: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SigningInfo {
    pub debug: bool,
    pub schemes: Vec<String>,
    pub cert_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApkInfo {
    pub path: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub abis: Vec<String>,
    pub signing: SigningInfo,
    pub zipalign_16k: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildReport {
    pub schema_version: String,
    pub tool: ToolInfo,
    pub build_id: String,
    pub status: Status,
    pub plan: ConversionPlan,
    pub apk: Option<ApkInfo>,
    pub steps: Vec<StepRecord>,
    pub source_fingerprint_before: String,
    pub source_fingerprint_after: Option<String>,
    pub started_at_unix: u64,
    pub duration_ms: u64,
    pub error: Option<ErrorPayload>,
    pub limits: Vec<String>,
}

pub fn build_to_markdown(r: &BuildReport) -> String {
    let mut s = String::new();
    let status = match r.status {
        Status::Success => "success",
        Status::Partial => "partial",
 Status::Failure => "failure",
    };
    let _ = writeln!(s, "# Rapport de build w2a — {} ({})\n", r.plan.label, r.build_id);
    let _ = writeln!(s, "- **Statut** : `{status}` — {} ms", r.duration_ms);
    let _ = writeln!(
        s,
 "- **Plan** : `{}` / rendu `{}` / ABI {} / signature {:?}",
 r.plan.method.as_str(),
        r.plan.rendering.as_str(),
 r.plan.abis.iter().map(|a| a.as_str()).collect::<Vec<_>>().join(", "),
        r.plan.signing
    );
    let _ = writeln!(s, "- **Empreinte des sources (avant)** : `{}`", r.source_fingerprint_before);
    if let Some(after) = &r.source_fingerprint_after {
 let same = if after == &r.source_fingerprint_before { "identique ✔" } else { "DIFFÉRENTE ✘" };
        let _ = writeln!(s, "- **Empreinte des sources (après)** : {same}");
    }
    if let Some(apk) = &r.apk {
        let _ = writeln!(s, "\n## APK\n");
 let _ = writeln!(s, "- Fichier : `{}` ({} octets)", apk.path, apk.size_bytes);
 let _ = writeln!(s, "- SHA-256 : `{}`", apk.sha256);
        let _ = writeln!(s, "- ABI : {}", apk.abis.join(", "));
        let _ = writeln!(
     s,
     "- Signature : {} ({}){}",
     if apk.signing.debug { "debug" } else { "release" },
     apk.signing.schemes.join(", "),
     apk.signing
         .cert_sha256
  .as_ref()
  .map(|c| format!(", certificat SHA-256 `{c}`"))
         .unwrap_or_default()
        );
        let _ = writeln!(s, "- Alignement 16 Kio : {}", if apk.zipalign_16k { "vérifié" } else { "non vérifié" });
    }
    if let Some(e) = &r.error {
        let _ = writeln!(s, "\n## Échec\n\n`{}` — {}", e.code, e.message);
 if let Some(rem) = &e.remediation {
     let _ = writeln!(s, "\n→ {rem}");
 }
    }
    let _ = writeln!(s, "\n## Étapes\n");
    let _ = writeln!(s, "| Étape | Résultat | Durée | Journal |");
    let _ = writeln!(s, "|---|---|---|---|");
    for st in &r.steps {
        let res = if st.ok { "ok".to_string() } else { format!("échec ({:?})", st.exit_code) };
 let _ = writeln!(s, "| {} | {} | {} ms | `{}` |", st.name, res, st.duration_ms, st.log);
    }
    let _ = writeln!(s, "\n## Limites\n");
    for l in &r.limits {
 let _ = writeln!(s, "- {l}");
    }
    s
}
