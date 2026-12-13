//! Écritures sûres : jamais d'écrasement implicite, écriture atomique
//! (fichier temporaire dans le même dossier puis renommage) pour ne jamais laisser
//! un fichier à moitié écrit en cas d'interruption.

use crate::error::{Result, W2aError};
use std::fs;
use std::path::Path;

pub fn write_atomic(path: &Path, bytes: &[u8], overwrite: bool) -> Result<()> {
    if path.exists() && !overwrite {
        return Err(W2aError::OutputExists(path.to_path_buf()));
    }
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(|e| W2aError::io(dir, e))?;

    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".into());
    let tmp = dir.join(format!(".{file_name}.{}.w2a-tmp", std::process::id()));

    fs::write(&tmp, bytes).map_err(|e| W2aError::io(&tmp, e))?;
    // Sous Windows, `rename` remplace la destination (MoveFileEx + REPLACE_EXISTING).
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(W2aError::io(path, e));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_overwrite_without_flag() {
        let dir = std::env::temp_dir().join(format!("w2a-io-test-{}", std::process::id()));
        let file = dir.join("r.json");
        write_atomic(&file, b"1", false).unwrap();
        let err = write_atomic(&file, b"2", false).unwrap_err();
        assert_eq!(err.code(), "OUTPUT_EXISTS");
        write_atomic(&file, b"3", true).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"3");
        let _ = fs::remove_dir_all(&dir);
    }
}
