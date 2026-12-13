//! Parcours du projet.
//!
//! Choix de sécurité et de performance :
//! - les liens symboliques / jonctions ne sont **jamais** suivis (évite de sortir
//!   de la racine et les boucles infinies) ;
//! - les dossiers de build, de dépendances et de VCS sont ignorés ;
//! - le nombre de fichiers est plafonné : au-delà, le rapport passe en `partial`.

use crate::paths::rel_display;
use std::fs;
use std::path::{Path, PathBuf};

pub const SKIP_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".w2a",
    "target",
    "node_modules",
    ".venv",
    "venv",
    "__pycache__",
    ".gradle",
    ".idea",
    ".vs",
    ".vscode",
    "build",
    "out",
    "dist",
    "obj",
];

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub abs: PathBuf,
    /// Chemin relatif à la racine, séparateurs `/`.
    pub rel: String,
    pub size: u64,
}

impl FileEntry {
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

#[derive(Debug, Default)]
pub struct WalkResult {
    pub files: Vec<FileEntry>,
    pub truncated: bool,
    pub skipped_dirs: Vec<String>,
    pub errors: Vec<String>,
}

pub fn walk(root: &Path, max_files: usize) -> WalkResult {
    let mut res = WalkResult::default();
    let mut stack = vec![root.to_path_buf()];

    'outer: while let Some(dir) = stack.pop() {
        let rd = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) => {
                res.errors.push(format!("{}: {e}", rel_display(root, &dir)));
                continue;
            }
        };
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());

        for entry in entries {
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            if ft.is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                if SKIP_DIRS.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
                    res.skipped_dirs.push(rel_display(root, &path));
                } else {
                    stack.push(path);
                }
            } else if ft.is_file() {
                if res.files.len() >= max_files {
                    res.truncated = true;
                    break 'outer;
                }
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                res.files.push(FileEntry {
                    rel: rel_display(root, &path),
                    abs: path,
                    size,
                });
            }
        }
    }
    res.files.sort_by(|a, b| a.rel.cmp(&b.rel));
    res.skipped_dirs.sort();
    res
}

/// Variante pour une entrée qui est un fichier unique (`w2a inspect main.py`).
pub fn single_file(file: &Path) -> WalkResult {
    let size = fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    let rel = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    WalkResult {
        files: vec![FileEntry {
            abs: file.to_path_buf(),
            rel,
            size,
        }],
        ..Default::default()
    }
}
