//! Cas d'usage « reconstruction » avec des doublures en mémoire : aucun disque,
//! aucun programme lancé.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use w2a_app::ports::{HostRun, HostRunner, LockGuard, ReverseTools, Store};
use w2a_app::Reconstructor;
use w2a_domain::reconstruct::{RevTool, RevToolKind, BRIEF_FILE, MANIFEST_FILE};
use w2a_domain::{Result, W2aError};

#[derive(Default)]
struct MemStore {
    files: Mutex<BTreeMap<PathBuf, Vec<u8>>>,
}

struct NoLock;
impl LockGuard for NoLock {}

impl Store for MemStore {
    fn write(&self, path: &Path, bytes: &[u8], overwrite: bool) -> Result<()> {
        let mut f = self.files.lock().unwrap();
        if f.contains_key(path) && !overwrite {
            return Err(W2aError::OutputExists(path.into()));
        }
        f.insert(path.into(), bytes.to_vec());
        Ok(())
    }
    fn read(&self, path: &Path) -> Result<Vec<u8>> {
        self.files
            .lock()
            .unwrap()
            .get(path)
            .cloned()
            .ok_or_else(|| W2aError::PathNotFound(path.into()))
    }
    fn exists(&self, path: &Path) -> bool {
        self.files.lock().unwrap().contains_key(path)
    }
    fn create_dir_all(&self, _: &Path) -> Result<()> {
        Ok(())
    }
    fn list_dir(&self, _: &Path) -> Result<Vec<String>> {
        Ok(Vec::new())
    }
    fn publish(&self, from: &Path, to: &Path, overwrite: bool) -> Result<()> {
        let b = self.read(from)?;
        self.write(to, &b, overwrite)
    }
    fn lock(&self, _: &Path) -> Result<Box<dyn LockGuard>> {
        Ok(Box::new(NoLock))
    }
    fn copy_tree(&self, _: &Path, _: &[String], _: &Path) -> Result<()> {
        Ok(())
    }
}

struct Tools;
impl ReverseTools for Tools {
    fn probe(&self) -> Vec<RevTool> {
        [RevToolKind::ReaCli, RevToolKind::Ghidra, RevToolKind::Java]
            .into_iter()
            .map(|kind| RevTool {
                kind,
                found: true,
                location: None,
            })
            .collect()
    }
}

/// Programme simulé : additionne les nombres lus sur l'entrée standard.
/// `broken` imite une reconstruction fausse.
struct Host {
    runs: Mutex<Vec<PathBuf>>,
}
impl HostRunner for Host {
    fn run(
        &self,
        program: &Path,
        args: &[String],
        stdin: &str,
        _cwd: &Path,
        _t: u64,
    ) -> Result<HostRun> {
        self.runs.lock().unwrap().push(program.into());
        if args.iter().any(|a| a == "--help") {
            return Ok(HostRun {
                stdout: "usage: somme\r\n".into(),
                stderr: String::new(),
                exit_code: Some(0),
            });
        }
        let sum: i64 = stdin
            .split_whitespace()
            .filter_map(|t| t.parse::<i64>().ok())
            .sum();
        let sum = if program.ends_with("broken.exe") {
            sum + 1
        } else {
            sum
        };
        Ok(HostRun {
            stdout: format!("Somme : {sum}\r\n"),
            stderr: String::new(),
            exit_code: Some(0),
        })
    }
}

fn pe_bytes() -> Vec<u8> {
    let mut b = vec![0u8; 0x200];
    b[..2].copy_from_slice(b"MZ");
    b[0x3C] = 0x80;
    b[0x80..0x84].copy_from_slice(b"PE\0\0");
    b[0x80 + 4 + 20 + 68] = 3; // console
    b
}

fn setup() -> (Arc<MemStore>, Arc<Host>, Reconstructor, PathBuf) {
    let store = Arc::new(MemStore::default());
    let host = Arc::new(Host {
        runs: Mutex::new(Vec::new()),
    });
    let exe = PathBuf::from("/bin/somme.exe");
    store.write(&exe, &pe_bytes(), false).unwrap();
    let rc = Reconstructor::new(store.clone(), Arc::new(Tools), host.clone());
    (store, host, rc, exe)
}

#[test]
fn init_creates_workspace_next_to_binary() {
    let (store, _, rc, exe) = setup();
    let o = rc.init(&exe, None, false).unwrap();
    assert_eq!(o.workspace, PathBuf::from("/bin/somme.w2a-src"));
    assert!(o.manifest.readiness.ready);
    assert_eq!(o.manifest.original.subsystem, Some(3));
    assert!(store.exists(&o.workspace.join(MANIFEST_FILE)));
    let brief = String::from_utf8(store.read(&o.workspace.join(BRIEF_FILE)).unwrap()).unwrap();
    assert!(brief.contains("somme.exe") && brief.contains("2009/24/CE"));
    // Deuxième init sans force : refus.
    assert!(matches!(
        rc.init(&exe, None, false),
        Err(W2aError::OutputExists(_))
    ));
    assert!(rc.init(&exe, None, true).is_ok());
}

#[test]
fn init_rejects_non_pe_and_gui() {
    let (store, _, rc, _) = setup();
    let txt = PathBuf::from("/bin/notes.txt");
    store.write(&txt, b"hello", false).unwrap();
    assert!(matches!(
        rc.init(&txt, None, false),
        Err(W2aError::InvalidProjectType(_))
    ));
    let gui = PathBuf::from("/bin/gui.exe");
    let mut b = pe_bytes();
    b[0x80 + 4 + 20 + 68] = 2;
    store.write(&gui, &b, false).unwrap();
    assert!(matches!(
        rc.init(&gui, None, false),
        Err(W2aError::Unsupported { .. })
    ));
}

#[test]
fn host_run_requires_explicit_consent() {
    let (_, host, rc, exe) = setup();
    let ws = rc.init(&exe, None, false).unwrap().workspace;
    let err = rc.capture(&ws, "a", &[], "1 2", 5, false).unwrap_err();
    assert!(matches!(err, W2aError::ConfirmationRequired(_)));
    assert!(
        host.runs.lock().unwrap().is_empty(),
        "rien ne doit être lancé"
    );
}

#[test]
fn capture_then_compare_detects_differences() {
    let (store, host, rc, exe) = setup();
    let ws = rc.init(&exe, None, false).unwrap().workspace;
    rc.capture(&ws, "aide", &["--help".into()], "", 5, true)
        .unwrap();
    let c = rc.capture(&ws, "somme", &[], "2 3\n", 5, true).unwrap();
    assert_eq!(c.stdout, "Somme : 5\r\n");
    assert_eq!(host.runs.lock().unwrap()[0], exe);

    let good = PathBuf::from("/ws/candidate.exe");
    store.write(&good, b"x", false).unwrap();
    let r = rc.compare_candidate(&ws, &good, 5, true).unwrap();
    assert!(r.iter().all(|c| c.ok), "{r:?}");

    let bad = PathBuf::from("/ws/broken.exe");
    store.write(&bad, b"x", false).unwrap();
    let r = rc.compare_candidate(&ws, &bad, 5, true).unwrap();
    let somme = r.iter().find(|c| c.name == "somme").unwrap();
    assert!(!somme.ok);
    assert_eq!(somme.first_mismatch.as_ref().unwrap().expected, "Somme : 5");

    // Transcription Android : écho de la saisie compris.
    let t = vec!["2 3".to_string(), "Somme : 5".to_string()];
    assert!(rc.compare_transcript(&ws, "somme", &t, None).unwrap().ok);
    assert!(rc.compare_transcript(&ws, "absent", &t, None).is_err());

    let st = rc.status(&exe).unwrap();
    assert_eq!(st.manifest.unwrap().cases.len(), 2);
}

#[test]
fn capture_refuses_modified_binary() {
    let (store, _, rc, exe) = setup();
    let ws = rc.init(&exe, None, false).unwrap().workspace;
    let mut b = pe_bytes();
    b[0x150] = 0xAA;
    store.write(&exe, &b, true).unwrap();
    assert!(matches!(
        rc.capture(&ws, "a", &[], "", 5, true),
        Err(W2aError::InvariantViolated(_))
    ));
}
