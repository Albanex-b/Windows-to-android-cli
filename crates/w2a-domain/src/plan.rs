//! Phase 2 : le plan de conversion.
//!
//! Un plan est le **contrat** entre l'utilisateur et le build : méthode, rendu, ABI,
//! permissions, signature. Il est lié aux sources par leur empreinte : si une seule
//! ligne change après l'inspection, le build refuse le plan (`PLAN_STALE`). Il doit
//! aussi être confirmé explicitement (`CONFIRMATION_REQUIRED`).

use crate::error::{Result, W2aError};
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

pub const PLAN_SCHEMA_VERSION: &str = "1.0";
pub const MIN_SDK: u32 = 24;
pub const TARGET_SDK: u32 = 36;

/// Permissions qu'un plan peut demander. Liste fermée : une APK générée n'a aucune
/// raison de demander davantage, et une permission inconnue est une faute de frappe.
pub const ALLOWED_PERMISSIONS: &[&str] = &[
    "android.permission.INTERNET",
    "android.permission.ACCESS_NETWORK_STATE",
    "android.permission.WAKE_LOCK",
    "android.permission.VIBRATE",
    "android.permission.POST_NOTIFICATIONS",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Abi {
    #[serde(rename = "arm64-v8a")]
    Arm64V8a,
    #[serde(rename = "x86_64")]
    X86_64,
    #[serde(rename = "armeabi-v7a")]
    ArmeabiV7a,
    #[serde(rename = "x86")]
    X86,
}

impl Abi {
    pub const DEFAULT: [Abi; 2] = [Abi::Arm64V8a, Abi::X86_64];

    pub fn as_str(self) -> &'static str {
        match self {
            Abi::Arm64V8a => "arm64-v8a",
            Abi::X86_64 => "x86_64",
            Abi::ArmeabiV7a => "armeabi-v7a",
            Abi::X86 => "x86",
        }
    }

    /// Triple clang du NDK, API minimale incluse.
    pub fn clang_target(self, api: u32) -> String {
        let base = match self {
            Abi::Arm64V8a => "aarch64-linux-android",
            Abi::X86_64 => "x86_64-linux-android",
            Abi::ArmeabiV7a => "armv7a-linux-androideabi",
            Abi::X86 => "i686-linux-android",
        };
        format!("{base}{api}")
    }

    pub fn rust_target(self) -> &'static str {
        match self {
            Abi::Arm64V8a => "aarch64-linux-android",
            Abi::X86_64 => "x86_64-linux-android",
            Abi::ArmeabiV7a => "armv7-linux-androideabi",
            Abi::X86 => "i686-linux-android",
        }
    }

    pub fn go_arch(self) -> &'static str {
        match self {
            Abi::Arm64V8a => "arm64",
            Abi::X86_64 => "amd64",
            Abi::ArmeabiV7a => "arm",
            Abi::X86 => "386",
        }
    }
}

impl fmt::Display for Abi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Abi {
    type Err = W2aError;
    fn from_str(s: &str) -> Result<Self> {
        Ok(match s.trim().to_ascii_lowercase().as_str() {
            "arm64-v8a" | "arm64" | "aarch64" => Abi::Arm64V8a,
            "x86_64" | "x64" | "amd64" => Abi::X86_64,
            "armeabi-v7a" | "armv7" | "arm" => Abi::ArmeabiV7a,
            "x86" | "i686" => Abi::X86,
            other => return Err(W2aError::InvalidPlan(format!("unknown ABI '{other}'"))),
        })
    }
}

impl FromStr for Method {
    type Err = W2aError;
    fn from_str(s: &str) -> Result<Self> {
        Ok(match s.trim().to_ascii_lowercase().as_str() {
            "ndk" | "native" => Method::Ndk,
            "runtime" => Method::Runtime,
            "hybrid" => Method::Hybrid,
            other => {
                return Err(W2aError::InvalidPlan(format!(
                    "unknown method '{other}' (ndk, runtime, hybrid)"
                )))
            }
        })
    }
}

impl FromStr for Rendering {
    type Err = W2aError;
    fn from_str(s: &str) -> Result<Self> {
        Ok(match s.trim().to_ascii_lowercase().as_str() {
            "raw" => Rendering::Raw,
            "ansi" => Rendering::Ansi,
            "tui" => Rendering::Tui,
            "gui" => Rendering::Gui,
            other => {
                return Err(W2aError::InvalidPlan(format!(
                    "unknown rendering '{other}' (raw, ansi, tui, gui)"
                )))
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signing {
    /// Clé de debug locale (~/.w2a/debug.keystore), générée si absente.
    Debug,
    /// Keystore fournie par W2A_KEYSTORE, W2A_KEYSTORE_PASS, W2A_KEY_ALIAS, W2A_KEY_PASS.
    /// Aucun secret n'est jamais écrit dans le plan.
    Release,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversionPlan {
    pub schema_version: String,
    pub project_name: String,
    pub kind: ProjectKind,
    pub target: String,
    pub app_id: String,
    pub label: String,
    pub version_name: String,
    pub version_code: u32,
    pub method: Method,
    pub rendering: Rendering,
    pub abis: Vec<Abi>,
    pub permissions: Vec<String>,
    pub signing: Signing,
    /// Arguments passés au programme à chaque lancement.
    pub args: Vec<String>,
    pub min_sdk: u32,
    pub target_sdk: u32,
    /// Empreinte des sources au moment de l'inspection (voir `fingerprint`).
    pub source_fingerprint: String,
    pub compatibility_score: u8,
    /// Vrai seulement après validation explicite par l'utilisateur ou l'agent.
    pub confirmed: bool,
    /// Points d'attention relevés à la validation (n'empêchent pas le plan).
    pub warnings: Vec<String>,
}

/// Choix de l'utilisateur. Tout champ absent reprend la recommandation du rapport.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanRequest {
    pub method: Option<Method>,
    pub rendering: Option<Rendering>,
    pub target: Option<String>,
    pub abis: Option<Vec<Abi>>,
    pub permissions: Option<Vec<String>>,
    pub signing: Option<Signing>,
    pub app_id: Option<String>,
    pub label: Option<String>,
    pub version_name: Option<String>,
    pub version_code: Option<u32>,
    pub args: Vec<String>,
    pub confirm: bool,
}

pub fn make_plan(
    report: &InspectionReport,
    fingerprint: &str,
    req: &PlanRequest,
) -> Result<ConversionPlan> {
    let kind = report.metadata.primary_kind;
    let rec = &report.recommendation;
    let method = req.method.unwrap_or(rec.method);
    check_method(kind, method)?;
    let rendering = req.rendering.unwrap_or(rec.rendering);

    let target = match &req.target {
        Some(t) => {
            if !report.targets.is_empty() && !report.targets.iter().any(|x| &x.name == t) {
                let known: Vec<_> = report.targets.iter().map(|x| x.name.as_str()).collect();
                return Err(W2aError::InvalidPlan(format!(
                    "unknown target '{t}' (known: {})",
                    known.join(", ")
                )));
            }
            t.clone()
        }
        None => report
            .targets
            .first()
            .map(|t| t.name.clone())
            .unwrap_or_else(|| report.metadata.project_name.clone()),
    };

    let mut abis = req.abis.clone().unwrap_or_else(|| Abi::DEFAULT.to_vec());
    abis.sort();
    abis.dedup();
    if abis.is_empty() {
        return Err(W2aError::InvalidPlan("at least one ABI is required".into()));
    }

    let mut permissions = Vec::new();
    for p in req
        .permissions
        .clone()
        .unwrap_or_else(|| rec.permissions.clone())
    {
        let full = if p.contains('.') {
            p.clone()
        } else {
            format!("android.permission.{}", p.to_ascii_uppercase())
        };
        if !ALLOWED_PERMISSIONS.contains(&full.as_str()) {
            return Err(W2aError::InvalidPlan(format!(
                "permission '{p}' is not allowed (allowed: {})",
                ALLOWED_PERMISSIONS.join(", ")
            )));
        }
        if !permissions.contains(&full) {
            permissions.push(full);
        }
    }

    let app_id = req
        .app_id
        .clone()
        .unwrap_or_else(|| format!("io.w2a.app.{}", slug(&target)));
    validate_app_id(&app_id)?;
    let label = req.label.clone().unwrap_or_else(|| target.clone());
    if label.trim().is_empty() || label.chars().count() > 50 {
        return Err(W2aError::InvalidPlan(
            "label must be 1 to 50 characters".into(),
        ));
    }
    let version_code = req.version_code.unwrap_or(1);
    if version_code == 0 {
        return Err(W2aError::InvalidPlan("version_code must be ≥ 1".into()));
    }

    let mut warnings = Vec::new();
    for p in &rec.permissions {
        if !permissions.contains(p) {
            warnings.push(format!(
                "Permission recommandée absente : {p} (le programme semble utiliser le réseau)."
            ));
        }
    }
    if rendering == Rendering::Gui {
        warnings.push(
            "Rendu gui : w2a exporte un gabarit Compose, mais ne le construit pas encore.".into(),
        );
    }
    if method == Method::Hybrid {
        warnings.push(
            "Méthode hybrid : produit un dossier d'analyse et un plan de réécriture, pas d'APK."
                .into(),
        );
    }
    if report.compatibility.blockers > 0 {
        warnings.push(format!(
            "{} constat(s) bloquant(s) : le build échouera tant qu'ils ne sont pas adaptés.",
            report.compatibility.blockers
        ));
    }
    if rendering == Rendering::Raw && rec.rendering != Rendering::Raw {
        warnings.push(format!(
            "Rendu raw choisi alors que {} est recommandé : couleurs ignorées.",
            rec.rendering.as_str()
        ));
    }

    Ok(ConversionPlan {
        schema_version: PLAN_SCHEMA_VERSION.to_string(),
        project_name: report.metadata.project_name.clone(),
        kind,
        target,
        app_id,
        label,
        version_name: req.version_name.clone().unwrap_or_else(|| "1.0".into()),
        version_code,
        method,
        rendering,
        abis,
        permissions,
        signing: req.signing.unwrap_or(Signing::Debug),
        args: req.args.clone(),
        min_sdk: MIN_SDK,
        target_sdk: TARGET_SDK,
        source_fingerprint: fingerprint.to_string(),
        compatibility_score: report.compatibility.score,
        confirmed: req.confirm,
        warnings,
    })
}

fn check_method(kind: ProjectKind, method: Method) -> Result<()> {
    use ProjectKind::*;
    let ok = match method {
        Method::Ndk => matches!(kind, C | Cpp | Rust | Go),
        Method::Runtime => matches!(kind, Python | Node),
        Method::Hybrid => true,
    };
    if ok {
        Ok(())
    } else {
        Err(W2aError::InvalidPlan(format!(
            "method '{}' does not apply to a {} project",
            method.as_str(),
            kind.as_str()
        )))
    }
}

/// Précondition du build : plan confirmé et sources inchangées.
pub fn check_buildable(plan: &ConversionPlan, current_fingerprint: &str) -> Result<()> {
    if !plan.confirmed {
        return Err(W2aError::ConfirmationRequired(
            "build the APK from this plan".into(),
        ));
    }
    if plan.source_fingerprint != current_fingerprint {
        return Err(W2aError::PlanStale {
            expected: plan.source_fingerprint.clone(),
            actual: current_fingerprint.to_string(),
        });
    }
    Ok(())
}

const JAVA_KEYWORDS: &[&str] = &[
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "final",
    "finally",
    "float",
    "for",
    "goto",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "try",
    "void",
    "volatile",
    "while",
    "true",
    "false",
    "null",
];

/// Segment de nom de paquet Java valide dérivé d'un nom libre.
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let mut out = out.trim_matches('_').to_string();
    if out.is_empty() {
        out = "app".into();
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, 'a');
    }
    if JAVA_KEYWORDS.contains(&out.as_str()) {
        out.push_str("_app");
    }
    out
}

pub fn validate_app_id(id: &str) -> Result<()> {
    let segments: Vec<&str> = id.split('.').collect();
    let valid = segments.len() >= 2
        && id.len() <= 150
        && segments.iter().all(|s| {
            let mut ch = s.chars();
            matches!(ch.next(), Some(c) if c.is_ascii_alphabetic())
                && ch.all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !JAVA_KEYWORDS.contains(s)
        });
    if valid {
        Ok(())
    } else {
        Err(W2aError::InvalidPlan(format!(
            "invalid application id '{id}' (expected e.g. io.w2a.app.hello)"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_valid_package_segments() {
        assert_eq!(slug("Hello World!"), "hello_world");
        assert_eq!(slug("3d-viewer"), "a3d_viewer");
        assert_eq!(slug("int"), "int_app");
        assert_eq!(slug("ü"), "app");
        for s in ["hello", "rust-tui", "go-hello", "x"] {
            validate_app_id(&format!("io.w2a.app.{}", slug(s))).unwrap();
        }
    }

    #[test]
    fn app_id_validation() {
        assert!(validate_app_id("io.w2a").is_ok());
        assert!(validate_app_id("hello").is_err());
        assert!(validate_app_id("io.2bad").is_err());
        assert!(validate_app_id("io.class.x").is_err());
    }

    #[test]
    fn abi_parsing() {
        assert_eq!("arm64".parse::<Abi>().unwrap(), Abi::Arm64V8a);
        assert_eq!(Abi::Arm64V8a.clang_target(24), "aarch64-linux-android24");
        assert!("mips".parse::<Abi>().is_err());
    }
}
