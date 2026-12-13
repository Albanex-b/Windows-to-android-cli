//! Exécution d'un outil externe (compilateur, aapt2, apksigner…) avec :
//! - journal complet par étape (`logs/NN-étape.log`), commande en tête ;
//! - délai maximal : au-delà, le processus est tué et l'étape échoue en `TIMEOUT` ;
//! - masquage des secrets dans la commande enregistrée (`pass:…`).
//!
//! Seuls des outils de la chaîne de compilation sont lancés ici : le programme
//! converti, lui, n'est jamais exécuté sur l'hôte.

use std::ffi::OsString;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use w2a_domain::build::StepRecord;
use w2a_domain::{Result, W2aError};

pub struct Runner<'a> {
    pub logs_dir: &'a Path,
    pub timeout: Duration,
    pub steps: &'a mut Vec<StepRecord>,
    /// Variables d'environnement ajoutées à chaque commande.
    pub env: Vec<(String, String)>,
}

pub struct Cmd {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(String, String)>,
}

impl Cmd {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Cmd {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
        }
    }
    pub fn arg(mut self, a: impl Into<OsString>) -> Self {
        self.args.push(a.into());
        self
    }
    pub fn args<I, S>(mut self, it: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(it.into_iter().map(Into::into));
        self
    }
    pub fn cwd(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cwd = Some(dir.into());
        self
    }
    pub fn env(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.env.push((k.into(), v.into()));
        self
    }

    /// Ligne de commande lisible, secrets masqués.
    pub fn display(&self) -> String {
        let mut parts = vec![quote(&self.program.to_string_lossy())];
        for a in &self.args {
            let s = a.to_string_lossy();
            let s = if s.starts_with("pass:") {
                "pass:****".into()
            } else {
                s
            };
            parts.push(quote(&s));
        }
        parts.join(" ")
    }
}

fn quote(s: &str) -> String {
    if s.contains(' ') {
        format!("\"{s}\"")
    } else {
        s.to_string()
    }
}

impl Runner<'_> {
    /// Exécute `cmd` comme étape `name`. Échec ⇒ `BUILD_STEP_FAILED` (avec la fin du
    /// journal) ou `TIMEOUT` ; programme introuvable ⇒ `TOOLCHAIN_MISSING`.
    pub fn run(&mut self, name: &str, cmd: Cmd) -> Result<()> {
        let index = self.steps.len() + 1;
        let log_rel = format!("logs/{index:02}-{name}.log");
        let log_path = self.logs_dir.join(format!("{index:02}-{name}.log"));
        let display = cmd.display();
        let mut log = fs::File::create(&log_path).map_err(|e| W2aError::io(&log_path, e))?;
        let _ = writeln!(log, "$ {display}\n");
        let stderr = log.try_clone().map_err(|e| W2aError::io(&log_path, e))?;

        let mut command = Command::new(&cmd.program);
        command
            .args(&cmd.args)
            .stdin(Stdio::null())
            .stdout(log)
            .stderr(stderr);
        if let Some(dir) = &cmd.cwd {
            command.current_dir(dir);
        }
        for (k, v) in self.env.iter().chain(&cmd.env) {
            command.env(k, v);
        }

        let started = Instant::now();
        let mut child = match command.spawn() {
            Ok(c) => c,
            Err(e) => {
                let missing = e.kind() == std::io::ErrorKind::NotFound;
                self.record(name, &display, started, None, false, &log_rel);
                return Err(if missing {
                    W2aError::ToolchainMissing {
                        component: cmd.program.display().to_string(),
                        searched: vec!["PATH".into()],
                    }
                } else {
                    W2aError::io(&cmd.program, e)
                });
            }
        };

        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) if started.elapsed() > self.timeout => {
                    let _ = child.kill();
                    let _ = child.wait();
                    self.record(name, &display, started, None, false, &log_rel);
                    return Err(W2aError::Timeout {
                        step: name.into(),
                        seconds: self.timeout.as_secs(),
                    });
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => return Err(W2aError::io(&cmd.program, e)),
            }
        };

        let code = status.code();
        self.record(name, &display, started, code, status.success(), &log_rel);
        if status.success() {
            Ok(())
        } else {
            Err(W2aError::BuildStepFailed {
                step: name.into(),
                code,
                tail: tail(&log_path, 25),
                log: log_path,
            })
        }
    }

    fn record(
        &mut self,
        name: &str,
        cmd: &str,
        started: Instant,
        code: Option<i32>,
        ok: bool,
        log: &str,
    ) {
        self.steps.push(StepRecord {
            name: name.into(),
            command: cmd.into(),
            duration_ms: started.elapsed().as_millis() as u64,
            exit_code: code,
            ok,
            log: log.into(),
        });
    }
}

/// Les `n` dernières lignes d'un journal (au plus 64 Kio lus).
pub fn tail(path: &Path, n: usize) -> String {
    let Ok(mut f) = fs::File::open(path) else {
        return String::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(64 * 1024)));
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf);
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Sortie standard d'une commande courte (détection d'outils), ou `None`.
pub fn capture(program: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    s.push_str(&String::from_utf8_lossy(&out.stderr));
    Some(s)
}
