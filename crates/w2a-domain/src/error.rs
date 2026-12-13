//! Erreurs typées du moteur.
//!
//! Convention : le message (`Display`) est en anglais car il est destiné aux machines
//! (JSON, MCP) ; la remédiation est en français car elle s'adresse à l'utilisateur.
//! Chaque variante a un code stable (`code()`) et un code de sortie CLI (`exit_code()`).

use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::PathBuf;
use thiserror::Error;

pub type Result<T> = std::result::Result<T, W2aError>;

#[derive(Debug, Error)]
pub enum W2aError {
    #[error("path not found: {}", .0.display())]
    PathNotFound(PathBuf),

    #[error("path escapes allowed root: {} (root: {})", path.display(), root.display())]
    PathOutsideRoot { path: PathBuf, root: PathBuf },

    #[error("no supported project type detected in {}", .0.display())]
    UnknownProjectType(PathBuf),

    #[error("invalid project type: {0}")]
    InvalidProjectType(String),

    #[error("output already exists: {}", .0.display())]
    OutputExists(PathBuf),

    #[error("invalid conversion plan: {0}")]
    InvalidPlan(String),

    #[error("explicit confirmation required to {0}")]
    ConfirmationRequired(String),

    #[error("plan is stale: sources changed since inspection (plan {expected}, now {actual})")]
    PlanStale { expected: String, actual: String },

    #[error("unsupported conversion: {what}")]
    Unsupported { what: String, reason: String },

    #[error("toolchain component missing: {component}")]
    ToolchainMissing {
        component: String,
        searched: Vec<String>,
    },

    #[error("build step '{step}' failed (exit code {code:?})")]
    BuildStepFailed {
        step: String,
        code: Option<i32>,
        log: PathBuf,
        tail: String,
    },

    #[error("build step '{step}' timed out after {seconds}s")]
    Timeout { step: String, seconds: u64 },

    #[error("another build holds the lock: {}", .0.display())]
    Locked(PathBuf),

    #[error("invariant violated: {0}")]
    InvariantViolated(String),

    #[error("expected text not found in program output: {expected:?}")]
    OutputMismatch { expected: String },

    #[error("{what} not found: {id}")]
    NotFound { what: String, id: String },

    #[error("I/O error on {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Forme structurée d'une erreur, renvoyée telle quelle par le MCP, l'API web et
/// `w2a --format json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorPayload {
    pub code: String,
    pub message: String,
    pub details: serde_json::Value,
    pub remediation: Option<String>,
}

impl W2aError {
    /// Code machine stable (ne jamais renommer : les agents s'en servent).
    pub fn code(&self) -> &'static str {
        match self {
            W2aError::PathNotFound(_) => "PATH_NOT_FOUND",
            W2aError::PathOutsideRoot { .. } => "PATH_OUTSIDE_ROOT",
            W2aError::UnknownProjectType(_) => "UNKNOWN_PROJECT_TYPE",
            W2aError::InvalidProjectType(_) => "INVALID_PROJECT_TYPE",
            W2aError::OutputExists(_) => "OUTPUT_EXISTS",
            W2aError::InvalidPlan(_) => "INVALID_PLAN",
            W2aError::ConfirmationRequired(_) => "CONFIRMATION_REQUIRED",
            W2aError::PlanStale { .. } => "PLAN_STALE",
            W2aError::Unsupported { .. } => "UNSUPPORTED_CONVERSION",
            W2aError::ToolchainMissing { .. } => "TOOLCHAIN_MISSING",
            W2aError::BuildStepFailed { .. } => "BUILD_STEP_FAILED",
            W2aError::Timeout { .. } => "TIMEOUT",
            W2aError::Locked(_) => "LOCKED",
            W2aError::InvariantViolated(_) => "INVARIANT_VIOLATED",
            W2aError::OutputMismatch { .. } => "OUTPUT_MISMATCH",
            W2aError::NotFound { .. } => "NOT_FOUND",
            W2aError::Io { .. } => "IO_ERROR",
            W2aError::Serialization(_) => "SERIALIZATION_ERROR",
        }
    }

    /// Code de sortie du CLI. 0 = succès, 2 = erreur d'usage (réservé à clap).
    pub fn exit_code(&self) -> i32 {
        match self {
            W2aError::PathNotFound(_)
            | W2aError::PathOutsideRoot { .. }
            | W2aError::InvalidProjectType(_)
            | W2aError::InvalidPlan(_)
            | W2aError::NotFound { .. } => 3,
            W2aError::UnknownProjectType(_) => 4,
            W2aError::OutputExists(_) => 5,
            W2aError::ConfirmationRequired(_)
            | W2aError::PlanStale { .. }
            | W2aError::Unsupported { .. } => 6,
            W2aError::ToolchainMissing { .. } => 7,
            W2aError::BuildStepFailed { .. } | W2aError::Timeout { .. } => 8,
            W2aError::Locked(_) => 9,
            W2aError::Io { .. } => 10,
            W2aError::Serialization(_) => 11,
            W2aError::InvariantViolated(_) => 12,
            W2aError::OutputMismatch { .. } => 13,
        }
    }

    /// Suggestion de remédiation lisible (français).
    pub fn remediation(&self) -> Option<String> {
        let text = match self {
     W2aError::PathNotFound(_) => {
         "Vérifiez le chemin : il doit désigner un dossier de projet ou un fichier source existant.".into()
     }
     W2aError::PathOutsideRoot { .. } => {
  "Utilisez un chemin situé à l'intérieur du projet (pas de « .. » qui sort de la racine).".into()
     }
     W2aError::UnknownProjectType(_) => {
  "Aucun marqueur reconnu (Cargo.toml, go.mod, package.json, CMakeLists.txt, *.c, *.py…). \
   Forcez le type avec --type <c|cpp|rust|go|python|node|pe>."
      .into()
     }
     W2aError::InvalidProjectType(_) => "Types acceptés : c, cpp, rust, go, python, node, pe.".into(),
     W2aError::OutputExists(_) => {
         "Le fichier de sortie existe déjà : choisissez un autre nom ou ajoutez --force pour l'écraser.".into()
     }
     W2aError::InvalidPlan(_) => "Corrigez l'option indiquée puis relancez `w2a plan`.".into(),
     W2aError::ConfirmationRequired(_) => {
         "Relisez le plan, puis confirmez : --yes (CLI), \"confirm\": true (MCP, API web).".into()
     }
     W2aError::PlanStale { .. } => {
         "Les sources ont changé depuis l'inspection : relancez `w2a inspect` puis `w2a plan`.".into()
     }
     W2aError::Unsupported { reason, .. } => reason.clone(),
     W2aError::ToolchainMissing { component, .. } => format!(
  "Composant absent : {component}. Installez le SDK/NDK avec scripts/setup-android-sdk.ps1 \
   (ou .sh), ou définissez ANDROID_HOME / ANDROID_NDK_HOME."
     ),
     W2aError::BuildStepFailed { log, .. } => {
         format!("Consultez le journal complet : {}", log.display())
     }
     W2aError::Timeout { .. } => "Relancez ; si cela persiste, augmentez --timeout.".into(),
     W2aError::Locked(_) => {
  "Un autre build tourne sur ce projet. Attendez-le, ou supprimez le verrou s'il est orphelin.".into()
     }
     W2aError::InvariantViolated(_) => {
         "Arrêt de sécurité : aucun fichier n'a été publié. Signalez ce cas avec le rapport de build.".into()
     }
     W2aError::NotFound { .. } => "Vérifiez l'identifiant (voir w2a_list_targets / le dossier .w2a).".into(),
     W2aError::OutputMismatch { .. } => {
  "Le programme s'est exécuté mais sa sortie ne contient pas le texte attendu : \
   comparez avec la transcription du rapport de vérification."
      .into()
     }
     W2aError::Io { .. } => "Vérifiez les droits d'accès et l'espace disque.".into(),
     W2aError::Serialization(_) => return None,
 };
        Some(text)
    }

    /// Détails structurés (chemins concernés, valeur invalide…).
    pub fn details(&self) -> serde_json::Value {
        let p = |p: &PathBuf| p.display().to_string();
        match self {
            W2aError::PathNotFound(x)
            | W2aError::UnknownProjectType(x)
            | W2aError::OutputExists(x)
            | W2aError::Locked(x) => {
                json!({ "path": p(x) })
            }
            W2aError::PathOutsideRoot { path, root } => json!({ "path": p(path), "root": p(root) }),
            W2aError::InvalidProjectType(v) => json!({ "value": v }),
            W2aError::InvalidPlan(v) | W2aError::InvariantViolated(v) => json!({ "reason": v }),
            W2aError::ConfirmationRequired(a) => json!({ "action": a }),
            W2aError::PlanStale { expected, actual } => {
                json!({ "expected": expected, "actual": actual })
            }
            W2aError::Unsupported { what, reason } => json!({ "what": what, "reason": reason }),
            W2aError::ToolchainMissing {
                component,
                searched,
            } => {
                json!({ "component": component, "searched": searched })
            }
            W2aError::BuildStepFailed {
                step,
                code,
                log,
                tail,
            } => {
                json!({ "step": step, "exit_code": code, "log": p(log), "tail": tail })
            }
            W2aError::Timeout { step, seconds } => json!({ "step": step, "seconds": seconds }),
            W2aError::NotFound { what, id } => json!({ "what": what, "id": id }),
            W2aError::OutputMismatch { expected } => json!({ "expected": expected }),
            W2aError::Io { path, source } => {
                json!({ "path": p(path), "kind": format!("{:?}", source.kind()) })
            }
            W2aError::Serialization(_) => json!({}),
        }
    }

    pub fn to_payload(&self) -> ErrorPayload {
        ErrorPayload {
            code: self.code().to_string(),
            message: self.to_string(),
            details: self.details(),
            remediation: self.remediation(),
        }
    }

    /// Raccourci pour envelopper une erreur d'E/S avec le chemin concerné.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        W2aError::Io {
            path: path.into(),
            source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_contains_code_and_remediation() {
        let err = W2aError::InvalidProjectType("cobol".into());
        let p = err.to_payload();
        assert_eq!(p.code, "INVALID_PROJECT_TYPE");
        assert_eq!(p.details["value"], "cobol");
        assert!(p.remediation.unwrap().contains("rust"));
        assert_eq!(err.exit_code(), 3);
    }

    #[test]
    fn every_error_has_distinct_code() {
        let errs = [
            W2aError::ConfirmationRequired("build".into()),
            W2aError::PlanStale {
                expected: "a".into(),
                actual: "b".into(),
            },
            W2aError::Locked(PathBuf::from("x")),
            W2aError::InvariantViolated("y".into()),
        ];
        let mut codes: Vec<_> = errs.iter().map(|e| e.code()).collect();
        codes.dedup();
        assert_eq!(codes.len(), errs.len());
    }
}
