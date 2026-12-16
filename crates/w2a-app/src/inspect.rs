//! Cas d'usage « inspecter » : lecture seule, produit le rapport et l'empreinte.

use crate::ports::SourceTree;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use w2a_domain::analysis::{compute_compatibility, recommend};
use w2a_domain::deps::{self, MAX_MANIFEST_BYTES};
use w2a_domain::fingerprint::Fingerprinter;
use w2a_domain::rules::Lang;
use w2a_domain::scan::{looks_binary, Scanner};
use w2a_domain::*;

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

/// Rapport + empreinte des sources au même instant.
#[derive(Debug, Clone)]
pub struct Inspection {
    pub report: InspectionReport,
    pub fingerprint: String,
}

/// Empreinte seule (vérification avant/après build), sans analyse.
pub fn fingerprint(tree: &dyn SourceTree, max_file_bytes: u64) -> String {
    let mut fp = Fingerprinter::new();
    for f in &tree.listing().files {
        let content = tree.read(&f.rel, max_file_bytes).ok().flatten();
        fp.add(&f.rel, f.size, content.as_deref());
    }
    fp.finish()
}

pub fn inspect(tree: &dyn SourceTree, opts: &InspectOptions) -> Result<Inspection> {
    let started = Instant::now();
    let listing = tree.listing();
    let files = &listing.files;
    let root = tree.root();

    let confirmed_pe: Vec<String> = detect::pe_candidates(files)
        .into_iter()
        .filter(|f| tree.is_pe(&f.rel))
        .map(|f| f.rel.clone())
        .collect();
    let detected = detect::detect(files, &confirmed_pe);
    let primary = match opts.force_kind {
        Some(k) => k,
        None => detected
            .first()
            .map(|d| d.kind)
            .ok_or_else(|| W2aError::UnknownProjectType(root.to_path_buf()))?,
    };

    let manifest = deps::parse_manifests(
        files,
        &mut |f| match tree.read(&f.rel, MAX_MANIFEST_BYTES) {
            Ok(Some(b)) => Ok(String::from_utf8_lossy(&b).into_owned()),
            Ok(None) => Err("manifeste trop volumineux, ignoré".to_string()),
            Err(e) => Err(e.to_string()),
        },
    );

    // Une seule lecture par fichier : empreinte + analyse.
    let mut scanner = Scanner::new(opts.max_evidence_per_rule);
    let mut fp = Fingerprinter::new();
    let (mut too_large, mut binary, mut read_errors) = (Vec::new(), Vec::new(), Vec::new());
    for f in files {
        let lang = f
            .extension_lower()
            .as_deref()
            .and_then(Lang::from_extension);
        let content = match tree.read(&f.rel, opts.max_file_bytes) {
            Ok(c) => c,
            Err(e) => {
                read_errors.push(format!("{}: {e}", f.rel));
                None
            }
        };
        fp.add(&f.rel, f.size, content.as_deref());
        let Some(lang) = lang else { continue };
        match content {
            None if f.size > opts.max_file_bytes => too_large.push(f.rel.clone()),
            None => {}
            Some(bytes) if looks_binary(&bytes) => binary.push(f.rel.clone()),
            Some(bytes) => scanner.scan_text(&f.rel, lang, &String::from_utf8_lossy(&bytes)),
        }
    }
    let files_analyzed = scanner.files_analyzed();
    let (findings, entry_points) = scanner.finish();

    // Cibles : manifestes d'abord ; à défaut, points d'entrée trouvés dans le code.
    let mut targets = manifest.targets.clone();
    for t in &mut targets {
        if matches!(primary, ProjectKind::C | ProjectKind::Cpp) && t.kind == ProjectKind::C {
            t.kind = primary;
        }
    }
    let root_name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".into());
    if targets.is_empty() {
        let fallback = manifest
            .project_name
            .clone()
            .unwrap_or_else(|| root_name.clone());
        for ep in &entry_points {
            let file = &ep.evidence.file;
            let stem = file.rsplit('/').next().unwrap_or(file);
            let stem = stem.rsplit_once('.').map(|(s, _)| s).unwrap_or(stem);
            let name = match primary {
                ProjectKind::Go => match file.rsplit_once('/') {
                    Some((dir, _)) => dir.rsplit('/').next().unwrap_or(dir).to_string(),
                    None => fallback.clone(),
                },
                ProjectKind::Python => stem.to_string(),
                _ if entry_points.len() == 1 => fallback.clone(),
                _ => stem.to_string(),
            };
            targets.push(Target {
                name,
                kind: primary,
                entry: ep.evidence.clone(),
            });
        }
    }

    let compatibility = compute_compatibility(primary, &findings, &manifest.dependencies);
    let recommendation = recommend(primary, &compatibility, &findings, &manifest.dependencies);

    let mut limits = vec![
 "Analyse lexicale ligne par ligne : faux positifs possibles (code mort, commentaires de bloc, macros) \
  et faux négatifs (appels construits dynamiquement, réflexion)."
     .to_string(),
 "Le score de compatibilité est une heuristique explicable (voir docs/ARCHITECTURE.md), pas une garantie."
     .to_string(),
 "Aucune exécution du programme n'a lieu pendant l'inspection.".to_string(),
    ];
    if listing.truncated {
        limits.push(format!("Parcours tronqué à {} fichiers.", opts.max_files));
    }
    if !too_large.is_empty() {
        limits.push(format!(
     "{} fichier(s) source ignoré(s) car > {} octets (empreinte sur chemin + taille seulement) : {}",
     too_large.len(),
     opts.max_file_bytes,
     too_large.join(", ")
 ));
    }
    if !binary.is_empty() {
        limits.push(format!(
            "Fichier(s) binaire(s) ignoré(s) : {}",
            binary.join(", ")
        ));
    }
    for e in listing
        .errors
        .iter()
        .chain(&read_errors)
        .chain(&manifest.errors)
    {
        limits.push(format!("Erreur de lecture : {e}"));
    }
    if !listing.skipped_dirs.is_empty() {
        limits.push(format!(
            "Dossiers exclus (build, dépendances, VCS) : {}",
            listing.skipped_dirs.join(", ")
        ));
    }
    if primary == ProjectKind::PeBinary {
        limits.push(
     "Binaire PE : seule la signature est vérifiée ici. Pour le porter sans code source : `w2a reconstruct status` puis `w2a reconstruct init` (REA + tests différentiels)."
  .into(),
 );
    }
    if let (Some(forced), Some(best)) = (opts.force_kind, detected.first()) {
        if forced != best.kind {
            limits.push(format!(
                "Type imposé ({}) différent du type détecté ({}, confiance {}).",
                forced, best.kind, best.confidence
            ));
        }
    }

    let partial = listing.truncated
        || !too_large.is_empty()
        || !listing.errors.is_empty()
        || !read_errors.is_empty()
        || !manifest.errors.is_empty();
    let files_skipped = too_large.len() + binary.len() + read_errors.len();

    let report = InspectionReport {
        schema_version: REPORT_SCHEMA_VERSION.to_string(),
        tool: tool_info(),
        status: if partial {
            Status::Partial
        } else {
            Status::Success
        },
        metadata: Metadata {
            project_name: manifest.project_name.clone().unwrap_or(root_name),
            root: root.display().to_string(),
            primary_kind: primary,
            forced_kind: opts.force_kind.is_some(),
            detected_kinds: detected,
            build_system: detect::build_system(files),
            files_total: files.len(),
            files_analyzed,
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
        findings,
        recommendation,
        limits,
    };
    Ok(Inspection {
        report,
        fingerprint: fp.finish(),
    })
}
