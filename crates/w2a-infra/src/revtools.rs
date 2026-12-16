//! Adaptateurs de la reconstruction :
//! - [`LocalReverseTools`] détecte REA et ses moteurs (lecture seule : PATH,
//!   variables d'environnement, fichiers de configuration des clients d'agent) ;
//! - [`LocalHostRunner`] lance un programme sur l'hôte avec délai maximal, entrée
//!   standard fournie et sortie plafonnée.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use w2a_app::ports::{HostRun, HostRunner, ReverseTools};
use w2a_domain::reconstruct::{RevTool, RevToolKind};
use w2a_domain::{Result, W2aError};

/// Sortie conservée par flux (au-delà, tronquée).
const MAX_OUTPUT: usize = 4 * 1024 * 1024;

pub struct LocalReverseTools;

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Recherche dans le PATH, avec les extensions Windows usuelles.
pub fn which(name: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ".ps1", ""]
    } else {
        &[""]
    };
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).find_map(|dir| {
        exts.iter()
            .map(|e| dir.join(format!("{name}{e}")))
            .find(|p| p.is_file())
    })
}

fn found(kind: RevToolKind, location: Option<PathBuf>) -> RevTool {
    RevTool {
        kind,
        found: location.is_some(),
        location: location.map(|p| p.display().to_string()),
    }
}

fn ghidra() -> Option<PathBuf> {
    let headless = if cfg!(windows) {
        "analyzeHeadless.bat"
    } else {
        "analyzeHeadless"
    };
    env_path("GHIDRA_INSTALL_DIR")
        .filter(|d| d.join("support").join(headless).is_file())
        .or_else(|| which("analyzeHeadless"))
        .or_else(|| which("ghidraRun"))
}

fn java() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "java.exe" } else { "java" };
    env_path("JAVA_HOME")
        .map(|h| h.join("bin").join(exe))
        .filter(|p| p.is_file())
        .or_else(|| which("java"))
}

fn ida() -> Option<PathBuf> {
    ["idat64", "idat", "ida64", "ida"]
        .iter()
        .find_map(|n| which(n))
        .or_else(|| env_path("IDADIR").filter(|d| d.is_dir()))
}

/// Fichiers de configuration MCP des clients d'agent connus.
fn mcp_configs() -> Vec<PathBuf> {
    let Some(home) = env_path("USERPROFILE").or_else(|| env_path("HOME")) else {
        return Vec::new();
    };
    let mut v = vec![
        home.join(".codex").join("config.toml"),
        home.join(".cursor").join("mcp.json"),
        home.join(".claude.json"),
        home.join(".gemini").join("settings.json"),
        home.join(".codeium")
            .join("windsurf")
            .join("mcp_config.json"),
    ];
    if let Some(appdata) = env_path("APPDATA") {
        v.push(appdata.join("Claude").join("claude_desktop_config.json"));
        v.push(appdata.join("Code").join("User").join("mcp.json"));
    }
    v
}

fn rea_mcp() -> Option<PathBuf> {
    mcp_configs().into_iter().find(|p| {
        std::fs::read_to_string(p).is_ok_and(|t| t.contains("rea-agents") || t.contains("\"rea\""))
    })
}

impl ReverseTools for LocalReverseTools {
    fn probe(&self) -> Vec<RevTool> {
        vec![
            found(RevToolKind::ReaCli, which("rea")),
            found(RevToolKind::ReaMcp, rea_mcp()),
            found(RevToolKind::Ghidra, ghidra()),
            found(RevToolKind::Java, java()),
            found(RevToolKind::Ida, ida()),
            found(RevToolKind::Kuna, env_path("REA_KUNA_COMMAND")),
        ]
    }
}

pub struct LocalHostRunner;

fn read_capped(mut r: impl Read) -> String {
    let mut buf = Vec::new();
    let _ = r.by_ref().take(MAX_OUTPUT as u64).read_to_end(&mut buf);
    // Vide le reste pour ne pas bloquer le programme sur un tube plein.
    let _ = std::io::copy(&mut r, &mut std::io::sink());
    String::from_utf8_lossy(&buf).into_owned()
}

impl HostRunner for LocalHostRunner {
    fn run(
        &self,
        program: &Path,
        args: &[String],
        stdin: &str,
        cwd: &Path,
        timeout_s: u64,
    ) -> Result<HostRun> {
        let mut child = Command::new(program)
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| W2aError::io(program, e))?;

        let input = stdin.as_bytes().to_vec();
        let mut pipe_in = child.stdin.take();
        let writer = std::thread::spawn(move || {
            if let Some(p) = pipe_in.as_mut() {
                let _ = p.write_all(&input);
            }
            // Fermer l'entrée : le programme voit EOF après les données fournies.
            drop(pipe_in);
        });
        let out = child
            .stdout
            .take()
            .map(|s| std::thread::spawn(move || read_capped(s)));
        let err = child
            .stderr
            .take()
            .map(|s| std::thread::spawn(move || read_capped(s)));

        let started = Instant::now();
        let timeout = Duration::from_secs(timeout_s.max(1));
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) if started.elapsed() > timeout => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(W2aError::Timeout {
                        step: format!("host run of {}", program.display()),
                        seconds: timeout_s,
                    });
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => return Err(W2aError::io(program, e)),
            }
        };
        let _ = writer.join();
        let stdout = out.and_then(|h| h.join().ok()).unwrap_or_default();
        let stderr = err.and_then(|h| h.join().ok()).unwrap_or_default();
        Ok(HostRun {
            stdout,
            stderr,
            exit_code: status.code(),
        })
    }
}
