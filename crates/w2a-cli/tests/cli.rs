//! Tests du binaire `w2a` (processus réel).

use std::path::PathBuf;
use std::process::Command;

fn w2a() -> Command {
    Command::new(env!("CARGO_BIN_EXE_w2a"))
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

#[test]
fn inspect_json_on_stdout() {
    let out = w2a()
        .args(["inspect", "--format", "json"])
        .arg(fixture("c-win32"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["metadata"]["primary_kind"], "c");
    assert_eq!(v["schema_version"], "1.0");
    assert!(v["compatibility"]["score"].as_u64().unwrap() < 100);
}

#[test]
fn unknown_path_exits_with_code_3_and_json_error() {
    let out = w2a()
        .args(["inspect", "--format", "json", "introuvable-xyz"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["status"], "failure");
    assert_eq!(v["error"]["code"], "PATH_NOT_FOUND");
}

#[test]
fn invalid_type_is_rejected() {
    let out = w2a()
        .args(["inspect", "--type", "cobol"])
        .arg(fixture("c-hello"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stderr).contains("INVALID_PROJECT_TYPE"));
}

#[test]
fn output_file_is_not_overwritten_without_force() {
    let dir = std::env::temp_dir().join(format!("w2a-cli-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let report = dir.join("rapport.json");
    let run = |force: bool| {
        let mut c = w2a();
        c.args(["inspect", "-o"])
            .arg(&report)
            .arg(fixture("c-hello"));
        if force {
            c.arg("--force");
        }
        c.output().unwrap()
    };
    assert!(run(false).status.success());
    assert_eq!(run(false).status.code(), Some(5));
    assert!(run(true).status.success());
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&report).unwrap()).unwrap();
    assert_eq!(v["metadata"]["project_name"], "hello");
    let _ = std::fs::remove_dir_all(&dir);
}
