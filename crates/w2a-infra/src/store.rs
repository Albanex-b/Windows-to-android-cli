//! Adaptateur disque du port `Store`.
//!
//! - Écriture atomique : fichier temporaire dans le même dossier, puis renommage ;
//!   un fichier n'est jamais vu à moitié écrit, même si le processus est tué.
//! - Jamais d'écrasement implicite.
//! - Verrou : fichier créé en mode exclusif (`create_new`), supprimé à la libération.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use w2a_app::ports::{LockGuard, Store};
use w2a_domain::{Result, W2aError};

pub struct FsStore;

/// Écriture atomique utilisable hors du port (CLI : `--output`).
pub fn write_atomic(path: &Path, bytes: &[u8], overwrite: bool) -> Result<()> {
    if path.exists() && !overwrite {
        return Err(W2aError::OutputExists(path.to_path_buf()));
    }
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(|e| W2aError::io(dir, e))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".into());
    let tmp = dir.join(format!(".{name}.{}.w2a-tmp", std::process::id()));
    {
        let mut f = fs::File::create(&tmp).map_err(|e| W2aError::io(&tmp, e))?;
        f.write_all(bytes).map_err(|e| W2aError::io(&tmp, e))?;
        // Données sur disque avant le renommage : sinon un arrêt brutal pourrait laisser
        // un fichier final vide.
        f.sync_all().map_err(|e| W2aError::io(&tmp, e))?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(W2aError::io(path, e));
    }
    Ok(())
}

struct FileLock(PathBuf);
impl LockGuard for FileLock {}
impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Store for FsStore {
    fn write(&self, path: &Path, bytes: &[u8], overwrite: bool) -> Result<()> {
        write_atomic(path, bytes, overwrite)
    }

    fn read(&self, path: &Path) -> Result<Vec<u8>> {
        fs::read(path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                W2aError::PathNotFound(path.to_path_buf())
            } else {
                W2aError::io(path, e)
            }
        })
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn create_dir_all(&self, path: &Path) -> Result<()> {
        fs::create_dir_all(path).map_err(|e| W2aError::io(path, e))
    }

    fn list_dir(&self, path: &Path) -> Result<Vec<String>> {
        match fs::read_dir(path) {
            Ok(rd) => Ok(rd
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(W2aError::io(path, e)),
        }
    }

    fn publish(&self, from: &Path, to: &Path, overwrite: bool) -> Result<()> {
        let bytes = self.read(from)?;
        write_atomic(to, &bytes, overwrite)
    }

    fn lock(&self, path: &Path) -> Result<Box<dyn LockGuard>> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| W2aError::io(dir, e))?;
        }
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(mut f) => {
                let _ = writeln!(f, "pid={}", std::process::id());
                Ok(Box::new(FileLock(path.to_path_buf())))
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                Err(W2aError::Locked(path.to_path_buf()))
            }
            Err(e) => Err(W2aError::io(path, e)),
        }
    }

    fn copy_tree(&self, src_root: &Path, files: &[String], dst_root: &Path) -> Result<()> {
        for rel in files {
            // Les chemins viennent du parcours ; on refuse tout de même toute évasion.
            let src = w2a_domain::paths::ensure_within(src_root, Path::new(rel))?;
            let dst = w2a_domain::paths::ensure_within(dst_root, Path::new(rel))?;
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent).map_err(|e| W2aError::io(parent, e))?;
            }
            fs::copy(&src, &dst).map_err(|e| W2aError::io(&src, e))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("w2a-store-{name}-{}", std::process::id()))
    }

    #[test]
    fn refuses_overwrite_without_flag() {
        let dir = tmp("ow");
        let file = dir.join("r.json");
        write_atomic(&file, b"1", false).unwrap();
        assert_eq!(
            write_atomic(&file, b"2", false).unwrap_err().code(),
            "OUTPUT_EXISTS"
        );
        write_atomic(&file, b"3", true).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"3");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lock_is_exclusive_and_released_on_drop() {
        let dir = tmp("lock");
        let lock = dir.join("lock");
        let g = FsStore.lock(&lock).unwrap();
        assert_eq!(FsStore.lock(&lock).err().unwrap().code(), "LOCKED");
        drop(g);
        assert!(FsStore.lock(&lock).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }
}
