//! Validation des chemins (protection contre le path traversal).
//!
//! Toute écriture effectuée par w2a (rapports, projet Android généré, artefacts)
//! doit passer par [`ensure_within`] : on refuse tout chemin qui, une fois
//! normalisé, sort de la racine autorisée.

use crate::error::{Result, W2aError};
use std::path::{Component, Path, PathBuf};

/// Canonicalise un chemin existant et retire le préfixe verbatim Windows (`\\?\`)
/// pour obtenir des chemins comparables et lisibles.
pub fn canonicalize_existing(path: &Path) -> Result<PathBuf> {
    match std::fs::canonicalize(path) {
        Ok(p) => Ok(simplify_verbatim(&p)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(W2aError::PathNotFound(path.to_path_buf()))
        }
        Err(e) => Err(W2aError::io(path, e)),
    }
}

/// `\\?\C:\x` → `C:\x`, `\\?\UNC\srv\share` → `\\srv\share`. Sans effet ailleurs.
pub fn simplify_verbatim(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// Normalisation purement lexicale (`.` supprimé, `..` remonte d'un cran), sans
/// accès disque : permet de valider des chemins de sortie qui n'existent pas encore.
pub fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                // `pop` ne remonte jamais au-delà de la racine/du préfixe.
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Résout `candidate` (relatif à `root` ou absolu) et vérifie qu'il reste sous `root`.
pub fn ensure_within(root: &Path, candidate: &Path) -> Result<PathBuf> {
    let root_n = normalize_lexically(&simplify_verbatim(root));
    let joined = if candidate.is_absolute() {
        simplify_verbatim(candidate)
    } else {
        root_n.join(candidate)
    };
    let normalized = normalize_lexically(&joined);
    if normalized.starts_with(&root_n) {
        Ok(normalized)
    } else {
        Err(W2aError::PathOutsideRoot {
            path: candidate.to_path_buf(),
            root: root.to_path_buf(),
        })
    }
}

/// Chemin relatif à `root`, toujours avec des `/` (stable entre OS dans les rapports).
pub fn rel_display(root: &Path, abs: &Path) -> String {
    let rel = abs.strip_prefix(root).unwrap_or(abs);
    rel.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_traversal() {
        let root = Path::new("/projet");
        assert!(ensure_within(root, Path::new("../etc/passwd")).is_err());
        assert!(ensure_within(root, Path::new("a/../../b")).is_err());
    }

    #[test]
    fn accepts_inner_paths() {
        let root = Path::new("/projet");
        let p = ensure_within(root, Path::new("./out/../rapport.json")).unwrap();
        assert_eq!(p, Path::new("/projet/rapport.json"));
    }

    #[test]
    fn strips_verbatim_prefix() {
        assert_eq!(
            simplify_verbatim(Path::new(r"\\?\C:\x\y")),
            PathBuf::from(r"C:\x\y")
        );
    }
}
