//! Cas d'usage « reconstruction » : porter un programme console Windows dont on n'a
//! que le binaire. Voir `w2a_domain::reconstruct` pour la démarche.
//!
//! Garde-fous :
//! - le binaire d'origine n'est jamais modifié ni copié ; tout est écrit dans un
//!   espace de travail séparé (`<nom>.w2a-src/` à côté du binaire par défaut) ;
//! - aucun programme n'est lancé sur l'hôte sans `allow_host_run` ;
//! - l'empreinte SHA-256 du binaire est revérifiée avant chaque capture.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use w2a_domain::fingerprint::sha256_hex;
use w2a_domain::reconstruct::{
    self as rc, CaseComparison, OriginalBinary, ReaReadiness, ReconstructionManifest, ReferenceCase,
};
use w2a_domain::{Result, W2aError};

use crate::ports::{HostRunner, ReverseTools, Store};

pub struct Reconstructor {
    store: Arc<dyn Store>,
    tools: Arc<dyn ReverseTools>,
    host: Arc<dyn HostRunner>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InitOutcome {
    pub workspace: PathBuf,
    pub manifest: ReconstructionManifest,
}

/// Résultat de `status` : REA, et l'espace de travail s'il existe.
#[derive(Debug, Clone, Serialize)]
pub struct ReconstructStatus {
    pub readiness: ReaReadiness,
    pub workspace: Option<PathBuf>,
    pub manifest: Option<ReconstructionManifest>,
    /// Pour chaque cas : les `--keys` qui rejouent son entrée dans `w2a verify`.
    pub verify_keys: Vec<(String, Option<Vec<String>>)>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn host_run_refused(what: &str) -> W2aError {
    W2aError::ConfirmationRequired(format!(
        "run {what} on this computer (pass --allow-host-run / allow_host_run: true; \
  only for a trusted binary, there is no sandbox)"
    ))
}

impl Reconstructor {
    pub fn new(
        store: Arc<dyn Store>,
        tools: Arc<dyn ReverseTools>,
        host: Arc<dyn HostRunner>,
    ) -> Self {
        Reconstructor { store, tools, host }
    }

    pub fn readiness(&self) -> ReaReadiness {
        rc::readiness(self.tools.probe())
    }

    /// Espace de travail par défaut : `<dossier du binaire>/<nom>.w2a-src`.
    pub fn default_workspace(exe: &Path) -> PathBuf {
        let stem = exe
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "programme".into());
        exe.parent()
            .unwrap_or(Path::new("."))
            .join(format!("{stem}.w2a-src"))
    }

    fn manifest_path(ws: &Path) -> PathBuf {
        ws.join(rc::MANIFEST_FILE)
    }

    pub fn load(&self, ws: &Path) -> Result<ReconstructionManifest> {
        let p = Self::manifest_path(ws);
        if !self.store.exists(&p) {
            return Err(W2aError::NotFound {
                what: "reconstruction workspace".into(),
                id: ws.display().to_string(),
            });
        }
        Ok(serde_json::from_slice(&self.store.read(&p)?)?)
    }

    fn save(&self, ws: &Path, m: &ReconstructionManifest) -> Result<()> {
        self.store.write(
            &Self::manifest_path(ws),
            serde_json::to_string_pretty(m)?.as_bytes(),
            true,
        )?;
        let brief = rc::brief_markdown(m, &ws.display().to_string());
        self.store
            .write(&ws.join(rc::BRIEF_FILE), brief.as_bytes(), true)
    }

    /// `path` : un binaire (espace par défaut) ou un espace de travail.
    pub fn status(&self, path: &Path) -> Result<ReconstructStatus> {
        let ws = if self.store.exists(&Self::manifest_path(path)) {
            Some(path.to_path_buf())
        } else {
            let d = Self::default_workspace(path);
            self.store.exists(&Self::manifest_path(&d)).then_some(d)
        };
        let manifest = ws.as_deref().map(|w| self.load(w)).transpose()?;
        let verify_keys = manifest
            .iter()
            .flat_map(|m| &m.cases)
            .map(|c| (c.name.clone(), rc::keys_for_stdin(&c.stdin)))
            .collect();
        Ok(ReconstructStatus {
            readiness: self.readiness(),
            workspace: ws,
            manifest,
            verify_keys,
        })
    }

    /// Crée l'espace de travail : manifeste, consignes, dossier `src/` vide.
    pub fn init(&self, exe: &Path, out: Option<&Path>, force: bool) -> Result<InitOutcome> {
        if !self.store.exists(exe) {
            return Err(W2aError::PathNotFound(exe.to_path_buf()));
        }
        let bytes = self.store.read(exe)?;
        if !rc::is_pe_image(&bytes) {
            return Err(W2aError::InvalidProjectType(format!(
                "{} n'est pas un binaire Windows PE",
                exe.display()
            )));
        }
        let subsystem = rc::pe_subsystem(&bytes);
        if subsystem == Some(2) {
            return Err(W2aError::Unsupported {
                what: "GUI Windows binary".into(),
                reason: "Ce binaire utilise le sous-système GUI ; l'étape 1 ne couvre que les \
    programmes console."
                    .into(),
            });
        }
        let ws = out
            .map(Path::to_path_buf)
            .unwrap_or_else(|| Self::default_workspace(exe));
        if self.store.exists(&Self::manifest_path(&ws)) && !force {
            return Err(W2aError::OutputExists(Self::manifest_path(&ws)));
        }
        self.store.create_dir_all(&ws.join(rc::SOURCE_DIR))?;
        let original = OriginalBinary {
            file_name: exe
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path: exe.display().to_string(),
            sha256: sha256_hex(&bytes),
            size: bytes.len() as u64,
            subsystem,
        };
        let manifest = ReconstructionManifest::new(original, self.readiness(), now());
        self.save(&ws, &manifest)?;
        Ok(InitOutcome {
            workspace: ws,
            manifest,
        })
    }

    /// Lance le binaire d'origine et enregistre sa sortie comme cas de référence.
    pub fn capture(
        &self,
        ws: &Path,
        name: &str,
        args: &[String],
        stdin: &str,
        timeout_s: u64,
        allow_host_run: bool,
    ) -> Result<ReferenceCase> {
        rc::validate_case_name(name)?;
        let mut m = self.load(ws)?;
        if !allow_host_run {
            return Err(host_run_refused("the original Windows binary"));
        }
        let exe = PathBuf::from(&m.original.path);
        let actual = sha256_hex(&self.store.read(&exe)?);
        if actual != m.original.sha256 {
            return Err(W2aError::InvariantViolated(format!(
  "le binaire d'origine a changé depuis l'initialisation (attendu {}, trouvé {actual})",
         m.original.sha256
            )));
        }
        let run_dir = ws.join(rc::RUN_DIR);
        self.store.create_dir_all(&run_dir)?;
        let out = self.host.run(&exe, args, stdin, &run_dir, timeout_s)?;
        let case = ReferenceCase {
            name: name.into(),
            args: args.to_vec(),
            stdin: stdin.into(),
            stdout: out.stdout,
            stderr: out.stderr,
            exit_code: out.exit_code,
            captured_at_unix: now(),
        };
        m.upsert_case(case.clone());
        self.save(ws, &m)?;
        Ok(case)
    }

    /// Lance le programme reconstruit (compilé pour l'hôte) sur chaque cas.
    pub fn compare_candidate(
        &self,
        ws: &Path,
        candidate: &Path,
        timeout_s: u64,
        allow_host_run: bool,
    ) -> Result<Vec<CaseComparison>> {
        let m = self.load(ws)?;
        if m.cases.is_empty() {
            return Err(W2aError::NotFound {
                what: "reference case".into(),
                id: "(aucun : lancez d'abord w2a reconstruct capture)".into(),
            });
        }
        if !allow_host_run {
            return Err(host_run_refused("the reconstructed candidate"));
        }
        if !self.store.exists(candidate) {
            return Err(W2aError::PathNotFound(candidate.to_path_buf()));
        }
        let run_dir = ws.join(rc::RUN_DIR);
        self.store.create_dir_all(&run_dir)?;
        m.cases
            .iter()
            .map(|c| {
                let out = self
                    .host
                    .run(candidate, &c.args, &c.stdin, &run_dir, timeout_s)?;
                Ok(rc::compare_exact(c, &out.stdout, out.exit_code))
            })
            .collect()
    }

    /// Compare la transcription d'un `w2a verify` à un cas de référence.
    pub fn compare_transcript(
        &self,
        ws: &Path,
        case: &str,
        transcript: &[String],
        exit_code: Option<i32>,
    ) -> Result<CaseComparison> {
        let m = self.load(ws)?;
        Ok(rc::compare_in_order(m.case(case)?, transcript, exit_code))
    }
}
