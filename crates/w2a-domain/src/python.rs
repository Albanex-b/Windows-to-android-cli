//! Méthode runtime Python : point d'entrée de l'application.
//!
//! Le domaine décide **quoi** lancer à partir de la cible détectée par l'inspection ;
//! l'infrastructure se contente d'écrire le fichier généré (`__w2a_main__.py`) dans
//! les assets de l'APK. Rien ici n'accède au disque.
//!
//! Formes reconnues :
//! - `[project.scripts]` / `[tool.poetry.scripts]` : `nom = "paquet.module:fonction"` ;
//! - script avec `if __name__ == "__main__":` : exécuté comme `python script.py`.
//!
//! Le code généré n'interpole que des identifiants Python validés et des chaînes
//! échappées : un `pyproject.toml` hostile ne peut pas injecter de code.

use crate::error::{Result, W2aError};
use crate::model::Target;

/// Ce que l'application exécute au lancement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PyEntry {
    /// `module:attribut` (l'attribut peut être pointé : `cli:App.run`).
    Callable { module: String, attr: String },
    /// Module seul : `python -m module`.
    Module(String),
    /// Script relatif à la racine du projet : `python script.py`.
    Script(String),
}

/// Déduit le point d'entrée d'une cible Python.
pub fn entry_for(target: &Target) -> Result<PyEntry> {
    let file = target.entry.file.replace('\\', "/");
    let is_manifest = file.ends_with("pyproject.toml") || file.ends_with("setup.cfg");
    if !is_manifest {
        if !file.ends_with(".py") || file.split('/').any(|c| c == ".." || c.is_empty()) {
            return Err(W2aError::InvalidPlan(format!(
                "point d'entrée Python inattendu : {file}"
            )));
        }
        return Ok(PyEntry::Script(file));
    }
    let spec = target
        .entry
        .snippet
        .split_once('=')
        .map(|(_, v)| v.trim().trim_matches(|c| c == '"' || c == '\'').trim())
        .unwrap_or_default();
    let (module, attr) = match spec.split_once(':') {
        Some((m, a)) => (m.trim(), Some(a.trim())),
        None => (spec, None),
    };
    // `fonction [extra]` (extras setuptools) : on ignore la partie entre crochets.
    let attr = attr.map(|a| a.split('[').next().unwrap_or("").trim());
    if !is_dotted_identifier(module) || attr.is_some_and(|a| !is_dotted_identifier(a)) {
        return Err(W2aError::InvalidPlan(format!(
            "script Python « {} » : référence « {spec} » non reconnue (attendu module:fonction)",
            target.name
        )));
    }
    Ok(match attr {
        Some(a) => PyEntry::Callable {
            module: module.into(),
            attr: a.into(),
        },
        None => PyEntry::Module(module.into()),
    })
}

/// `a.b_c.D` : segments d'identifiants ASCII séparés par des points.
pub fn is_dotted_identifier(s: &str) -> bool {
    !s.is_empty()
        && s.split('.').all(|seg| {
            let mut chars = seg.chars();
            matches!(chars.next(), Some(c) if c == '_' || c.is_ascii_alphabetic())
                && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
        })
}

/// Littéral de chaîne Python (guillemets doubles, échappements ASCII).
pub fn py_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32))
            }
            c if (c as u32) > 0x7f => {
                let cp = c as u32;
                if cp <= 0xffff {
                    out.push_str(&format!("\\u{cp:04x}"));
                } else {
                    out.push_str(&format!("\\U{cp:08x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Contenu de `app/__w2a_main__.py`, lancé par l'interpréteur embarqué.
///
/// - `src/` (disposition « src layout ») passe devant la racine dans `sys.path` ;
/// - le dossier courant est `$HOME` (seul dossier persistant et inscriptible) ;
/// - `sys.argv[0]` vaut le nom de la cible, comme un script installé par pip.
pub fn bootstrap(entry: &PyEntry, program_name: &str) -> String {
    // Une ligne par élément, indentation écrite en clair : le code Python généré
    // ne dépend pas de la mise en forme du source Rust.
    let mut lines: Vec<String> = [
        "# Généré par w2a : point d'entrée de l'application Android. Ne pas modifier.",
        "import os",
        "import sys",
        "",
        "_app = os.path.dirname(os.path.abspath(__file__))",
        "for _p in (_app, os.path.join(_app, \"src\")):",
        "    if os.path.isdir(_p):",
        "        if _p in sys.path:",
        "            sys.path.remove(_p)",
        "        sys.path.insert(0, _p)",
        "_home = os.environ.get(\"HOME\")",
        "if _home and os.path.isdir(_home):",
        "    os.chdir(_home)",
    ]
    .iter()
    .map(|l| l.to_string())
    .collect();
    lines.push(format!("sys.argv[0] = {}", py_string(program_name)));
    lines.push(String::new());
    match entry {
        PyEntry::Callable { module, attr } => {
            lines.push("import importlib".into());
            lines.push(format!(
                "_obj = importlib.import_module({})",
                py_string(module)
            ));
            lines.push(format!("for _name in {}.split(\".\"):", py_string(attr)));
            lines.push("    _obj = getattr(_obj, _name)".into());
            lines.push("sys.exit(_obj())".into());
        }
        PyEntry::Module(module) => {
            lines.push("import runpy".into());
            lines.push(format!(
                "runpy.run_module({}, run_name=\"__main__\", alter_sys=True)",
                py_string(module)
            ));
        }
        PyEntry::Script(rel) => {
            lines.push("import runpy".into());
            lines.push(format!(
                "_script = os.path.join(_app, *{}.split(\"/\"))",
                py_string(rel)
            ));
            lines.push("sys.path.insert(0, os.path.dirname(_script))".into());
            lines.push("runpy.run_path(_script, run_name=\"__main__\")".into());
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Evidence, ProjectKind};

    fn target(file: &str, snippet: &str) -> Target {
        Target {
            name: "outil".into(),
            kind: ProjectKind::Python,
            entry: Evidence {
                file: file.into(),
                line: 1,
                snippet: snippet.into(),
            },
        }
    }

    #[test]
    fn project_scripts_become_callables() {
        let e = entry_for(&target(
            "pyproject.toml",
            "fuck-data-brokers = \"fuck_data_brokers.cli:main\"",
        ))
        .unwrap();
        assert_eq!(
            e,
            PyEntry::Callable {
                module: "fuck_data_brokers.cli".into(),
                attr: "main".into()
            }
        );
        let b = bootstrap(&e, "fuck-data-brokers");
        assert!(b.contains("importlib.import_module(\"fuck_data_brokers.cli\")"));
        assert!(b.contains("sys.argv[0] = \"fuck-data-brokers\""));
    }

    #[test]
    fn main_guard_scripts_are_run_as_paths() {
        let e = entry_for(&target("tools/main.py", "if __name__ == \"__main__\":")).unwrap();
        assert_eq!(e, PyEntry::Script("tools/main.py".into()));
        assert!(bootstrap(&e, "main").contains("runpy.run_path"));
    }

    #[test]
    fn hostile_references_are_rejected() {
        for bad in [
            "x = \"os; import shutil:main\"",
            "x = \"a:b)(\"",
            "x = \"\"",
            "x = \"1abc:main\"",
        ] {
            assert_eq!(
                entry_for(&target("pyproject.toml", bad))
                    .unwrap_err()
                    .code(),
                "INVALID_PLAN",
                "{bad}"
            );
        }
        assert!(entry_for(&target("../evil.py", "")).is_err());
    }

    #[test]
    fn bootstrap_indentation_is_valid_python() {
        for e in [
            PyEntry::Callable {
                module: "a.b".into(),
                attr: "main".into(),
            },
            PyEntry::Module("a".into()),
            PyEntry::Script("x/y.py".into()),
        ] {
            let b = bootstrap(&e, "p");
            for line in b.lines() {
                let ind = line.len() - line.trim_start().len();
                assert!(ind % 4 == 0 && !line.starts_with('\t'), "{line:?}\n{b}");
            }
            let want = format!("\n{}sys.path.remove(_p)\n", " ".repeat(12));
            assert!(b.contains(&want), "{b}");
        }
    }

    #[test]
    fn strings_are_escaped() {
        assert_eq!(py_string("a\"b\\c\né"), "\"a\\\"b\\\\c\\n\\u00e9\"");
    }
}
