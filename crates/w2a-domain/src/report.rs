//! Rendu Markdown (lisible) du rapport d'inspection. Le JSON est la source de vérité ;
//! le Markdown n'en est qu'une vue.

use crate::model::*;
use std::fmt::Write;

fn status_label(s: Status) -> &'static str {
    match s {
        Status::Success => "success",
        Status::Partial => "partial",
        Status::Failure => "failure",
    }
}

fn severity_label(s: Severity) -> &'static str {
    match s {
        Severity::Blocker => "🔴 blocker",
        Severity::Warning => "🟠 warning",
        Severity::Info => "🔵 info",
    }
}

fn portability_label(p: Portability) -> &'static str {
    match p {
        Portability::Portable => "portable",
        Portability::Replaceable => "remplaçable",
        Portability::NeedsNativeBuild => "build natif requis",
        Portability::NotPortable => "non portable",
        Portability::Unknown => "non vérifiée",
    }
}

/// Échappe le caractère `|` pour ne pas casser les tableaux Markdown.
fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn loc(e: &Evidence) -> String {
    if e.line == 0 {
        format!("`{}`", e.file)
    } else {
        format!("`{}:{}`", e.file, e.line)
    }
}

pub fn to_markdown(r: &InspectionReport) -> String {
    let m = &r.metadata;
    let c = &r.compatibility;
    let rec = &r.recommendation;
    let mut s = String::new();

    let _ = writeln!(s, "# Rapport d'inspection w2a — {}\n", m.project_name);
    let _ = writeln!(s, "- **Statut** : `{}`", status_label(r.status));
    let _ = writeln!(
        s,
        "- **Type** : {} (`{}`){}",
        m.primary_kind.label(),
        m.primary_kind,
        if m.forced_kind {
            " — imposé par l'utilisateur"
        } else {
            ""
        }
    );
    if let Some(bs) = &m.build_system {
        let _ = writeln!(s, "- **Build** : {bs}");
    }
    let _ = writeln!(
        s,
        "- **Fichiers** : {} au total, {} analysés, {} ignorés — {} ms",
        m.files_total, m.files_analyzed, m.files_skipped, m.analysis_ms
    );
    let _ = writeln!(
        s,
        "- **Outil** : {} {} (schéma {})\n",
        r.tool.name, r.tool.version, r.schema_version
    );

    let _ = writeln!(s, "## Compatibilité\n");
    let _ = writeln!(
        s,
        "**Score : {}/100** ({:?}) — {} blocker(s), {} warning(s), {} info(s)\n",
        c.score, c.level, c.blockers, c.warnings, c.infos
    );
    if !c.non_portable_dependencies.is_empty() {
        let _ = writeln!(
            s,
            "Dépendances non portables : {}\n",
            c.non_portable_dependencies.join(", ")
        );
    }

    let _ = writeln!(s, "## Recommandation\n");
    let alts: Vec<_> = rec
        .alternatives
        .iter()
        .map(|a| format!("`{}`", a.as_str()))
        .collect();
    let _ = writeln!(
        s,
        "- **Méthode** : `{}`{}",
        rec.method.as_str(),
        if alts.is_empty() {
            String::new()
        } else {
            format!(" (alternatives : {})", alts.join(", "))
        }
    );
    let _ = writeln!(s, "- **Rendu** : `{}`", rec.rendering.as_str());
    if rec.gui_candidate {
        let _ = writeln!(s, "- **GUI** : le programme utilise une interface graphique ; le rendu `gui` peut être proposé (jamais imposé).");
    }
    let _ = writeln!(
        s,
        "- **Permissions** : {}",
        if rec.permissions.is_empty() {
            "aucune".to_string()
        } else {
            rec.permissions.join(", ")
        }
    );
    let _ = writeln!(s, "- **Effort estimé** : {:?}\n", rec.effort);
    let _ = writeln!(s, "Étapes :\n");
    for (i, st) in rec.steps.iter().enumerate() {
        let _ = writeln!(s, "{}. {}", i + 1, st);
    }
    if !rec.risks.is_empty() {
        let _ = writeln!(s, "\nRisques :\n");
        for rk in &rec.risks {
            let _ = writeln!(s, "- {rk}");
        }
    }
    let _ = writeln!(
        s,
        "\n> Rien n'est converti tant que le plan n'est pas validé (`w2a plan`).\n"
    );

    if !r.targets.is_empty() {
        let _ = writeln!(s, "## Cibles\n");
        for t in &r.targets {
            let _ = writeln!(s, "- `{}` ({}) — {}", t.name, t.kind, loc(&t.entry));
        }
        let _ = writeln!(s);
    }

    let _ = writeln!(s, "## Constats\n");
    if r.findings.is_empty() {
        let _ = writeln!(
            s,
            "Aucune API ou construction spécifique à Windows détectée.\n"
        );
    }
    for f in &r.findings {
        let _ = writeln!(
            s,
            "### {} — `{}` ({})\n",
            severity_label(f.severity),
            f.symbol,
            f.rule_id
        );
        let _ = writeln!(s, "{}", f.description);
        if let Some(map) = &f.android_mapping {
            let _ = writeln!(s, "\n**Équivalent Android** : {map}");
        }
        let _ = writeln!(s, "\nPreuves ({} occurrence(s)) :\n", f.occurrences);
        for e in &f.evidence {
            let _ = writeln!(s, "- {} : `{}`", loc(e), e.snippet.replace('`', "'"));
        }
        if f.occurrences > f.evidence.len() {
            let _ = writeln!(
                s,
                "- … {} autre(s) non listée(s)",
                f.occurrences - f.evidence.len()
            );
        }
        let _ = writeln!(s);
    }

    if !r.dependencies.is_empty() {
        let _ = writeln!(s, "## Dépendances\n");
        let _ = writeln!(
            s,
            "| Nom | Version | Écosystème | Portabilité | Note | Déclarée dans |"
        );
        let _ = writeln!(s, "|---|---|---|---|---|---|");
        for d in &r.dependencies {
            let note = match (&d.note, d.windows_only) {
                (Some(n), _) => n.clone(),
                (None, true) => "Windows uniquement".into(),
                (None, false) => String::new(),
            };
            let _ = writeln!(
                s,
                "| {} | {} | {} | {} | {} | {} |",
                cell(&d.name),
                cell(d.version.as_deref().unwrap_or("—")),
                d.ecosystem,
                portability_label(d.portability),
                cell(&note),
                loc(&d.declared_in)
            );
        }
        let _ = writeln!(s);
    }

    let _ = writeln!(s, "## Détection du type\n");
    for d in &m.detected_kinds {
        let ev: Vec<_> = d
            .evidence
            .iter()
            .map(|e| format!("{} ({})", loc(e), e.snippet))
            .collect();
        let _ = writeln!(
            s,
            "- `{}` — confiance {} : {}",
            d.kind,
            d.confidence,
            ev.join(" ; ")
        );
    }

    let _ = writeln!(s, "\n## Limites\n");
    for l in &r.limits {
        let _ = writeln!(s, "- {l}");
    }
    s
}
