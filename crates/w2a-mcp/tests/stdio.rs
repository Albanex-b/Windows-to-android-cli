//! Pilote le vrai binaire `w2a-mcp` en stdio, comme le ferait un client MCP.
//! Aucun build Android n'est lancé : seules les préconditions de `w2a_build_apk`
//! sont exercées (elles échouent avant toute écriture).

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Client {
    fn start() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_w2a-mcp"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("lancement de w2a-mcp");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Client {
            child,
            stdin,
            stdout,
            next_id: 1,
        }
    }

    fn send_raw(&mut self, line: &str) {
        writeln!(self.stdin, "{line}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("réponse non JSON ({e}) : {line:?}"))
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send_raw(
            &json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string(),
        );
        let reply = self.read();
        assert_eq!(reply["id"], id, "identifiant de réponse : {reply}");
        reply
    }

    fn call(&mut self, tool: &str, args: Value) -> Value {
        let reply = self.request("tools/call", json!({ "name": tool, "arguments": args }));
        let result = reply["result"].clone();
        assert!(result.is_object(), "pas de result : {reply}");
        // Le texte doit être la sérialisation du contenu structuré.
        let text = result["content"][0]["text"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(text).unwrap();
        assert_eq!(parsed, result["structuredContent"]);
        result
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// Copie d'une fixture dans un dossier temporaire propre au test.
fn fixture(name: &str, tag: &str) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name);
    let dst = std::env::temp_dir().join(format!("w2a-mcp-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dst);
    copy_dir(&src, &dst);
    dst
}

fn handshake(c: &mut Client) -> Value {
    let init = c.request(
        "initialize",
 json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "0" } }),
    );
    c.send_raw(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    init
}

#[test]
fn handshake_and_tool_list() {
    let mut c = Client::start();
    let init = handshake(&mut c);
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["name"], "w2a-mcp");
    assert!(init["result"]["capabilities"]["tools"].is_object());

    // La notification n'a reçu aucune réponse : la prochaine ligne lue est celle du ping.
    let ping = c.request("ping", json!({}));
    assert_eq!(ping["result"], json!({}));

    let list = c.request("tools/list", json!({}));
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "w2a_inspect",
            "w2a_get_report",
            "w2a_list_targets",
            "w2a_plan_conversion",
            "w2a_build_apk",
            "w2a_get_artifact",
            "w2a_reconstruct_status",
            "w2a_reconstruct_init",
            "w2a_reconstruct_capture",
            "w2a_reconstruct_compare"
        ]
    );
    for t in list["result"]["tools"].as_array().unwrap() {
        assert_eq!(t["inputSchema"]["type"], "object", "{}", t["name"]);
        assert!(t["inputSchema"]["required"]
            .as_array()
            .unwrap()
            .contains(&json!("path")));
    }
    let build = &list["result"]["tools"][4];
    assert!(build["inputSchema"]["required"]
        .as_array()
        .unwrap()
        .contains(&json!("confirm")));
}

#[test]
fn protocol_errors_are_json_rpc_errors() {
    let mut c = Client::start();
    handshake(&mut c);
    c.send_raw("{ ceci n'est pas du json");
    let r = c.read();
    assert_eq!(r["error"]["code"], -32700);
    assert_eq!(r["id"], Value::Null);

    let r = c.request("resources/list", json!({}));
    assert_eq!(r["error"]["code"], -32601);

    let r = c.request(
        "tools/call",
        json!({ "name": "w2a_format_disk", "arguments": {} }),
    );
    assert_eq!(r["error"]["code"], -32602);

    // Version inconnue : le serveur propose la sienne.
    let r = c.request("initialize", json!({ "protocolVersion": "1999-01-01" }));
    assert_eq!(
        r["result"]["protocolVersion"],
        w2a_mcp::PROTOCOL_VERSIONS[0]
    );
}

#[test]
fn inspect_plan_and_build_guards() {
    let dir = fixture("c-hello", "flow");
    let path = dir.display().to_string();
    let mut c = Client::start();
    handshake(&mut c);

    // Arguments invalides → erreur d'outil structurée, pas erreur de protocole.
    let r = c.call("w2a_inspect", json!({}));
    assert_eq!(r["isError"], true);
    assert_eq!(r["structuredContent"]["error"]["code"], "INVALID_ARGUMENTS");

    let r = c.call(
        "w2a_inspect",
        json!({ "path": dir.join("absent").display().to_string() }),
    );
    assert_eq!(r["structuredContent"]["error"]["code"], "PATH_NOT_FOUND");

    // Avant toute inspection : pas de rapport archivé.
    let r = c.call("w2a_get_report", json!({ "path": path }));
    assert_eq!(r["structuredContent"]["error"]["code"], "NOT_FOUND");

    let r = c.call("w2a_inspect", json!({ "path": path }));
    assert_eq!(r["isError"], false, "{r}");
    let s = &r["structuredContent"];
    assert_eq!(s["report"]["metadata"]["primary_kind"], "c");
    assert!(s["fingerprint"].as_str().unwrap().len() >= 64);
    assert!(Path::new(s["archived_to"].as_str().unwrap()).is_file());

    let r = c.call(
        "w2a_get_report",
        json!({ "path": path, "format": "markdown" }),
    );
    assert!(r["structuredContent"]["markdown"]
        .as_str()
        .unwrap()
        .starts_with('#'));

    let r = c.call("w2a_list_targets", json!({ "path": path }));
    let s = &r["structuredContent"];
    assert_eq!(s["status"], "success", "{s}");
    assert!(!s["targets"].as_array().unwrap().is_empty());
    assert_eq!(s["recommended_method"], "ndk");

    // Plan invalide → INVALID_PLAN, rien d'enregistré.
    let r = c.call(
        "w2a_plan_conversion",
        json!({ "path": path, "abis": ["mips"] }),
    );
    assert_eq!(r["structuredContent"]["error"]["code"], "INVALID_PLAN");
    assert!(!dir.join(".w2a/plan.json").exists());

    let r = c.call(
        "w2a_plan_conversion",
        json!({ "path": path, "args": ["demo"] }),
    );
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(r["structuredContent"]["plan"]["confirmed"], false);
    assert!(dir.join(".w2a/plan.json").is_file());

    // Build sans confirm → refus, aucun dossier de build créé.
    for args in [
        json!({ "path": path }),
        json!({ "path": path, "confirm": false }),
    ] {
        let r = c.call("w2a_build_apk", args);
        assert_eq!(
            r["structuredContent"]["error"]["code"],
            "CONFIRMATION_REQUIRED"
        );
    }
    // confirm doit être un vrai booléen.
    let r = c.call("w2a_build_apk", json!({ "path": path, "confirm": "true" }));
    assert_eq!(r["structuredContent"]["error"]["code"], "INVALID_ARGUMENTS");

    // Sortie hors du projet → refus.
    let r = c.call(
        "w2a_build_apk",
        json!({ "path": path, "confirm": true, "output": "../evil.apk" }),
    );
    assert_eq!(
        r["structuredContent"]["error"]["code"], "PATH_OUTSIDE_ROOT",
        "{r}"
    );

    // Sources modifiées après le plan → plan périmé.
    std::fs::write(dir.join("extra.c"), "int extra(void) { return 1; }\n").unwrap();
    let r = c.call("w2a_build_apk", json!({ "path": path, "confirm": true }));
    assert_eq!(r["structuredContent"]["error"]["code"], "PLAN_STALE", "{r}");
    assert!(
        !dir.join(".w2a/builds").exists()
            || std::fs::read_dir(dir.join(".w2a/builds"))
                .unwrap()
                .next()
                .is_none()
    );

    // Aucun build : get_artifact le dit proprement ; identifiant hostile refusé.
    let r = c.call("w2a_get_artifact", json!({ "path": path }));
    assert_eq!(r["structuredContent"]["error"]["code"], "NOT_FOUND");
    let r = c.call(
        "w2a_get_artifact",
        json!({ "path": path, "build_id": "../../etc" }),
    );
    assert_eq!(r["structuredContent"]["error"]["code"], "NOT_FOUND");

    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}
