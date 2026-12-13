//! Vue abstraite d'un fichier du projet inspecté : le domaine ne connaît que le chemin
//! relatif et la taille. Le chemin absolu et la lecture restent dans l'infrastructure.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFile {
    /// Chemin relatif à la racine du projet, séparateurs `/`.
    pub rel: String,
    pub size: u64,
}

impl SourceFile {
    pub fn new(rel: impl Into<String>, size: u64) -> Self {
        SourceFile {
            rel: rel.into(),
            size,
        }
    }

    pub fn file_name_lower(&self) -> String {
        self.rel
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    }

    pub fn is_top_level(&self) -> bool {
        !self.rel.contains('/')
    }

    pub fn extension_lower(&self) -> Option<String> {
        let name = self.rel.rsplit('/').next()?;
        let (_, ext) = name.rsplit_once('.')?;
        Some(ext.to_ascii_lowercase())
    }
}

/// Résultat du parcours d'un projet (fourni par l'infrastructure).
#[derive(Debug, Clone, Default)]
pub struct SourceListing {
    pub files: Vec<SourceFile>,
    pub truncated: bool,
    pub skipped_dirs: Vec<String>,
    pub errors: Vec<String>,
}
