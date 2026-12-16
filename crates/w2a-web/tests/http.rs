//! Démarre le vrai serveur sur un port libre et lui parle en HTTP brut.

use serde_json::Value;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn server() -> SocketAddr {
    static ADDR: OnceLock<SocketAddr> = OnceLock::new();
    *ADDR.get_or_init(|| {
        let l = w2a_web::bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || w2a_web::serve(l));
        addr
    })
}

/// Envoie une requête brute ; renvoie (code, en-têtes, corps).
fn raw(req: &str) -> (u16, String, Vec<u8>) {
    let mut s = TcpStream::connect(server()).unwrap();
    s.write_all(req.as_bytes()).unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).unwrap();
    let split = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("fin des en-têtes");
    let head = String::from_utf8_lossy(&buf[..split]).to_string();
    let code = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (code, head, buf[split + 4..].to_vec())
}

fn host() -> String {
    format!("127.0.0.1:{}", server().port())
}

fn get(path: &str) -> (u16, String, Vec<u8>) {
    raw(&format!("GET {path} HTTP/1.1\r\nHost: {}\r\n\r\n", host()))
}

fn post_tool(name: &str, body: &str, extra: &str) -> (u16, Value) {
    let (code, _, b) = raw(&format!(
 "POST /api/tool/{name} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\n\r\n{body}",
        host(),
 body.len()
    ));
    (code, serde_json::from_slice(&b).unwrap())
}

fn tool(name: &str, body: &str) -> Value {
    let (code, v) = post_tool(name, body, "X-W2A-Client: ui\r\n");
    assert_eq!(code, 200, "{v}");
    v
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

fn fixture(name: &str) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name);
    let dst = std::env::temp_dir().join(format!("w2a-web-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dst);
    copy_dir(&src, &dst);
    dst
}

#[test]
fn static_files_and_security_headers() {
    let (code, head, body) = get("/");
    assert_eq!(code, 200);
    let html = String::from_utf8(body).unwrap();
    assert!(html.contains("<script src=\"/app.js\""));
    assert!(!html.contains("<script>"), "aucun script en ligne");
    for h in [
        "Content-Security-Policy: default-src 'none'",
        "X-Content-Type-Options: nosniff",
        "X-Frame-Options: DENY",
    ] {
        assert!(head.contains(h), "{h} absent de :\n{head}");
    }
    assert_eq!(get("/app.js").0, 200);
    assert_eq!(get("/app.css").0, 200);
    assert_eq!(get("/../Cargo.toml").0, 404);
    assert_eq!(get("/api/nope").0, 404);

    let (code, _, b) = get("/api/health");
    assert_eq!(code, 200);
    let v: Value = serde_json::from_slice(&b).unwrap();
    let names: Vec<&str> = v["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 8, "{names:?}");
    assert!(names.contains(&"w2a_reconstruct_status"));
    assert!(
        !names.contains(&"w2a_reconstruct_capture") && !names.contains(&"w2a_reconstruct_compare"),
        "les outils qui lancent un programme sur l'hôte ne sont pas exposés : {names:?}"
    );
}

#[test]
fn foreign_host_origin_and_csrf_are_rejected() {
    // DNS rebinding : un autre nom d'hôte pointant sur 127.0.0.1.
    let (code, _, _) = raw("GET /api/health HTTP/1.1\r\nHost: evil.example:80\r\n\r\n");
    assert_eq!(code, 403);
    let (code, _, _) = raw("GET / HTTP/1.1\r\n\r\n");
    assert_eq!(code, 403, "Host absent");
    let (code, _, _) = raw(&format!(
        "GET /api/health HTTP/1.1\r\nHost: {}\r\nOrigin: http://evil.example\r\n\r\n",
        host()
    ));
    assert_eq!(code, 403);

    // POST sans l'en-tête dédié (ce qu'enverrait un formulaire tiers).
    let (code, v) = post_tool("w2a_inspect", "{}", "");
    assert_eq!(code, 403);
    assert_eq!(v["error"]["code"], "FORBIDDEN_CLIENT");
    // Mauvais type de contenu.
    let (code, _, _) = raw(&format!(
        "POST /api/tool/w2a_inspect HTTP/1.1\r\nHost: {}\r\nX-W2A-Client: ui\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\n{{}}",
        host()
    ));
    assert_eq!(code, 415);
    // Corps trop gros : refusé sans être lu.
    let (code, _, _) = raw(&format!(
 "POST /api/tool/w2a_inspect HTTP/1.1\r\nHost: {}\r\nX-W2A-Client: ui\r\nContent-Type: application/json\r\nContent-Length: 99999999\r\n\r\n",
        host()
    ));
    assert_eq!(code, 400);
    // Outil inconnu et JSON invalide.
    let (code, _) = post_tool("w2a_format_disk", "{}", "X-W2A-Client: ui\r\n");
    assert_eq!(code, 404);
    let (code, v) = post_tool("w2a_inspect", "{nope", "X-W2A-Client: ui\r\n");
    assert_eq!(
        (code, v["error"]["code"].as_str()),
        (400, Some("BAD_REQUEST"))
    );
}

#[test]
fn inspect_plan_build_guards_and_shots() {
    let dir = fixture("c-hello");
    let p = serde_json::to_string(&dir.display().to_string()).unwrap();

    let v = tool("w2a_inspect", &format!("{{\"path\":{p}}}"));
    assert_eq!(v["status"], "success", "{v}");
    assert_eq!(v["report"]["metadata"]["primary_kind"], "c");

    let v = tool(
        "w2a_plan_conversion",
        &format!("{{\"path\":{p},\"abis\":[\"x86_64\"]}}"),
    );
    assert_eq!(v["plan"]["abis"], serde_json::json!(["x86_64"]), "{v}");

    // Les garde-fous du moteur s'appliquent aussi via le web.
    let v = tool("w2a_build_apk", &format!("{{\"path\":{p}}}"));
    assert_eq!(v["error"]["code"], "CONFIRMATION_REQUIRED");
    let v = tool(
        "w2a_build_apk",
        &format!("{{\"path\":{p},\"confirm\":true,\"output\":\"../x.apk\"}}"),
    );
    assert_eq!(v["error"]["code"], "PATH_OUTSIDE_ROOT");

    // Captures : noms et identifiants hostiles refusés, capture absente → 404.
    let q = |build: &str, name: &str| {
        format!(
            "/api/shot?path={}&build={build}&name={name}",
            dir.display()
                .to_string()
                .replace('%', "%25")
                .replace(' ', "%20")
                .replace('\\', "%5C")
                .replace(':', "%3A")
        )
    };
    assert_eq!(get(&q("..%2F..", "screen.png")).0, 404);
    assert_eq!(get(&q("abc", "build.json")).0, 404);
    assert_eq!(get(&q("abc", "..%2Fplan.json")).0, 404);
    assert_eq!(get(&q("abc", "screen.png")).0, 404);

    // Une vraie capture déposée dans un dossier de build est servie telle quelle.
    let bdir = dir.join(".w2a/builds/20990101-000000-abcd");
    std::fs::create_dir_all(&bdir).unwrap();
    let png = b"\x89PNG\r\n\x1a\nfake";
    std::fs::write(bdir.join("screen-key-1.png"), png).unwrap();
    let (code, head, body) = get(&q("20990101-000000-abcd", "screen-key-1.png"));
    assert_eq!(code, 200);
    assert!(head.contains("Content-Type: image/png"));
    assert_eq!(body, png);

    let _ = std::fs::remove_dir_all(&dir);
}
