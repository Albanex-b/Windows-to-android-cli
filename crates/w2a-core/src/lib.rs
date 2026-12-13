//! # w2a-core
//!
//! Moteur partagé par le CLI `w2a` et le serveur MCP `w2a-mcp`.
//!
//! Principe directeur : **aucune conversion silencieuse**. Chaque étape produit un
//! rapport structuré, chaque constat cite ses preuves (fichier, ligne, extrait) et
//! chaque rapport déclare explicitement ses limites.
//!
//! Phases : inspection → plan → build → vérification. Ce crate expose pour l'instant
//! la phase d'inspection ([`inspect`]).

pub mod analysis;
pub mod deps;
pub mod detect;
pub mod error;
pub mod inspect;
pub mod io;
pub mod model;
pub mod paths;
pub mod report;
pub mod rules;
pub mod scan;
pub mod walk;

pub use error::{ErrorPayload, Result, W2aError};
pub use inspect::{inspect, InspectOptions};
pub use model::*;

/// Nom de l'outil tel qu'il apparaît dans les rapports.
pub const TOOL_NAME: &str = "w2a";
/// Version de l'outil (celle du crate).
pub const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");
