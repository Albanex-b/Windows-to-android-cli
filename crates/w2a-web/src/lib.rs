//! # w2a-web — console web locale (`w2a ui`)
//!
//! Couche « interface » : un petit serveur HTTP/1.1 écrit sur la bibliothèque
//! standard, qui sert une page statique et expose les outils MCP sous
//! `POST /api/tool/<nom>`. Aucune logique de conversion ici : la validation des
//! arguments et les garde-fous (confirmation, sortie confinée, plan périmé) sont
//! ceux de `w2a-mcp` et du moteur.
//!
//! Sécurité (le serveur peut lancer des builds) :
//! - écoute uniquement sur la boucle locale ;
//! - en-tête `Host` vérifié (parade au « DNS rebinding ») et `Origin` s'il est présent ;
//! - les POST exigent `Content-Type: application/json` et `X-W2A-Client: ui`, qu'un
//!   formulaire ou une page tierce ne peut pas envoyer sans pré-vérification CORS ;
//! - CSP stricte (aucun script en ligne), corps limité à 1 Mio.

use serde_json::{json, Map, Value};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use w2a_core::{layout, Engine};

const INDEX_HTML: &str = include_str!("../ui/index.html");
const APP_JS: &str = include_str!("../ui/app.js");
const APP_CSS: &str = include_str!("../ui/app.css");

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Ouvre l'écoute. Refuse toute adresse qui n'est pas la boucle locale.
pub fn bind(addr: SocketAddr) -> io::Result<TcpListener> {
    if !addr.ip().is_loopback() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "w2a ui n'écoute que sur la boucle locale (127.0.0.1 ou ::1)",
        ));
    }
    TcpListener::bind(addr)
}

/// Sert les connexions jusqu'à l'arrêt du processus (un fil par connexion).
pub fn serve(listener: TcpListener) -> io::Result<()> {
    let app = Arc::new(App::new(listener.local_addr()?.port()));
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let app = Arc::clone(&app);
        std::thread::spawn(move || {
            let _ = app.handle(stream);
        });
    }
    Ok(())
}

struct App {
    /// Les outils partagent un seul moteur : un build en cours bloque les autres
    /// appels d'outils (pas les fichiers statiques), ce qui évite deux builds
    /// concurrents sur le même projet.
    tools: Mutex<w2a_mcp::Server>,
    /// Moteur séparé, en lecture seule, pour servir les captures.
    files: Engine,
    port: u16,
}

struct Request {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    fn param(&self, name: &str) -> Option<String> {
        self.query.split('&').find_map(|kv| {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            (percent_decode(k).as_deref() == Some(name))
                .then(|| percent_decode(v))
                .flatten()
        })
    }
}

impl App {
    fn new(port: u16) -> Self {
        App {
            tools: Mutex::new(w2a_mcp::Server::new(w2a_core::engine())),
            files: w2a_core::engine(),
            port,
        }
    }

    fn handle(&self, mut stream: TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        let req = match read_request(&mut stream) {
            Ok(r) => r,
            Err(e) => {
                return send_json(&mut stream, 400, &error_json("BAD_REQUEST", &e.to_string()))
            }
        };
        if !self.host_allowed(&req) {
            return send_json(
                &mut stream,
                403,
                &error_json(
                    "FORBIDDEN_HOST",
                    "Hôte ou origine non autorisés (accès local uniquement).",
                ),
            );
        }
        match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/") | ("GET", "/index.html") => send(
                &mut stream,
                200,
                "text/html; charset=utf-8",
                INDEX_HTML.as_bytes(),
            ),
            ("GET", "/app.js") => send(
                &mut stream,
                200,
                "text/javascript; charset=utf-8",
                APP_JS.as_bytes(),
            ),
            ("GET", "/app.css") => send(
                &mut stream,
                200,
                "text/css; charset=utf-8",
                APP_CSS.as_bytes(),
            ),
            ("GET", "/api/health") => {
                let tools: Vec<Value> = w2a_mcp::tool_definitions()
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|t| t["name"].clone())
                            .filter(|n| {
                                !n.as_str()
                                    .is_some_and(|n| w2a_mcp::HOST_RUN_TOOLS.contains(&n))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                send_json(
                    &mut stream,
                    200,
                    &json!({ "status": "success", "name": "w2a-ui", "version": env!("CARGO_PKG_VERSION"), "tools": tools }),
                )
            }
            ("GET", "/api/shot") => self.shot(&mut stream, &req),
            ("POST", p) if p.starts_with("/api/tool/") => {
                let name = &p["/api/tool/".len()..];
                self.tool(&mut stream, &req, name)
            }
            (_, p) if p.starts_with("/api/") => send_json(
                &mut stream,
                404,
                &error_json("NOT_FOUND", "Route d'API inconnue."),
            ),
            _ => send(&mut stream, 404, "text/plain; charset=utf-8", b"404"),
        }
    }

    fn host_allowed(&self, req: &Request) -> bool {
        let allowed = [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
            format!("[::1]:{}", self.port),
        ];
        let Some(host) = req.header("host") else {
            return false;
        };
        if !allowed.iter().any(|a| a.eq_ignore_ascii_case(host)) {
            return false;
        }
        match req.header("origin") {
            None => true,
            Some(o) => allowed
                .iter()
                .any(|a| o.eq_ignore_ascii_case(&format!("http://{a}"))),
        }
    }

    fn tool(&self, stream: &mut TcpStream, req: &Request, name: &str) -> io::Result<()> {
        if req.header("x-w2a-client") != Some("ui") {
            return send_json(
                stream,
                403,
                &error_json("FORBIDDEN_CLIENT", "En-tête X-W2A-Client: ui requis."),
            );
        }
        let json_ct = req
            .header("content-type")
            .is_some_and(|c| c.to_ascii_lowercase().starts_with("application/json"));
        if !json_ct {
            return send_json(
                stream,
                415,
                &error_json(
                    "UNSUPPORTED_MEDIA_TYPE",
                    "Content-Type: application/json requis.",
                ),
            );
        }
        let args: Map<String, Value> = if req.body.iter().all(u8::is_ascii_whitespace) {
            Map::new()
        } else {
            match serde_json::from_slice::<Value>(&req.body) {
                Ok(Value::Object(m)) => m,
                Ok(_) => {
                    return send_json(
                        stream,
                        400,
                        &error_json("BAD_REQUEST", "Objet JSON attendu."),
                    )
                }
                Err(e) => {
                    return send_json(
                        stream,
                        400,
                        &error_json("BAD_REQUEST", &format!("JSON invalide : {e}")),
                    )
                }
            }
        };
        if w2a_mcp::HOST_RUN_TOOLS.contains(&name) {
            // Une page web ne doit jamais pouvoir lancer un programme sur l'hôte.
            return send_json(
                stream,
                403,
                &error_json(
                    "FORBIDDEN",
                    "Cet outil lance un programme sur l'ordinateur : utilisez la CLI \
       (w2a reconstruct) ou le serveur MCP, avec un accord explicite.",
                ),
            );
        }
        let result = {
            let mut tools = self.tools.lock().unwrap_or_else(|p| p.into_inner());
            tools.call_tool(name, &args)
        };
        match result {
            Some(v) => send_json(stream, 200, &v),
            None => send_json(
                stream,
                404,
                &error_json("NOT_FOUND", &format!("Outil inconnu : {name}")),
            ),
        }
    }

    /// `GET /api/shot?path=<projet>&build=<id>&name=screen.png|screen-key-N.png`
    fn shot(&self, stream: &mut TcpStream, req: &Request) -> io::Result<()> {
        let (Some(path), Some(build)) = (req.param("path"), req.param("build")) else {
            return send_json(
                stream,
                400,
                &error_json("BAD_REQUEST", "Paramètres path et build requis."),
            );
        };
        let name = req.param("name").unwrap_or_else(|| "screen.png".into());
        if !is_build_id(&build) || !is_shot_name(&name) {
            return send_json(stream, 404, &error_json("NOT_FOUND", "Capture inconnue."));
        }
        let root = match self.files.project_root(Path::new(&path)) {
            Ok(r) => r,
            Err(e) => {
                return send_json(
                    stream,
                    404,
                    &json!({ "status": "failure", "error": e.to_payload() }),
                )
            }
        };
        let file = layout::build_dir(&root, &build).join(&name);
        match std::fs::read(&file) {
            Ok(bytes) if bytes.starts_with(b"\x89PNG") => send(stream, 200, "image/png", &bytes),
            _ => send_json(stream, 404, &error_json("NOT_FOUND", "Capture absente.")),
        }
    }
}

/// Même règle que le moteur : alphanumérique et tirets, sans séparateur.
fn is_build_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn is_shot_name(name: &str) -> bool {
    name == "screen.png"
        || name
            .strip_prefix("screen-key-")
            .and_then(|r| r.strip_suffix(".png"))
            .is_some_and(|n| !n.is_empty() && n.len() <= 3 && n.chars().all(|c| c.is_ascii_digit()))
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' => {
                let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

fn read_request(stream: &mut TcpStream) -> io::Result<Request> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    let mut reader = BufReader::new(stream);
    let mut head = Vec::new();
    loop {
        let mut line = Vec::new();
        let n = (&mut reader)
            .take((MAX_HEADER_BYTES + 1 - head.len().min(MAX_HEADER_BYTES)) as u64)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            return Err(bad("connexion fermée avant la fin des en-têtes"));
        }
        head.extend_from_slice(&line);
        if head.len() > MAX_HEADER_BYTES {
            return Err(bad("en-têtes trop longs"));
        }
        if line == b"\r\n" || line == b"\n" {
            break;
        }
    }
    let text = String::from_utf8(head).map_err(|_| bad("en-têtes non UTF-8"))?;
    let mut lines = text.lines();
    let mut first = lines.next().unwrap_or_default().split_whitespace();
    let method = first
        .next()
        .ok_or_else(|| bad("ligne de requête vide"))?
        .to_string();
    let target = first.next().ok_or_else(|| bad("cible manquante"))?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let len = headers
        .iter()
        .find(|(k, _)| k == "content-length")
        .map(|(_, v)| {
            v.parse::<usize>()
                .map_err(|_| bad("Content-Length invalide"))
        })
        .transpose()?
        .unwrap_or(0);
    if len > MAX_BODY_BYTES {
        return Err(bad("corps trop volumineux"));
    }
    let mut body = vec![0; len];
    reader.read_exact(&mut body)?;
    Ok(Request {
        method,
        path: path.to_string(),
        query: query.to_string(),
        headers,
        body,
    })
}

fn error_json(code: &str, message: &str) -> Value {
    json!({ "status": "failure", "error": { "code": code, "message": message, "details": null, "remediation": null } })
}

fn send_json(stream: &mut TcpStream, status: u16, v: &Value) -> io::Result<()> {
    send(
        stream,
        status,
        "application/json; charset=utf-8",
        v.to_string().as_bytes(),
    )
}

fn send(stream: &mut TcpStream, status: u16, ctype: &str, body: &[u8]) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        415 => "Unsupported Media Type",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\
Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\
Referrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: {CSP}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shot_names_and_ids() {
        assert!(is_shot_name("screen.png"));
        assert!(is_shot_name("screen-key-12.png"));
        for bad in [
            "../screen.png",
            "screen-key-.png",
            "screen-key-1a.png",
            "build.json",
            "screen-key-1234.png",
        ] {
            assert!(!is_shot_name(bad), "{bad}");
        }
        assert!(is_build_id("20261213-182040-10a8"));
        assert!(!is_build_id("../../etc"));
        assert!(!is_build_id(""));
    }

    #[test]
    fn decoding() {
        assert_eq!(percent_decode("C%3A%5Cx+y").as_deref(), Some("C:\\x y"));
        assert_eq!(percent_decode("%E2%9C%93").as_deref(), Some("✓"));
        assert_eq!(percent_decode("%zz"), None);
        assert_eq!(percent_decode("%4"), None);
    }
}
