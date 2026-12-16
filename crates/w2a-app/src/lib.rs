//! # w2a-app — couche application
//!
//! Cas d'usage (inspecter, planifier, construire, consulter) orchestrant le domaine,
//! et **ports** (traits) que l'infrastructure implémente. Aucune dépendance vers
//! l'infrastructure : on peut tester tous les cas d'usage avec des doublures en
//! mémoire (voir `tests/engine.rs`).

pub mod engine;
pub mod inspect;
pub mod layout;
pub mod ports;
pub mod reconstruct;

pub use reconstruct::{InitOutcome, ReconstructStatus, Reconstructor};

pub use engine::{
    BuildOutcome, BuildRequest, BuildSummary, Engine, EngineOptions, OutputPolicy, VerifyOutcome,
};
pub use inspect::{InspectOptions, Inspection};
