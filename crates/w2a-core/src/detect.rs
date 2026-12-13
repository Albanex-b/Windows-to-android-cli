//! Détection automatique du type de projet.
//!
//! Heuristique par marqueurs, avec une confiance explicite :
//! - manifeste de build à la racine (Cargo.toml, go.mod…) : 90–95 ;
//! - sources seules sans manifeste : 40–60 ;
//! - binaire PE : 80 s'il est seul, 30 s'il accompagne des sources (probablement
//!   un artefact de build).
//!
//! Chaque détection cite ses preuves.

use crate::model::{Evidence, KindDetection, ProjectKind};
use crate::walk::FileEntry;
use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};

const MAX_EVIDENCE: usize = 5;

#[derive(Default)]
struct Acc {
    confidence: u8,
    evidence: Vec<Evidence>,
}

fn add(map: &mut BTreeMap<ProjectKind, Acc>, kind: ProjectKind, confidence: u8, ev: Evidence) {
    let acc = map.entry(kind).or_default();
    acc.confidence = acc.confidence.max(confidence);
    if acc.evidence.len() < MAX_EVIDENCE {
        acc.evidence.push(ev);
    }
}

fn marker(file: &str, what: &str) -> Evidence {
    Evidence {
        file: file.to_string(),
        line: 0,
        snippet: what.to_string(),
    }
}

pub fn detect(files: &[FileEntry]) -> Vec<KindDetection> {
    let mut map: BTreeMap<ProjectKind, Acc> = BTreeMap::new();
    let (mut n_c, mut n_cpp, mut n_rs, mut n_go, mut n_py, mut n_js) =
        (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let mut c_build_marker: Option<String> = None;
    let mut pe_files: Vec<&FileEntry> = Vec::new();

    for f in files {
        let name = f.file_name_lower();
        let top = f.is_top_level();
        match name.as_str() {
            "cargo.toml" if top => add(
                &mut map,
                ProjectKind::Rust,
                95,
                marker(&f.rel, "manifeste Cargo"),
            ),
            "go.mod" if top => add(&mut map, ProjectKind::Go, 95, marker(&f.rel, "module Go")),
            "package.json" if top => add(
                &mut map,
                ProjectKind::Node,
                90,
                marker(&f.rel, "manifeste npm"),
            ),
            "pyproject.toml" | "requirements.txt" | "setup.py" | "setup.cfg" | "pipfile" if top => {
                add(
                    &mut map,
                    ProjectKind::Python,
                    90,
                    marker(&f.rel, "manifeste Python"),
                )
            }
            "cmakelists.txt" | "makefile" | "gnumakefile" | "meson.build" if top => {
                c_build_marker.get_or_insert_with(|| f.rel.clone());
            }
            _ => {}
        }
        match f.extension_lower().as_deref() {
            Some("c") => n_c += 1,
            Some("cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx") => n_cpp += 1,
            Some("vcxproj" | "sln") => {
                c_build_marker.get_or_insert_with(|| f.rel.clone());
            }
            Some("rs") => n_rs += 1,
            Some("go") => n_go += 1,
            Some("py" | "pyw") => n_py += 1,
            Some("js" | "mjs" | "cjs" | "ts") => n_js += 1,
            Some("exe" | "dll") => {
                if is_pe(f) {
                    pe_files.push(f);
                }
            }
            _ => {}
        }
    }

    // Famille C : C++ si au moins autant de fichiers C++ que de fichiers C.
    if n_c + n_cpp > 0 {
        let kind = if n_cpp > 0 && n_cpp >= n_c {
            ProjectKind::Cpp
        } else {
            ProjectKind::C
        };
        let counts = format!("{n_c} fichier(s) .c, {n_cpp} fichier(s) C++");
        match &c_build_marker {
            Some(m) => {
                add(&mut map, kind, 90, marker(m, "fichier de build C/C++"));
                add(&mut map, kind, 90, marker("*", &counts));
            }
            None => add(&mut map, kind, 60, marker("*", &counts)),
        }
    }
    let sources_only = [
        (ProjectKind::Rust, n_rs, 40, ".rs"),
        (ProjectKind::Go, n_go, 50, ".go"),
        (ProjectKind::Python, n_py, 60, ".py"),
        (ProjectKind::Node, n_js, 50, ".js/.ts"),
    ];
    for (kind, n, conf, ext) in sources_only {
        if n > 0 {
            add(
                &mut map,
                kind,
                conf,
                marker("*", &format!("{n} fichier(s) {ext}")),
            );
        }
    }
    if !pe_files.is_empty() {
        let conf = if map.is_empty() { 80 } else { 30 };
        for f in pe_files {
            add(
                &mut map,
                ProjectKind::PeBinary,
                conf,
                marker(&f.rel, "en-tête PE (MZ + PE\\0\\0)"),
            );
        }
    }

    let mut out: Vec<KindDetection> = map
        .into_iter()
        .map(|(kind, acc)| KindDetection {
            kind,
            confidence: acc.confidence,
            evidence: acc.evidence,
        })
        .collect();
    out.sort_by(|a, b| {
        b.confidence
            .cmp(&a.confidence)
            .then_with(|| a.kind.cmp(&b.kind))
    });
    out
}

/// Système de build principal, à titre informatif.
pub fn build_system(files: &[FileEntry]) -> Option<String> {
    let top: Vec<String> = files
        .iter()
        .filter(|f| f.is_top_level())
        .map(|f| f.file_name_lower())
        .collect();
    let has = |n: &str| top.iter().any(|t| t == n);
    let found = if has("cargo.toml") {
        "cargo"
    } else if has("go.mod") {
        "go"
    } else if has("package.json") {
        "npm"
    } else if has("pyproject.toml") {
        "pyproject"
    } else if has("requirements.txt") || has("setup.py") {
        "pip"
    } else if has("cmakelists.txt") {
        "cmake"
    } else if has("meson.build") {
        "meson"
    } else if has("makefile") || has("gnumakefile") {
        "make"
    } else if top
        .iter()
        .any(|t| t.ends_with(".sln") || t.ends_with(".vcxproj"))
    {
        "msbuild"
    } else {
        return None;
    };
    Some(found.to_string())
}

/// Vérifie la signature PE : « MZ » puis « PE\0\0 » à l'offset e_lfanew.
pub fn is_pe(f: &FileEntry) -> bool {
    fn check(path: &std::path::Path) -> std::io::Result<bool> {
        let mut file = std::fs::File::open(path)?;
        let mut dos = [0u8; 64];
        file.read_exact(&mut dos)?;
        if &dos[0..2] != b"MZ" {
            return Ok(false);
        }
        let e_lfanew = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]) as u64;
        if !(64..=16 * 1024 * 1024).contains(&e_lfanew) {
            return Ok(false);
        }
        file.seek(SeekFrom::Start(e_lfanew))?;
        let mut sig = [0u8; 4];
        file.read_exact(&mut sig)?;
        Ok(&sig == b"PE\0\0")
    }
    check(&f.abs).unwrap_or(false)
}
