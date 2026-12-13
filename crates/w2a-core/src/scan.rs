//! Analyse des fichiers sources avec la table de [`crate::rules::RULES`].

use crate::model::{Evidence, Finding};
use crate::rules::{Lang, LineCtx, Rule, RULES};
use crate::walk::FileEntry;
use std::collections::BTreeMap;

const SNIPPET_MAX_CHARS: usize = 160;

#[derive(Debug, Clone)]
pub struct EntryPoint {
    pub lang: Lang,
    pub evidence: Evidence,
}

#[derive(Debug, Default)]
pub struct ScanOutput {
    pub findings: Vec<Finding>,
    pub entry_points: Vec<EntryPoint>,
    pub files_analyzed: usize,
    pub skipped_too_large: Vec<String>,
    pub skipped_binary: Vec<String>,
    pub read_errors: Vec<String>,
}

pub fn snippet(line: &str) -> String {
    let t = line.trim();
    if t.chars().count() <= SNIPPET_MAX_CHARS {
        t.to_string()
    } else {
        let mut s: String = t.chars().take(SNIPPET_MAX_CHARS - 1).collect();
        s.push('…');
        s
    }
}

fn is_comment(lang: Lang, trimmed: &str) -> bool {
    match lang {
        Lang::Python => trimmed.starts_with('#'),
        _ => trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*'),
    }
}

pub fn scan(files: &[FileEntry], max_file_bytes: u64, max_evidence_per_rule: usize) -> ScanOutput {
    let mut out = ScanOutput::default();
    let mut agg: BTreeMap<&'static str, Finding> = BTreeMap::new();

    for f in files {
        let Some(lang) = f
            .extension_lower()
            .as_deref()
            .and_then(Lang::from_extension)
        else {
            continue;
        };
        if f.size > max_file_bytes {
            out.skipped_too_large.push(f.rel.clone());
            continue;
        }
        let bytes = match std::fs::read(&f.abs) {
            Ok(b) => b,
            Err(e) => {
                out.read_errors.push(format!("{}: {e}", f.rel));
                continue;
            }
        };
        if bytes.iter().take(8192).any(|&b| b == 0) {
            out.skipped_binary.push(f.rel.clone());
            continue;
        }
        out.files_analyzed += 1;
        let text = String::from_utf8_lossy(&bytes);
        let rules: Vec<&Rule> = RULES.iter().filter(|r| r.langs.contains(&lang)).collect();
        let mut go_package_main = false;

        for (idx, line) in text.lines().enumerate() {
            let line_no = idx + 1;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let comment = is_comment(lang, trimmed);
            let ctx = LineCtx::new(line, lang);

            for rule in &rules {
                if comment && !rule.in_comments {
                    continue;
                }
                if !rule.pattern.matches(&ctx) {
                    continue;
                }
                let finding = agg.entry(rule.id).or_insert_with(|| Finding {
                    rule_id: rule.id.to_string(),
                    category: rule.category,
                    severity: rule.severity,
                    symbol: rule.symbol.to_string(),
                    description: rule.description.to_string(),
                    android_mapping: rule.android_mapping.map(str::to_string),
                    occurrences: 0,
                    evidence: Vec::new(),
                });
                finding.occurrences += 1;
                if finding.evidence.len() < max_evidence_per_rule {
                    finding.evidence.push(Evidence {
                        file: f.rel.clone(),
                        line: line_no,
                        snippet: snippet(line),
                    });
                }
            }

            if !comment {
                if lang == Lang::Go && trimmed == "package main" {
                    go_package_main = true;
                }
                if is_entry_point(lang, trimmed, line_no, go_package_main) {
                    out.entry_points.push(EntryPoint {
                        lang,
                        evidence: Evidence {
                            file: f.rel.clone(),
                            line: line_no,
                            snippet: snippet(line),
                        },
                    });
                }
            }
        }
    }

    out.findings = agg.into_values().collect();
    // Les plus graves d'abord, puis ordre stable par identifiant.
    out.findings.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.rule_id.cmp(&b.rule_id))
    });
    out
}

fn is_entry_point(lang: Lang, t: &str, line_no: usize, go_package_main: bool) -> bool {
    match lang {
        Lang::CFamily => {
            !t.ends_with(';')
                && (t.starts_with("int ")
                    || t.starts_with("void ")
                    || t.starts_with("INT ")
                    || t.starts_with("int\t"))
                && ["main", "wmain", "_tmain", "WinMain", "wWinMain"]
                    .iter()
                    .any(|m| t.contains(&format!("{m}(")) || t.contains(&format!("{m} (")))
        }
        Lang::Rust => {
            t.starts_with("fn main(")
                || t.starts_with("pub fn main(")
                || t.starts_with("async fn main(")
        }
        Lang::Go => go_package_main && t.starts_with("func main()"),
        Lang::Python => t.starts_with("if __name__") && t.contains("__main__"),
        Lang::JavaScript => line_no == 1 && t.starts_with("#!") && t.contains("node"),
    }
}
