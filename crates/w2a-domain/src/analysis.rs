//! Score de compatibilité et recommandation de conversion.
//!
//! Le score est une **heuristique explicable**, pas une mesure : on part de 100 et
//! on retire un nombre fixe de points par constat distinct (et non par occurrence,
//! pour ne pas pénaliser un appel répété cent fois plus qu'un appel unique) :
//!
//! | Élément       | Pénalité |
//! |-------------------------------------------|----------|
//! | constat `blocker`    | −25      |
//! | constat `warning`    | −4       |
//! | dépendance `not_portable` (hors cfg win)  | −20      |
//! | dépendance `needs_native_build`    | −5       |
//! | dépendance `replaceable`           | −2       |
//! | binaire PE seul      | plafond 20 |

use crate::model::*;

pub fn compute_compatibility(
    kind: ProjectKind,
    findings: &[Finding],
    deps: &[Dependency],
) -> Compatibility {
    let count = |s: Severity| findings.iter().filter(|f| f.severity == s).count();
    let (blockers, warnings, infos) = (
        count(Severity::Blocker),
        count(Severity::Warning),
        count(Severity::Info),
    );

    let mut score: i32 = 100 - 25 * blockers as i32 - 4 * warnings as i32;
    let mut non_portable = Vec::new();
    for d in deps.iter().filter(|d| !d.windows_only) {
        score -= match d.portability {
            Portability::NotPortable => {
                non_portable.push(d.name.clone());
                20
            }
            Portability::NeedsNativeBuild => 5,
            Portability::Replaceable => 2,
            Portability::Portable | Portability::Unknown => 0,
        };
    }
    if kind == ProjectKind::PeBinary {
        score = score.min(20);
    }
    let score = score.clamp(0, 100) as u8;
    let level = match score {
        80..=100 => CompatLevel::High,
        50..=79 => CompatLevel::Medium,
        _ => CompatLevel::Low,
    };
    let windows_apis = findings
        .iter()
        .filter(|f| f.severity >= Severity::Warning)
        .map(|f| f.symbol.clone())
        .collect();

    Compatibility {
        score,
        level,
        blockers,
        warnings,
        infos,
        windows_apis,
        non_portable_dependencies: non_portable,
    }
}

pub fn recommend(
    kind: ProjectKind,
    compat: &Compatibility,
    findings: &[Finding],
    deps: &[Dependency],
) -> Recommendation {
    let has_cat = |c: Category| findings.iter().any(|f| f.category == c);

    let (method, alternatives) = match kind {
        ProjectKind::C | ProjectKind::Cpp | ProjectKind::Rust | ProjectKind::Go => {
            if compat.score < 35 {
                (Method::Hybrid, vec![Method::Ndk])
            } else {
                (Method::Ndk, vec![Method::Hybrid])
            }
        }
        ProjectKind::Python | ProjectKind::Node => (Method::Runtime, vec![Method::Hybrid]),
        ProjectKind::PeBinary => (Method::Hybrid, vec![]),
    };

    let rendering = if has_cat(Category::Tui) {
        Rendering::Tui
    } else if has_cat(Category::Ansi) || has_cat(Category::ConsoleApi) {
        Rendering::Ansi
    } else {
        Rendering::Raw
    };
    // Proposition GUI uniquement si le code utilise déjà une GUI : on ne devine pas
    // qu'une sortie « se prête » à une GUI sans exécuter le programme.
    let gui_candidate = has_cat(Category::Gui);

    let mut permissions = Vec::new();
    if has_cat(Category::Network) {
        permissions.push("android.permission.INTERNET".to_string());
    }

    let mut steps = Vec::new();
    match method {
        Method::Ndk => {
            steps.push(format!(
                "Cross-compiler le code {} pour aarch64-linux-android (API 24+) avec le NDK.",
                kind.label()
            ));
            if compat.blockers + compat.warnings > 0 {
                steps.push("Appliquer le shim w2a et corriger les constats warning/blocker listés (preuves à l'appui).".into());
            }
            steps.push(
                "Embarquer le binaire dans jniLibs/arm64-v8a (exécutable depuis nativeLibraryDir)."
                    .into(),
            );
        }
        Method::Runtime => {
            steps.push(format!(
                "Embarquer un runtime {} (rootfs Alpine minimal + proot) dans les assets.",
                kind.label()
            ));
            steps.push(
                "Installer les dépendances dans le rootfs au build, pas sur l'appareil.".into(),
            );
            if compat.blockers + compat.warnings > 0 {
                steps.push(
                    "Adapter les modules spécifiques à Windows listés dans le rapport.".into(),
                );
            }
        }
        Method::Hybrid => {
            steps.push(
                "Sans code source : `w2a reconstruct init`, puis capturer des cas de référence sur le binaire d'origine."
                    .into(),
            );
            steps.push("Décompiler avec REA (Ghidra, IDA ou Kuna), reconstruire en C portable et valider par `w2a reconstruct compare` jusqu'à zéro écart.".into());
        }
    }
    steps.push(format!("Générer l'application Android (terminal, rendu {}), la signer et la vérifier sur émulateur.", rendering.as_str()));

    let mut risks: Vec<String> = findings
        .iter()
        .filter(|f| f.severity == Severity::Blocker)
        .map(|f| format!("{} : {}", f.symbol, f.description))
        .collect();
    for d in deps
        .iter()
        .filter(|d| !d.windows_only && d.portability == Portability::NotPortable)
    {
        risks.push(format!("Dépendance non portable : {}", d.name));
    }
    if kind == ProjectKind::PeBinary {
        risks.push(
            "Sans code source, le comportement ne peut être reproduit qu'approximativement.".into(),
        );
    }

    let effort = match compat.level {
        CompatLevel::High => Effort::Low,
        CompatLevel::Medium => Effort::Medium,
        CompatLevel::Low => Effort::High,
    };

    Recommendation {
        method,
        alternatives,
        rendering,
        gui_candidate,
        permissions,
        steps,
        risks,
        effort,
    }
}
