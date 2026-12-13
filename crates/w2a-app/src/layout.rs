//! Disposition du dossier d'état `<projet>/.w2a/` (ignoré par le parcours des sources,
//! donc jamais compté dans l'empreinte).
//!
//! ```text
//! .w2a/
//! ├── lock   verrou d'un build en cours
//! ├── reports/      inspection.json + inspection.md (dernière inspection)
//! ├── plan.json     dernier plan validé
//! ├── builds/<id>/  build.json, build.md, logs/, work/ (copie des sources, intermédiaires)
//! └── out/          APK publiées par défaut
//! ```

use std::path::{Path, PathBuf};

pub const STATE_DIR: &str = ".w2a";

pub fn state_dir(root: &Path) -> PathBuf {
    root.join(STATE_DIR)
}
pub fn lock_file(root: &Path) -> PathBuf {
    state_dir(root).join("lock")
}
pub fn report_json(root: &Path) -> PathBuf {
    state_dir(root).join("reports").join("inspection.json")
}
pub fn report_md(root: &Path) -> PathBuf {
    state_dir(root).join("reports").join("inspection.md")
}
pub fn plan_json(root: &Path) -> PathBuf {
    state_dir(root).join("plan.json")
}
pub fn builds_dir(root: &Path) -> PathBuf {
    state_dir(root).join("builds")
}
pub fn build_dir(root: &Path, id: &str) -> PathBuf {
    builds_dir(root).join(id)
}
pub fn out_dir(root: &Path) -> PathBuf {
    state_dir(root).join("out")
}

/// Identifiant de build lisible et triable : `20261213-153012-1a2b`.
pub fn build_id(unix_secs: u64, nanos: u32) -> String {
    let (y, m, d) = civil_from_days((unix_secs / 86_400) as i64);
    let s = unix_secs % 86_400;
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}-{:04x}",
        s / 3600,
        (s / 60) % 60,
        s % 60,
        (nanos >> 16) & 0xffff
    )
}

/// Jours depuis 1970-01-01 → (année, mois, jour) — algorithme de H. Hinnant.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_ids_are_dated() {
        // 2026-12-13 15:30:12 UTC
        assert_eq!(build_id(1_797_175_812, 0), "20261213-153012-0000");
        assert_eq!(build_id(0, 0), "19700101-000000-0000");
    }
}
