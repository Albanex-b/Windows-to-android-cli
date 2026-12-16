//! # w2a-infra — couche infrastructure
//!
//! Adaptateurs des ports de `w2a-app` vers le monde réel : disque (parcours,
//! stockage atomique, verrou), outils Android (SDK, NDK, JDK), appareil (adb).
//! Rien ici ne décide : les règles sont dans le domaine, l'orchestration dans l'app.

pub mod apk;
pub mod device;
pub mod fs_tree;
pub mod process;
pub mod pyruntime;
pub mod revtools;
pub mod sdk;
pub mod store;

pub use apk::AndroidApkBuilder;
pub use fs_tree::FsSourceTrees;
pub use store::FsStore;
