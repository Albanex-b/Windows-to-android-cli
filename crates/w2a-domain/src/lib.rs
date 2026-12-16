//! # w2a-domain — couche domaine
//!
//! Règles métier pures de Windows-to-android-cli : modèle des rapports, table des
//! règles Windows → Android, détection du type de projet, lecture des manifestes,
//! score de compatibilité, plan de conversion, empreinte des sources.
//!
//! **Règle de dépendance (Clean Architecture)** : ce crate ne dépend d'aucun autre
//! crate w2a et ne fait aucune entrée/sortie (pas de `std::fs`, `std::process`,
//! `std::net`). Les données lui sont passées par la couche application ; les tests
//! d'architecture (`tests/architecture.rs`) le vérifient.

pub mod analysis;
pub mod build;
pub mod deps;
pub mod detect;
pub mod error;
pub mod fingerprint;
pub mod keys;
pub mod model;
pub mod paths;
pub mod plan;
pub mod python;
pub mod reconstruct;
pub mod report;
pub mod rules;
pub mod scan;
pub mod source;

pub use error::{ErrorPayload, Result, W2aError};
pub use model::*;

/// Nom de l'outil tel qu'il apparaît dans les rapports.
pub const TOOL_NAME: &str = "w2a";
/// Version de l'outil.
pub const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn tool_info() -> ToolInfo {
    ToolInfo {
        name: TOOL_NAME.into(),
        version: TOOL_VERSION.into(),
    }
}
