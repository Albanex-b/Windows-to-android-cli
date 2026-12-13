//! Tests d'architecture : la couche domaine reste pure.
//!
//! Le compilateur impose déjà le sens des dépendances entre crates ; ce test ajoute
//! la règle « pas d'E/S dans le domaine », que le compilateur ne peut pas voir.

use std::path::Path;

const FORBIDDEN: &[&str] = &[
    "std::fs",
    "std::process",
    "std::net",
    "std::env::var",
    "File::open",
];

#[test]
fn domain_has_no_io() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut offenders = Vec::new();
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            for f in FORBIDDEN {
                if code.contains(f) {
                    offenders.push(format!(
                        "{}:{} → {f}",
                        path.file_name().unwrap().to_string_lossy(),
                        i + 1
                    ));
                }
            }
        }
    }
    assert!(offenders.is_empty(), "E/S dans le domaine : {offenders:#?}");
}

#[test]
fn domain_depends_on_no_other_layer() {
    let manifest =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    let deps = manifest.split("[dependencies]").nth(1).unwrap_or("");
    assert!(
        !deps.contains("w2a-"),
        "le domaine dépend d'un autre crate w2a : {deps}"
    );
}
