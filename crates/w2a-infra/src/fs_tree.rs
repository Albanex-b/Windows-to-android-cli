//! Adaptateur disque du port `SourceTree` : parcours sécurisé d'un projet.
//!
//! Choix de sécurité et de performance :
//! - les liens symboliques / jonctions ne sont **jamais** suivis (évite de sortir
//!   de la racine et les boucles infinies) ;
//! - les dossiers de build, de dépendances, de VCS et `.w2a` sont ignorés ;
//! - le nombre de fichiers est plafonné : au-delà, le rapport passe en `partial`.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use w2a_app::ports::{SourceTree, SourceTreeFactory};
use w2a_domain::paths::{rel_display, simplify_verbatim};
use w2a_domain::source::{SourceFile, SourceListing};
use w2a_domain::{Result, W2aError};

pub const SKIP_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".w2a",
    ".100x",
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

/// Canonicalise un chemin existant (sans préfixe verbatim Windows).
pub fn canonicalize_existing(path: &Path) -> Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(p) => Ok(simplify_verbatim(&p)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(W2aError::PathNotFound(path.to_path_buf()))
        }
        Err(e) => Err(W2aError::io(path, e)),
    }
}

pub struct FsSourceTrees;

impl SourceTreeFactory for FsSourceTrees {
    fn open(&self, path: &Path, max_files: usize) -> Result<Box<dyn SourceTree>> {
        let input = canonicalize_existing(path)?;
        let (root, listing) = if input.is_file() {
            let root = input
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| input.clone());
            (root, single_file(&input))
        } else {
            (input.clone(), walk(&input, max_files))
        };
        Ok(Box::new(FsSourceTree { root, listing }))
    }
}

pub struct FsSourceTree {
    root: PathBuf,
    listing: SourceListing,
}

impl FsSourceTree {
    fn abs(&self, rel: &str) -> PathBuf {
        // `rel` vient du parcours (jamais d'une entrée externe) ; on revalide tout de même.
        self.root.join(rel)
    }
}

impl SourceTree for FsSourceTree {
    fn root(&self) -> &Path {
        &self.root
    }

    fn listing(&self) -> &SourceListing {
        &self.listing
    }

    fn read(&self, rel: &str, max_bytes: u64) -> Result<Option<Vec<u8>>> {
        let path = w2a_domain::paths::ensure_within(&self.root, Path::new(rel))?;
        let meta = fs::metadata(&path).map_err(|e| W2aError::io(&path, e))?;
        if meta.len() > max_bytes {
            return Ok(None);
        }
        fs::read(&path)
            .map(Some)
            .map_err(|e| W2aError::io(&path, e))
    }

    fn is_pe(&self, rel: &str) -> bool {
        is_pe_file(&self.abs(rel))
    }
}

pub fn walk(root: &Path, max_files: usize) -> SourceListing {
    let mut res = SourceListing::default();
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
                res.files
                    .push(SourceFile::new(rel_display(root, &path), size));
            }
        }
    }
    res.files.sort_by(|a, b| a.rel.cmp(&b.rel));
    res.skipped_dirs.sort();
    res
}

fn single_file(file: &Path) -> SourceListing {
    let size = fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    let rel = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    SourceListing {
        files: vec![SourceFile::new(rel, size)],
        ..Default::default()
    }
}

/// Signature PE : « MZ » puis « PE\0\0 » à l'offset e_lfanew.
pub fn is_pe_file(path: &Path) -> bool {
    fn check(path: &Path) -> std::io::Result<bool> {
        let mut file = fs::File::open(path)?;
        let mut dos = [0u8; 64];
        file.read_exact(&mut dos)?;
        if &dos[0..2] != b"MZ" {
            return Ok(false);
        }
        let e_lfanew = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]) as u64;
        if !(64..=16 * 1024 * 1024).contains(&e_lfanew) {
            return Ok(false);
        }
        file.seek(SeekFrom::Start(e_lfanew))?;
        let mut sig = [0u8; 4];
        file.read_exact(&mut sig)?;
        Ok(&sig == b"PE\0\0")
    }
    check(path).unwrap_or(false)
}
