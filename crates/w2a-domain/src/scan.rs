//! Analyse d'un texte source avec la table [`crate::rules::RULES`]. Pur : le texte est
//! fourni par l'appelant, qui décide aussi des fichiers à lire et des limites de taille.

use crate::model::{Evidence, Finding};
use crate::rules::{Lang, LineCtx, Rule, RULES};
use std::collections::BTreeMap;

const SNIPPET_MAX_CHARS: usize = 160;

#[derive(Debug, Clone)]
pub struct EntryPoint {
    pub lang: Lang,
    pub evidence: Evidence,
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

/// Vrai si le contenu ressemble à un binaire (octet nul dans les 8 premiers Kio).
pub fn looks_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8192).any(|&b| b == 0)
}

/// Accumulateur : on lui passe les fichiers un par un, il agrège les constats par règle.
#[derive(Debug)]
pub struct Scanner {
    max_evidence_per_rule: usize,
    agg: BTreeMap<&'static str, Finding>,
    entry_points: Vec<EntryPoint>,
    files_analyzed: usize,
}

impl Scanner {
    pub fn new(max_evidence_per_rule: usize) -> Self {
        Scanner {
            max_evidence_per_rule,
            agg: BTreeMap::new(),
            entry_points: Vec::new(),
            files_analyzed: 0,
        }
    }

    pub fn files_analyzed(&self) -> usize {
        self.files_analyzed
    }

    pub fn scan_text(&mut self, rel: &str, lang: Lang, text: &str) {
        self.files_analyzed += 1;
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
                if (comment && !rule.in_comments) || !rule.pattern.matches(&ctx) {
                    continue;
                }
                let finding = self.agg.entry(rule.id).or_insert_with(|| Finding {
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
                if finding.evidence.len() < self.max_evidence_per_rule {
                    finding.evidence.push(Evidence {
                        file: rel.to_string(),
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
                    self.entry_points.push(EntryPoint {
                        lang,
                        evidence: Evidence {
                            file: rel.to_string(),
                            line: line_no,
                            snippet: snippet(line),
                        },
                    });
                }
            }
        }
    }

    /// Constats triés : les plus graves d'abord, puis par identifiant (ordre stable).
    pub fn finish(self) -> (Vec<Finding>, Vec<EntryPoint>) {
        let mut findings: Vec<Finding> = self.agg.into_values().collect();
        findings.sort_by(|a, b| {
            b.severity
                .cmp(&a.severity)
                .then_with(|| a.rule_id.cmp(&b.rule_id))
        });
        (findings, self.entry_points)
    }
}

fn is_comment(lang: Lang, trimmed: &str) -> bool {
    match lang {
        Lang::Python => trimmed.starts_with('#'),
        _ => trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*'),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planted_sleep_is_found_on_its_line() {
        let mut s = Scanner::new(5);
        s.scan_text(
            "main.c",
            Lang::CFamily,
            "#include <stdio.h>\nint main(void) {\n    Sleep(10);\n}\n",
        );
        let (f, eps) = s.finish();
        let sleep = f
            .iter()
            .find(|f| f.rule_id == "c.win32.sleep")
            .expect("Sleep détecté");
        assert_eq!(sleep.evidence[0].line, 3);
        assert_eq!(eps.len(), 1);
    }

    #[test]
    fn commented_call_is_ignored() {
        let mut s = Scanner::new(5);
        s.scan_text("main.c", Lang::CFamily, "// Sleep(10);\n");
        assert!(s.finish().0.is_empty());
    }
}
