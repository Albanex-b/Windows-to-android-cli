//! Ports : ce dont les cas d'usage ont besoin du monde extérieur, exprimé en traits.
//! Les implémentations vivent dans `w2a-infra` ; les tests utilisent des doublures.

use std::path::{Path, PathBuf};
use w2a_domain::build::{ApkInfo, StepRecord};
use w2a_domain::plan::ConversionPlan;
use w2a_domain::source::SourceListing;
use w2a_domain::Result;

/// Accès en lecture seule à un projet.
pub trait SourceTree: Send + Sync {
    /// Racine canonique du projet.
    fn root(&self) -> &Path;
    fn listing(&self) -> &SourceListing;
    /// Contenu d'un fichier, ou `None` s'il dépasse `max_bytes`.
    fn read(&self, rel: &str, max_bytes: u64) -> Result<Option<Vec<u8>>>;
    /// Vérifie la signature PE (MZ + PE\0\0).
    fn is_pe(&self, rel: &str) -> bool;
}

pub trait SourceTreeFactory: Send + Sync {
    /// `path` peut être un dossier ou un fichier unique.
    fn open(&self, path: &Path, max_files: usize) -> Result<Box<dyn SourceTree>>;
}

/// Verrou exclusif ; libéré à la destruction.
pub trait LockGuard: Send {}

/// Stockage des artefacts (rapports, plans, builds, APK).
pub trait Store: Send + Sync {
    /// Écriture atomique ; refuse d'écraser si `overwrite` est faux.
    fn write(&self, path: &Path, bytes: &[u8], overwrite: bool) -> Result<()>;
    fn read(&self, path: &Path) -> Result<Vec<u8>>;
    fn exists(&self, path: &Path) -> bool;
    fn create_dir_all(&self, path: &Path) -> Result<()>;
    /// Noms des entrées d'un dossier (vide s'il n'existe pas).
    fn list_dir(&self, path: &Path) -> Result<Vec<String>>;
    /// Copie atomique `from` → `to` (fichier temporaire puis renommage) : la
    /// destination n'est jamais à moitié écrite.
    fn publish(&self, from: &Path, to: &Path, overwrite: bool) -> Result<()>;
    fn lock(&self, path: &Path) -> Result<Box<dyn LockGuard>>;
    /// Copie les fichiers listés (chemins relatifs) de `src_root` vers `dst_root`.
    fn copy_tree(&self, src_root: &Path, files: &[String], dst_root: &Path) -> Result<()>;
}

/// Ce que le constructeur d'APK reçoit. Il travaille **uniquement** dans `work_dir`
/// (copie des sources incluse) : les sources de l'utilisateur ne sont jamais touchées.
pub struct BuildJob<'a> {
    pub plan: &'a ConversionPlan,
    /// Copie des sources dans le dossier de travail.
    pub source_copy: PathBuf,
    /// Fichiers à compiler (relatifs à `source_copy`), pour les projets C/C++.
    pub compile_units: Vec<String>,
    /// Dossiers d'en-têtes (relatifs à `source_copy`).
    pub include_dirs: Vec<String>,
    /// Méthode runtime Python : contenu de `__w2a_main__.py` (point d'entrée généré
    /// par le domaine). `None` pour les autres méthodes.
    pub python_main: Option<String>,
    pub work_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub step_timeout_s: u64,
}

pub struct BuiltApk {
    /// APK signée et vérifiée, dans `work_dir`.
    pub path: PathBuf,
    pub info: ApkInfo,
}

/// Résultat brut d'une exécution sur appareil.
pub struct DeviceRun {
    pub device: w2a_domain::build::DeviceInfo,
    pub exit_code: Option<i32>,
    pub transcript: Vec<String>,
    pub screenshot: Option<PathBuf>,
    /// Captures prises par les actions `Shot`, dans l'ordre.
    pub key_shots: Vec<PathBuf>,
}

/// Installe et lance une APK sur un appareil/émulateur, et en rapporte la sortie.
pub trait DeviceRunner: Send + Sync {
    fn run_apk(
        &self,
        apk: &Path,
        app_id: &str,
        timeout_s: u64,
        screenshot: Option<&Path>,
        // Joué après le démarrage ; les captures `Shot` vont à côté de `screenshot`.
        keys: &[w2a_domain::keys::KeyAction],
    ) -> Result<DeviceRun>;
}

/// Détection (lecture seule) des outils de rétro-ingénierie installés : REA et ses moteurs.
pub trait ReverseTools: Send + Sync {
    fn probe(&self) -> Vec<w2a_domain::reconstruct::RevTool>;
}

/// Sortie d'un programme lancé sur l'ordinateur hôte.
pub struct HostRun {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
}

/// Lance un programme **sur l'hôte** (binaire Windows d'origine ou programme
/// reconstruit) pour les tests différentiels. Ce n'est pas un bac à sable : les cas
/// d'usage n'y font appel qu'après un accord explicite (`allow_host_run`).
pub trait HostRunner: Send + Sync {
    fn run(
        &self,
        program: &Path,
        args: &[String],
        stdin: &str,
        cwd: &Path,
        timeout_s: u64,
    ) -> Result<HostRun>;
}

pub trait ApkBuilder: Send + Sync {
    /// Vérifie la présence de la chaîne d'outils sans rien construire.
    fn check_toolchain(&self, plan: &ConversionPlan) -> Result<Vec<String>>;
    /// Construit, signe et vérifie. Chaque étape est ajoutée à `steps`, même en cas d'échec.
    fn build(&self, job: &BuildJob<'_>, steps: &mut Vec<StepRecord>) -> Result<BuiltApk>;
}
