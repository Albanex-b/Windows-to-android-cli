//! Phase 1 : inspection. Lecture seule — aucune écriture sur disque.

use crate::analysis::{compute_compatibility, recommend};
use crate::error::{Result, W2aError};
use crate::model::*;
use crate::{deps, detect, paths, scan, walk};
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct InspectOptions {
    /// Type imposé par l'utilisateur ; sinon détection automatique.
    pub force_kind: Option<ProjectKind>,
    pub max_files: usize,
    pub max_file_bytes: u64,
    pub max_evidence_per_rule: usize,
}

impl Default for InspectOptions {
    fn default() -> Self {
        InspectOptions {
            force_kind: None,
            max_files: 20_000,
            max_file_bytes: 2 * 1024 * 1024,
            max_evidence_per_rule: 20,
        }
    }
}

pub fn inspect(input: &Path, opts: &InspectOptions) -> Result<InspectionReport> {
    let started = Instant::now();
    let input = paths::canonicalize_existing(input)?;

    let (root, walked) = if input.is_file() {
        let root = input
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| input.clone());
        (root, walk::single_file(&input))
    } else {
        (input.clone(), walk::walk(&input, opts.max_files))
    };

    let detected = detect::detect(&walked.files);
    let primary = match opts.force_kind {
        Some(k) => k,
        None => detected
            .first()
            .map(|d| d.kind)
            .ok_or_else(|| W2aError::UnknownProjectType(input.clone()))?,
    };

    let manifest = deps::parse_manifests(&walked.files);
    let scanned = scan::scan(
        &walked.files,
        opts.max_file_bytes,
        opts.max_evidence_per_rule,
    );

    // Cibles : manifestes d'abord ; à défaut, points d'entrée trouvés dans le code.
    let mut targets = manifest.targets.clone();
    for t in &mut targets {
        if matches!(primary, ProjectKind::C | ProjectKind::Cpp) && t.kind == ProjectKind::C {
            t.kind = primary;
        }
    }
    if targets.is_empty() {
        let fallback_name = manifest
            .project_name
            .clone()
            .unwrap_or_else(|| dir_name(&root));
        for ep in &scanned.entry_points {
            let stem = ep
                .evidence
                .file
                .rsplit('/')
                .next()
                .unwrap_or(&ep.evidence.file);
            let stem = stem.rsplit_once('.').map(|(s, _)| s).unwrap_or(stem);
            let name = match primary {
                ProjectKind::Go => match ep.evidence.file.rsplit_once('/') {
                    Some((dir, _)) => dir.rsplit('/').next().unwrap_or(dir).to_string(),
                    None => fallback_name.clone(),
                },
                ProjectKind::Python => stem.to_string(),
                _ if scanned.entry_points.len() == 1 => fallback_name.clone(),
                _ => stem.to_string(),
            };
            targets.push(Target {
                name,
                kind: primary,
                entry: ep.evidence.clone(),
            });
        }
    }

    let compatibility = compute_compatibility(primary, &scanned.findings, &manifest.dependencies);
    let recommendation = recommend(
        primary,
        &compatibility,
        &scanned.findings,
        &manifest.dependencies,
    );

    // Limites : toujours déclarées, comme le reste des preuves.
    let mut limits = vec![
        "Analyse lexicale ligne par ligne : faux positifs possibles (code mort, commentaires de bloc, macros) \
  et faux négatifs (appels construits dynamiquement, réflexion)."
     .to_string(),
        "Le score de compatibilité est une heuristique explicable (voir docs/ARCHITECTURE.md), pas une garantie."
     .to_string(),
        "Aucune exécution du programme n'a lieu pendant l'inspection.".to_string(),
    ];
    if walked.truncated {
        limits.push(format!("Parcours tronqué à {} fichiers.", opts.max_files));
    }
    if !scanned.skipped_too_large.is_empty() {
        limits.push(format!(
            "{} fichier(s) source ignoré(s) car > {} octets : {}",
            scanned.skipped_too_large.len(),
            opts.max_file_bytes,
            scanned.skipped_too_large.join(", ")
        ));
    }
    if !scanned.skipped_binary.is_empty() {
        limits.push(format!(
            "Fichier(s) binaire(s) ignoré(s) : {}",
            scanned.skipped_binary.join(", ")
        ));
    }
    for e in walked
        .errors
        .iter()
        .chain(&scanned.read_errors)
        .chain(&manifest.errors)
    {
        limits.push(format!("Erreur de lecture : {e}"));
    }
    if !walked.skipped_dirs.is_empty() {
        limits.push(format!(
            "Dossiers exclus (build, dépendances, VCS) : {}",
            walked.skipped_dirs.join(", ")
        ));
    }
    if primary == ProjectKind::PeBinary {
        limits.push("Binaire PE : seule la signature est vérifiée pour l'instant ; l'analyse des imports arrive en phase 2.".into());
    }
    if let (Some(forced), Some(best)) = (opts.force_kind, detected.first()) {
        if forced != best.kind {
            limits.push(format!(
                "Type imposé ({}) différent du type détecté ({}, confiance {}).",
                forced, best.kind, best.confidence
            ));
        }
    }

    let partial = walked.truncated
        || !scanned.skipped_too_large.is_empty()
        || !walked.errors.is_empty()
        || !scanned.read_errors.is_empty()
        || !manifest.errors.is_empty();

    let files_skipped =
        scanned.skipped_too_large.len() + scanned.skipped_binary.len() + scanned.read_errors.len();

    Ok(InspectionReport {
        schema_version: REPORT_SCHEMA_VERSION.to_string(),
        tool: ToolInfo {
            name: crate::TOOL_NAME.into(),
            version: crate::TOOL_VERSION.into(),
        },
        status: if partial {
            Status::Partial
        } else {
            Status::Success
        },
        metadata: Metadata {
            project_name: manifest
                .project_name
                .clone()
                .unwrap_or_else(|| dir_name(&root)),
            root: root.display().to_string(),
            primary_kind: primary,
            forced_kind: opts.force_kind.is_some(),
            detected_kinds: detected,
            build_system: detect::build_system(&walked.files),
            files_total: walked.files.len(),
            files_analyzed: scanned.files_analyzed,
            files_skipped,
            analysis_ms: started.elapsed().as_millis() as u64,
            generated_at_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        },
        targets,
        dependencies: manifest.dependencies,
        compatibility,
        findings: scanned.findings,
        recommendation,
        limits,
    })
}

fn dir_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".into())
}
