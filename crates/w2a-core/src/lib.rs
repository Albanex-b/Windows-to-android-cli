//! # w2a-core — façade et point d'assemblage
//!
//! Seul endroit où les adaptateurs réels (`w2a-infra`) sont branchés sur les cas
//! d'usage (`w2a-app`) : le « composition root » de la Clean Architecture. Les
//! interfaces (CLI, MCP, web) ne dépendent que de ce crate.
//!
//! Il réexporte aussi le domaine pour que les interfaces n'aient qu'un import.

use std::path::Path;
use std::sync::Arc;

pub use w2a_app::{
    inspect::fingerprint, layout, BuildOutcome, BuildRequest, BuildSummary, Engine, EngineOptions,
    InspectOptions, Inspection, OutputPolicy, VerifyOutcome,
};
pub use w2a_domain::*;
pub use w2a_infra::sdk;
pub use w2a_infra::store::write_atomic;

/// Moteur branché sur le disque, les outils Android et adb.
pub fn engine() -> Engine {
    Engine::new(
        Arc::new(w2a_infra::FsSourceTrees),
        Arc::new(w2a_infra::FsStore),
        Arc::new(w2a_infra::AndroidApkBuilder::default()),
    )
    .with_device(Arc::new(w2a_infra::device::AdbDevice))
}

/// Reconstruction d'un binaire sans source : REA détecté sur l'hôte, stockage disque,
/// exécution locale (soumise à `allow_host_run`).
pub fn reconstructor() -> w2a_app::Reconstructor {
    w2a_app::Reconstructor::new(
        Arc::new(w2a_infra::FsStore),
        Arc::new(w2a_infra::revtools::LocalReverseTools),
        Arc::new(w2a_infra::revtools::LocalHostRunner),
    )
}

pub use w2a_app::{InitOutcome, ReconstructStatus, Reconstructor};

/// Inspection en lecture seule (aucune écriture), raccourci pour les tests et scripts.
pub fn inspect(path: &Path, opts: &InspectOptions) -> Result<InspectionReport> {
    Ok(engine().inspect(path, opts)?.report)
}
