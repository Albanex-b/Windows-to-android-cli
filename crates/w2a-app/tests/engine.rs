//! Propriétés du moteur, prouvées avec des doublures en mémoire (aucun disque, aucun SDK).
//!
//! Chaque test cible une propriété de `.100x/project.md` (section Properties) :
//! préconditions du build, postcondition « échec ⇒ destination inchangée »,
//! invariant « sources identiques avant/après », verrou, validation des chemins.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use w2a_app::ports::*;
use w2a_app::*;
use w2a_domain::build::{ApkInfo, SigningInfo, StepRecord};
use w2a_domain::plan::{ConversionPlan, PlanRequest};
use w2a_domain::source::{SourceFile, SourceListing};
use w2a_domain::*;

type Files = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

// ───────────────────────────── Doublures ─────────────────────────────

struct MemTree {
    root: PathBuf,
    listing: SourceListing,
    files: Files,
}

impl SourceTree for MemTree {
    fn root(&self) -> &Path {
        &self.root
    }
    fn listing(&self) -> &SourceListing {
        &self.listing
    }
    fn read(&self, rel: &str, max: u64) -> Result<Option<Vec<u8>>> {
        let f = self.files.lock().unwrap();
        Ok(f.get(rel).filter(|b| b.len() as u64 <= max).cloned())
    }
    fn is_pe(&self, _: &str) -> bool {
        false
    }
}

struct MemTrees(Files);

impl SourceTreeFactory for MemTrees {
    fn open(&self, _path: &Path, _max: usize) -> Result<Box<dyn SourceTree>> {
        let files = self.0.lock().unwrap();
        let listing = SourceListing {
            files: files
                .iter()
                .map(|(k, v)| SourceFile::new(k.clone(), v.len() as u64))
                .collect(),
            ..Default::default()
        };
        Ok(Box::new(MemTree {
            root: PathBuf::from("/proj"),
            listing,
            files: self.0.clone(),
        }))
    }
}

#[derive(Default)]
struct MemStore {
    blobs: Mutex<HashMap<PathBuf, Vec<u8>>>,
    locks: Mutex<HashSet<PathBuf>>,
}

struct MemLock(Arc<MemStore>, PathBuf);
impl LockGuard for MemLock {}
impl Drop for MemLock {
    fn drop(&mut self) {
        self.0.locks.lock().unwrap().remove(&self.1);
    }
}

#[derive(Clone)]
struct StoreHandle(Arc<MemStore>);

impl Store for StoreHandle {
    fn write(&self, path: &Path, bytes: &[u8], overwrite: bool) -> Result<()> {
        let mut b = self.0.blobs.lock().unwrap();
        if b.contains_key(path) && !overwrite {
            return Err(W2aError::OutputExists(path.into()));
        }
        b.insert(path.into(), bytes.to_vec());
        Ok(())
    }
    fn read(&self, path: &Path) -> Result<Vec<u8>> {
        self.0
            .blobs
            .lock()
            .unwrap()
            .get(path)
            .cloned()
            .ok_or_else(|| W2aError::PathNotFound(path.into()))
    }
    fn exists(&self, path: &Path) -> bool {
        self.0.blobs.lock().unwrap().contains_key(path)
    }
    fn create_dir_all(&self, _: &Path) -> Result<()> {
        Ok(())
    }
    fn list_dir(&self, dir: &Path) -> Result<Vec<String>> {
        let b = self.0.blobs.lock().unwrap();
        let mut out: Vec<String> = b
            .keys()
            .filter_map(|k| k.strip_prefix(dir).ok())
            .filter_map(|r| r.components().next())
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        out.sort();
        out.dedup();
        Ok(out)
    }
    fn publish(&self, from: &Path, to: &Path, overwrite: bool) -> Result<()> {
        let data = self.read(from)?;
        self.write(to, &data, overwrite)
    }
    fn lock(&self, path: &Path) -> Result<Box<dyn LockGuard>> {
        if !self.0.locks.lock().unwrap().insert(path.into()) {
            return Err(W2aError::Locked(path.into()));
        }
        Ok(Box::new(MemLock(self.0.clone(), path.into())))
    }
    fn copy_tree(&self, _: &Path, _: &[String], _: &Path) -> Result<()> {
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Mode {
    Succeed,
    Fail,
    MutateSources,
}

struct FakeBuilder {
    /// Dernier point d'entrée Python reçu (méthode runtime).
    seen_python: Arc<Mutex<Option<String>>>,
    mode: Mode,
    store: StoreHandle,
    files: Files,
}

impl ApkBuilder for FakeBuilder {
    fn check_toolchain(&self, _: &ConversionPlan) -> Result<Vec<String>> {
        Ok(vec!["fake".into()])
    }
    fn build(&self, job: &BuildJob<'_>, steps: &mut Vec<StepRecord>) -> Result<BuiltApk> {
        *self.seen_python.lock().unwrap() = job.python_main.clone();
        steps.push(StepRecord {
            name: "compile".into(),
            command: "fake-cc".into(),
            duration_ms: 1,
            exit_code: Some(0),
            ok: true,
            log: "logs/compile.log".into(),
        });
        match self.mode {
            Mode::Fail => {
                steps.push(StepRecord {
                    name: "sign".into(),
                    command: "fake-sign".into(),
                    duration_ms: 1,
                    exit_code: Some(1),
                    ok: false,
                    log: "logs/sign.log".into(),
                });
                return Err(W2aError::BuildStepFailed {
                    step: "sign".into(),
                    code: Some(1),
                    log: job.logs_dir.join("sign.log"),
                    tail: "boom".into(),
                });
            }
            Mode::MutateSources => {
                self.files
                    .lock()
                    .unwrap()
                    .insert("main.c".into(), b"int main(){return 1;}".to_vec());
            }
            Mode::Succeed => {}
        }
        let apk = job.work_dir.join("app.apk");
        self.store.write(&apk, b"NEW-APK", true)?;
        Ok(BuiltApk {
            path: apk,
            info: ApkInfo {
                path: String::new(),
                sha256: "x".into(),
                size_bytes: 7,
                abis: vec!["arm64-v8a".into()],
                signing: SigningInfo {
                    debug: true,
                    schemes: vec!["v2".into()],
                    cert_sha256: None,
                },
                zipalign_16k: true,
            },
        })
    }
}

struct World {
    seen_python: Arc<Mutex<Option<String>>>,
    engine: Engine,
    store: StoreHandle,
    files: Files,
}

fn world(mode: Mode) -> World {
    let files: Files = Arc::new(Mutex::new(BTreeMap::new()));
    files.lock().unwrap().insert(
        "main.c".into(),
        b"#include <stdio.h>\nint main(void){return 0;}\n".to_vec(),
    );
    files.lock().unwrap().insert(
        "CMakeLists.txt".into(),
        b"project(hello C)\nadd_executable(hello main.c)\n".to_vec(),
    );
    let store = StoreHandle(Arc::new(MemStore::default()));
    let seen_python = Arc::new(Mutex::new(None));
    let builder = FakeBuilder {
        seen_python: seen_python.clone(),
        mode,
        store: store.clone(),
        files: files.clone(),
    };
    World {
        seen_python,
        engine: Engine::new(
            Arc::new(MemTrees(files.clone())),
            Arc::new(store.clone()),
            Arc::new(builder),
        ),
        store,
        files,
    }
}

fn confirmed_plan(w: &World) -> ConversionPlan {
    let req = PlanRequest {
        confirm: true,
        ..Default::default()
    };
    w.engine.plan(Path::new("/proj"), &req, true).unwrap().0
}

const DEST: &str = "/proj/.w2a/out/hello.apk";

// ───────────────────────────── Propriétés ─────────────────────────────

#[test]
fn precondition_unconfirmed_plan_is_refused_and_nothing_written() {
    let w = world(Mode::Succeed);
    let (plan, _) = w
        .engine
        .plan(Path::new("/proj"), &PlanRequest::default(), false)
        .unwrap();
    let err = w
        .engine
        .build(Path::new("/proj"), &plan, &BuildRequest::default())
        .err()
        .unwrap();
    assert_eq!(err.code(), "CONFIRMATION_REQUIRED");
    assert!(
        w.store.0.blobs.lock().unwrap().is_empty(),
        "rien ne doit être écrit"
    );
}

#[test]
fn precondition_stale_plan_is_refused() {
    let w = world(Mode::Succeed);
    let plan = confirmed_plan(&w);
    w.files
        .lock()
        .unwrap()
        .insert("main.c".into(), b"int main(void){return 2;}".to_vec());
    let err = w
        .engine
        .build(Path::new("/proj"), &plan, &BuildRequest::default())
        .err()
        .unwrap();
    assert_eq!(err.code(), "PLAN_STALE");
    assert!(!w.store.exists(Path::new(DEST)));
}

#[test]
fn postcondition_success_publishes_and_sources_are_unchanged() {
    let w = world(Mode::Succeed);
    let plan = confirmed_plan(&w);
    let out = w
        .engine
        .build(Path::new("/proj"), &plan, &BuildRequest::default())
        .unwrap();
    assert!(out.error.is_none());
    assert_eq!(out.report.status, Status::Success);
    assert_eq!(w.store.read(Path::new(DEST)).unwrap(), b"NEW-APK");
    assert_eq!(
        out.report.source_fingerprint_after.as_deref(),
        Some(out.report.source_fingerprint_before.as_str())
    );
    assert_eq!(out.report.apk.unwrap().path.replace('\\', "/"), DEST);
    assert!(w.store.exists(&out.report_path), "rapport de build écrit");
}

#[test]
fn postcondition_failure_publishes_nothing() {
    let w = world(Mode::Fail);
    let plan = confirmed_plan(&w);
    let out = w
        .engine
        .build(Path::new("/proj"), &plan, &BuildRequest::default())
        .unwrap();
    assert_eq!(out.error.as_ref().unwrap().code(), "BUILD_STEP_FAILED");
    assert_eq!(out.report.status, Status::Failure);
    assert!(
        !w.store.exists(Path::new(DEST)),
        "aucune APK partielle à la destination"
    );
    assert_eq!(
        out.report.steps.len(),
        2,
        "les preuves de l'échec sont conservées"
    );
}

#[test]
fn postcondition_failure_keeps_previous_apk_intact() {
    let w = world(Mode::Fail);
    w.store.write(Path::new(DEST), b"OLD-APK", true).unwrap();
    let plan = confirmed_plan(&w);
    let req = BuildRequest {
        overwrite: true,
        ..Default::default()
    };
    let out = w.engine.build(Path::new("/proj"), &plan, &req).unwrap();
    assert!(out.error.is_some());
    assert_eq!(w.store.read(Path::new(DEST)).unwrap(), b"OLD-APK");
}

#[test]
fn invariant_sources_modified_during_build_blocks_publication() {
    let w = world(Mode::MutateSources);
    let plan = confirmed_plan(&w);
    let out = w
        .engine
        .build(Path::new("/proj"), &plan, &BuildRequest::default())
        .unwrap();
    assert_eq!(out.error.as_ref().unwrap().code(), "INVARIANT_VIOLATED");
    assert!(!w.store.exists(Path::new(DEST)));
    assert_ne!(
        out.report.source_fingerprint_after.as_deref(),
        Some(out.report.source_fingerprint_before.as_str())
    );
}

#[test]
fn output_outside_project_is_refused_for_remote_callers() {
    let w = world(Mode::Succeed);
    let plan = confirmed_plan(&w);
    let req = BuildRequest {
        output: Some(PathBuf::from("/proj/../etc/evil.apk")),
        ..Default::default()
    };
    let err = w
        .engine
        .build(Path::new("/proj"), &plan, &req)
        .err()
        .unwrap();
    assert_eq!(err.code(), "PATH_OUTSIDE_ROOT");
}

#[test]
fn existing_output_is_not_overwritten_without_flag() {
    let w = world(Mode::Succeed);
    w.store.write(Path::new(DEST), b"OLD-APK", true).unwrap();
    let plan = confirmed_plan(&w);
    let err = w
        .engine
        .build(Path::new("/proj"), &plan, &BuildRequest::default())
        .err()
        .unwrap();
    assert_eq!(err.code(), "OUTPUT_EXISTS");
}

#[test]
fn concurrent_build_is_refused_and_lock_is_released_after() {
    let w = world(Mode::Succeed);
    let plan = confirmed_plan(&w);
    let lock = w.store.lock(Path::new("/proj/.w2a/lock")).unwrap();
    let err = w
        .engine
        .build(Path::new("/proj"), &plan, &BuildRequest::default())
        .err()
        .unwrap();
    assert_eq!(err.code(), "LOCKED");
    drop(lock);
    let out = w
        .engine
        .build(Path::new("/proj"), &plan, &BuildRequest::default())
        .unwrap();
    assert!(out.error.is_none());
    // Liveness : après un build (réussi ou non), le verrou est libre.
    assert!(w.store.0.locks.lock().unwrap().is_empty());
}

#[test]
fn hybrid_method_is_explicitly_unsupported() {
    let w = world(Mode::Succeed);
    let req = PlanRequest {
        method: Some(Method::Hybrid),
        confirm: true,
        ..Default::default()
    };
    let (plan, _) = w.engine.plan(Path::new("/proj"), &req, false).unwrap();
    let err = w
        .engine
        .build(Path::new("/proj"), &plan, &BuildRequest::default())
        .err()
        .unwrap();
    assert_eq!(err.code(), "UNSUPPORTED_CONVERSION");
}

#[test]
fn python_runtime_build_receives_generated_entry_point() {
    let w = world(Mode::Succeed);
    {
        let mut f = w.files.lock().unwrap();
        f.clear();
        f.insert(
            "pyproject.toml".into(),
            b"[project]\nname = \"outil\"\n\n[project.scripts]\noutil = \"outil.cli:main\"\n"
                .to_vec(),
        );
        f.insert(
            "src/outil/cli.py".into(),
            b"def main():\n    print('ok')\n".to_vec(),
        );
    }
    let plan = confirmed_plan(&w);
    assert_eq!(plan.kind, ProjectKind::Python);
    assert_eq!(plan.method, Method::Runtime);
    let out = w
        .engine
        .build(Path::new("/proj"), &plan, &BuildRequest::default())
        .unwrap();
    assert!(out.error.is_none(), "{:?}", out.error);
    let main = w.seen_python.lock().unwrap().clone().expect("python_main");
    assert!(
        main.contains("importlib.import_module(\"outil.cli\")"),
        "{main}"
    );
}

#[test]
fn build_ids_from_outside_cannot_traverse() {
    let w = world(Mode::Succeed);
    for id in ["../../etc", "a/b", "", "x\\y"] {
        assert_eq!(
            w.engine
                .build_report(Path::new("/proj"), id)
                .err()
                .unwrap()
                .code(),
            "NOT_FOUND"
        );
    }
}

#[test]
fn builds_are_listed_newest_first_with_their_status() {
    let w = world(Mode::Succeed);
    let plan = confirmed_plan(&w);
    let req = BuildRequest {
        overwrite: true,
        ..Default::default()
    };
    w.engine.build(Path::new("/proj"), &plan, &req).unwrap();
    let list = w.engine.list_builds(Path::new("/proj")).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].status, Status::Success);
}
