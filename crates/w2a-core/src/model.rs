//! Modèle de données des rapports.
//!
//! Les identifiants et valeurs énumérées sont en anglais `snake_case` : ils forment
//! le contrat machine (JSON, MCP) et ne doivent pas changer sans incrémenter
//! [`REPORT_SCHEMA_VERSION`]. Les textes descriptifs sont en français.

use crate::error::W2aError;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

pub const REPORT_SCHEMA_VERSION: &str = "1.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectKind {
    C,
    Cpp,
    Rust,
    Go,
    Python,
    Node,
    PeBinary,
}

impl ProjectKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ProjectKind::C => "c",
            ProjectKind::Cpp => "cpp",
            ProjectKind::Rust => "rust",
            ProjectKind::Go => "go",
            ProjectKind::Python => "python",
            ProjectKind::Node => "node",
            ProjectKind::PeBinary => "pe_binary",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ProjectKind::C => "C",
            ProjectKind::Cpp => "C++",
            ProjectKind::Rust => "Rust",
            ProjectKind::Go => "Go",
            ProjectKind::Python => "Python",
            ProjectKind::Node => "Node.js",
            ProjectKind::PeBinary => "Binaire Windows (PE)",
        }
    }
}

impl fmt::Display for ProjectKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ProjectKind {
    type Err = W2aError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s.trim().to_ascii_lowercase().as_str() {
            "c" => ProjectKind::C,
            "cpp" | "c++" | "cxx" => ProjectKind::Cpp,
            "rust" | "rs" => ProjectKind::Rust,
            "go" | "golang" => ProjectKind::Go,
            "python" | "py" => ProjectKind::Python,
            "node" | "nodejs" | "node.js" | "js" => ProjectKind::Node,
            "pe" | "pe_binary" | "exe" => ProjectKind::PeBinary,
            _ => return Err(W2aError::InvalidProjectType(s.to_string())),
        })
    }
}

/// Statut d'une opération, à la manière de Zword : `partial` signifie « résultat
/// exploitable mais incomplet » (voir `limits`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Success,
    Partial,
    Failure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Indication, aucune action requise.
    Info,
    /// Adaptation nécessaire mais un équivalent Android/POSIX existe.
    Warning,
    /// Pas d'équivalent direct : réécriture ou exclusion nécessaire.
    Blocker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    WindowsHeader,
    Win32Api,
    ConsoleApi,
    FileSystem,
    WindowsPath,
    Registry,
    DynamicLoading,
    Process,
    Threading,
    Network,
    Gui,
    PlatformConditional,
    Tui,
    Ansi,
}

/// Preuve : où et quoi. `line` commence à 1 (0 = fichier entier).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub file: String,
    pub line: usize,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub rule_id: String,
    pub category: Category,
    pub severity: Severity,
    pub symbol: String,
    pub description: String,
    pub android_mapping: Option<String>,
    /// Nombre total d'occurrences (les preuves listées peuvent être tronquées).
    pub occurrences: usize,
    pub evidence: Vec<Evidence>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Portability {
    Portable,
    /// Un équivalent ou un shim existe (ex. ws2_32 → sockets BSD).
    Replaceable,
    /// Code natif à recompiler pour Android (extensions C Python, addons Node…).
    NeedsNativeBuild,
    NotPortable,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dependency {
    pub name: String,
    pub version: Option<String>,
    /// `cargo`, `pip`, `npm`, `go`, `native`.
    pub ecosystem: String,
    pub portability: Portability,
    /// Dépendance déclarée uniquement pour Windows (cfg, marqueur d'environnement) :
    /// elle ne sera pas compilée pour Android.
    pub windows_only: bool,
    pub note: Option<String>,
    pub declared_in: Evidence,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub name: String,
    pub kind: ProjectKind,
    pub entry: Evidence,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KindDetection {
    pub kind: ProjectKind,
    /// Confiance heuristique 0–100.
    pub confidence: u8,
    pub evidence: Vec<Evidence>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metadata {
    pub project_name: String,
    pub root: String,
    pub primary_kind: ProjectKind,
    /// `true` si le type a été imposé par l'utilisateur (`--type`).
    pub forced_kind: bool,
    pub detected_kinds: Vec<KindDetection>,
    pub build_system: Option<String>,
    pub files_total: usize,
    pub files_analyzed: usize,
    pub files_skipped: usize,
    pub analysis_ms: u64,
    pub generated_at_unix: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatLevel {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Compatibility {
    /// Score heuristique 0–100 (voir `analysis::compute_compatibility`).
    pub score: u8,
    pub level: CompatLevel,
    pub blockers: usize,
    pub warnings: usize,
    pub infos: usize,
    pub windows_apis: Vec<String>,
    pub non_portable_dependencies: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// Recompilation native (NDK / cross-compilation).
    Ndk,
    /// Embarquement d'un interpréteur (Python, Node.js).
    Runtime,
    /// Analyse approfondie + génération assistée d'un équivalent natif.
    Hybrid,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Ndk => "ndk",
            Method::Runtime => "runtime",
            Method::Hybrid => "hybrid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rendering {
    Raw,
    Ansi,
    Tui,
    Gui,
}

impl Rendering {
    pub fn as_str(self) -> &'static str {
        match self {
            Rendering::Raw => "raw",
            Rendering::Ansi => "ansi",
            Rendering::Tui => "tui",
            Rendering::Gui => "gui",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effort {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recommendation {
    pub method: Method,
    pub alternatives: Vec<Method>,
    pub rendering: Rendering,
    /// La sortie semble structurée : une GUI Compose peut être *proposée* (jamais imposée).
    pub gui_candidate: bool,
    pub permissions: Vec<String>,
    pub steps: Vec<String>,
    pub risks: Vec<String>,
    pub effort: Effort,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolInfo {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InspectionReport {
    pub schema_version: String,
    pub tool: ToolInfo,
    pub status: Status,
    pub metadata: Metadata,
    pub targets: Vec<Target>,
    pub dependencies: Vec<Dependency>,
    pub compatibility: Compatibility,
    pub findings: Vec<Finding>,
    pub recommendation: Recommendation,
    pub limits: Vec<String>,
}
