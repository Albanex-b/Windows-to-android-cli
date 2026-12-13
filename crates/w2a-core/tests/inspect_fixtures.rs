//! Tests d'intégration : inspection des projets d'exemple de `tests/fixtures`.

use std::path::PathBuf;
use w2a_core::*;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn run(name: &str) -> InspectionReport {
    inspect(&fixture(name), &InspectOptions::default()).expect("inspection")
}

fn has_rule(r: &InspectionReport, id: &str) -> bool {
    r.findings.iter().any(|f| f.rule_id == id)
}

#[test]
fn c_hello_is_fully_portable() {
    let r = run("c-hello");
    assert_eq!(r.status, Status::Success);
    assert_eq!(r.metadata.primary_kind, ProjectKind::C);
    assert_eq!(r.metadata.build_system.as_deref(), Some("cmake"));
    assert_eq!(r.compatibility.score, 100);
    assert!(
        r.findings.is_empty(),
        "constats inattendus : {:?}",
        r.findings
    );
    assert_eq!(r.recommendation.method, Method::Ndk);
    assert_eq!(r.recommendation.rendering, Rendering::Raw);
    assert_eq!(r.targets.len(), 1);
    assert_eq!(r.targets[0].name, "hello");
}

#[test]
fn c_win32_findings_have_evidence() {
    let r = run("c-win32");
    for id in [
        "c.include.windows_h",
        "c.include.conio_h",
        "c.win32.console",
        "c.win32.sleep",
        "c.win32.time",
        "c.crt.getch",
        "any.windows_path",
        "any.shell_builtin",
    ] {
        assert!(has_rule(&r, id), "règle {id} absente");
    }
    let sleep = r
        .findings
        .iter()
        .find(|f| f.rule_id == "c.win32.sleep")
        .unwrap();
    assert_eq!(sleep.evidence[0].file, "main.c");
    assert_eq!(sleep.evidence[0].line, 21);
    // user32 est lié : dépendance non portable signalée.
    assert!(r
        .compatibility
        .non_portable_dependencies
        .contains(&"user32".to_string()));
    assert_eq!(r.recommendation.rendering, Rendering::Ansi);
    assert!(r.compatibility.score < 100);
}

#[test]
fn python_cli_uses_runtime_method() {
    let r = run("python-cli");
    assert_eq!(r.metadata.primary_kind, ProjectKind::Python);
    assert_eq!(r.recommendation.method, Method::Runtime);
    assert!(has_rule(&r, "py.msvcrt"));
    assert!(has_rule(&r, "any.windows_env"));
    let wc = r
        .dependencies
        .iter()
        .find(|d| d.name == "windows-curses")
        .unwrap();
    assert!(wc.windows_only);
    assert_eq!(r.targets[0].name, "main");
}

#[test]
fn rust_tui_detects_tui_and_windows_only_dep() {
    let r = run("rust-tui");
    assert_eq!(r.metadata.primary_kind, ProjectKind::Rust);
    assert_eq!(r.recommendation.rendering, Rendering::Tui);
    assert!(has_rule(&r, "rust.cfg.windows"));
    let winapi = r.dependencies.iter().find(|d| d.name == "winapi").unwrap();
    assert!(winapi.windows_only);
    // Une dépendance sous cfg(windows) ne doit pas compter comme non portable.
    assert!(r.compatibility.non_portable_dependencies.is_empty());
    assert_eq!(r.targets[0].name, "rust-tui");
}

#[test]
fn go_hello_detects_windows_env() {
    let r = run("go-hello");
    assert_eq!(r.metadata.primary_kind, ProjectKind::Go);
    assert!(has_rule(&r, "any.windows_env"));
    assert_eq!(r.targets.len(), 1);
    assert_eq!(r.metadata.project_name, "go-hello");
}

#[test]
fn node_cli_targets_and_platform_checks() {
    let r = run("node-cli");
    assert_eq!(r.metadata.primary_kind, ProjectKind::Node);
    assert_eq!(r.recommendation.method, Method::Runtime);
    assert!(has_rule(&r, "js.platform"));
    assert!(has_rule(&r, "js.ansi"));
    assert!(has_rule(&r, "any.shell_builtin"));
    assert_eq!(r.targets[0].name, "node-cli");
}

#[test]
fn forced_type_is_reported() {
    let opts = InspectOptions {
        force_kind: Some(ProjectKind::Cpp),
        ..Default::default()
    };
    let r = inspect(&fixture("c-hello"), &opts).unwrap();
    assert!(r.metadata.forced_kind);
    assert_eq!(r.metadata.primary_kind, ProjectKind::Cpp);
    assert!(r.limits.iter().any(|l| l.contains("imposé")));
}

#[test]
fn missing_path_is_typed_error() {
    let err = inspect(&fixture("n-existe-pas"), &InspectOptions::default()).unwrap_err();
    assert_eq!(err.code(), "PATH_NOT_FOUND");
}

#[test]
fn report_roundtrips_through_json() {
    let r = run("c-win32");
    let json = serde_json::to_string(&r).unwrap();
    let back: InspectionReport = serde_json::from_str(&json).unwrap();
    assert_eq!(r, back);
    let md = report::to_markdown(&r);
    assert!(md.contains("main.c:21"));
}
