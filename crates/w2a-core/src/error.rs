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

    #[error("I/O error on {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Forme structurée d'une erreur, renvoyée telle quelle par le MCP et par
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
            W2aError::Io { .. } => "IO_ERROR",
            W2aError::Serialization(_) => "SERIALIZATION_ERROR",
        }
    }

    /// Code de sortie du CLI. 0 = succès, 2 = erreur d'usage (réservé à clap).
    pub fn exit_code(&self) -> i32 {
        match self {
            W2aError::PathNotFound(_)
            | W2aError::PathOutsideRoot { .. }
            | W2aError::InvalidProjectType(_) => 3,
            W2aError::UnknownProjectType(_) => 4,
            W2aError::OutputExists(_) => 5,
            W2aError::Io { .. } => 10,
            W2aError::Serialization(_) => 11,
        }
    }

    /// Suggestion de remédiation lisible (français).
    pub fn remediation(&self) -> Option<String> {
        let text = match self {
     W2aError::PathNotFound(_) => {
  "Vérifiez le chemin : il doit désigner un dossier de projet ou un fichier source existant."
     }
     W2aError::PathOutsideRoot { .. } => {
         "Utilisez un chemin situé à l'intérieur du projet (pas de « .. » qui sort de la racine)."
     }
     W2aError::UnknownProjectType(_) => {
         "Aucun marqueur reconnu (Cargo.toml, go.mod, package.json, CMakeLists.txt, *.c, *.py…). \
   Forcez le type avec --type <c|cpp|rust|go|python|node|pe>."
     }
            W2aError::InvalidProjectType(_) => {
         "Types acceptés : c, cpp, rust, go, python, node, pe."
     }
     W2aError::OutputExists(_) => {
         "Le fichier de sortie existe déjà : choisissez un autre nom ou ajoutez --force pour l'écraser."
     }
     W2aError::Io { .. } => "Vérifiez les droits d'accès et l'espace disque.",
     W2aError::Serialization(_) => return None,
        };
        Some(text.to_string())
    }

    /// Détails structurés (chemins concernés, valeur invalide…).
    pub fn details(&self) -> serde_json::Value {
        match self {
            W2aError::PathNotFound(p)
            | W2aError::UnknownProjectType(p)
            | W2aError::OutputExists(p) => json!({ "path": p.display().to_string() }),
            W2aError::PathOutsideRoot { path, root } => json!({
            "path": path.display().to_string(),
            "root": root.display().to_string(),
               }),
            W2aError::InvalidProjectType(v) => json!({ "value": v }),
            W2aError::Io { path, source } => json!({
            "path": path.display().to_string(),
                   "kind": format!("{:?}", source.kind()),
               }),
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
}
