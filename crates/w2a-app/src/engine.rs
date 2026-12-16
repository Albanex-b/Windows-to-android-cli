//! Le moteur : les cas d'usage partagés par le CLI, le serveur MCP et la console web.
//! Il ne connaît le monde extérieur qu'à travers les ports.

use crate::inspect::{self, InspectOptions, Inspection};
use crate::layout;
use crate::ports::{ApkBuilder, BuildJob, DeviceRunner, SourceTree, SourceTreeFactory, Store};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use w2a_domain::build::VerifyReport;
use w2a_domain::build::{BuildReport, StepRecord, BUILD_SCHEMA_VERSION};
use w2a_domain::paths::ensure_within;
use w2a_domain::plan::{check_buildable, make_plan, slug, ConversionPlan, PlanRequest};
use w2a_domain::*;

/// Où une APK peut être publiée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputPolicy {
    /// Chemin libre (CLI : l'utilisateur tape lui-même le chemin).
    Anywhere,
    /// Uniquement sous la racine du projet (MCP, web : chemin fourni par un tiers).
    WithinProject,
}

#[derive(Debug, Clone)]
pub struct BuildRequest {
    pub output: Option<PathBuf>,
    pub overwrite: bool,
    pub policy: OutputPolicy,
}

impl Default for BuildRequest {
    fn default() -> Self {
        BuildRequest {
            output: None,
            overwrite: false,
            policy: OutputPolicy::WithinProject,
        }
    }
}

/// Résultat d'un build **tenté**. `error` est renseigné en cas d'échec ; le rapport,
/// lui, est toujours écrit (preuves de l'échec comprises).
pub struct BuildOutcome {
    pub report: BuildReport,
    pub report_path: PathBuf,
    pub error: Option<W2aError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildSummary {
    pub build_id: String,
    pub status: Status,
    pub label: String,
    pub apk: Option<String>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone)]
pub struct EngineOptions {
    pub inspect: InspectOptions,
    pub step_timeout_s: u64,
}

impl Default for EngineOptions {
    fn default() -> Self {
        EngineOptions {
            inspect: InspectOptions::default(),
            step_timeout_s: 15 * 60,
        }
    }
}

pub struct Engine {
    sources: Arc<dyn SourceTreeFactory>,
    store: Arc<dyn Store>,
    builder: Arc<dyn ApkBuilder>,
    device: Option<Arc<dyn DeviceRunner>>,
    pub options: EngineOptions,
}

pub struct VerifyOutcome {
    pub report: VerifyReport,
    pub report_path: PathBuf,
    pub error: Option<W2aError>,
}

impl Engine {
    pub fn new(
        sources: Arc<dyn SourceTreeFactory>,
        store: Arc<dyn Store>,
        builder: Arc<dyn ApkBuilder>,
    ) -> Self {
        Engine {
            sources,
            store,
            builder,
            device: None,
            options: EngineOptions::default(),
        }
    }

    /// Ajoute l'adaptateur d'exécution sur appareil (phase de vérification).
    pub fn with_device(mut self, device: Arc<dyn DeviceRunner>) -> Self {
        self.device = Some(device);
        self
    }

    /// Phase 4 : installe l'APK d'un build sur un appareil/émulateur, l'exécute et
    /// confronte la transcription à `expect`. Le rapport est écrit dans le dossier du build.
    pub fn verify(
        &self,
        path: &Path,
        build_id: &str,
        expect: Option<&str>,
        timeout_s: u64,
        keys: &[w2a_domain::keys::KeyAction],
    ) -> Result<VerifyOutcome> {
        let build = self.build_report(path, build_id)?;
        let apk = build.apk.clone().ok_or_else(|| W2aError::NotFound {
            what: "APK of build".into(),
            id: build_id.into(),
        })?;
        if build.plan.signing != w2a_domain::plan::Signing::Debug {
            return Err(W2aError::Unsupported {
  what: "verify of a release build".into(),
  reason: "La transcription n'est journalisée que dans les builds debug : vérifiez un build \
    debug du même plan, puis signez en release."
      .into(),
     });
        }
        let device = self
            .device
            .clone()
            .ok_or_else(|| W2aError::ToolchainMissing {
                component: "device runner".into(),
                searched: vec![],
            })?;
        let root = self.project_root(path)?;
        let dir = layout::build_dir(&root, build_id);
        let shot = dir.join("screen.png");
        let started = Instant::now();
        let run = device.run_apk(
            Path::new(&apk.path),
            &build.plan.app_id,
            timeout_s,
            Some(&shot),
            keys,
        );

        let (mut device_info, mut exit_code, mut transcript, mut screenshot) =
            (None, None, Vec::new(), None);
        let mut key_shots = Vec::new();
        let mut error = None;
        match run {
            Ok(r) => {
                device_info = Some(r.device);
                exit_code = r.exit_code;
                transcript = r.transcript;
                screenshot = r.screenshot.map(|p| p.display().to_string());
                key_shots = r
                    .key_shots
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect();
            }
            Err(e) => error = Some(e),
        }
        let expected_found = expect.map(|e| transcript.iter().any(|l| l.contains(e)));
        if error.is_none() && exit_code != Some(0) {
            error = Some(W2aError::BuildStepFailed {
                step: "run on device".into(),
                code: exit_code,
                log: dir.join("verify.json"),
                tail: transcript.join("\n"),
            });
        } else if error.is_none() && expected_found == Some(false) {
            error = Some(W2aError::OutputMismatch {
                expected: expect.unwrap_or_default().to_string(),
            });
        }
        let report = VerifyReport {
     schema_version: BUILD_SCHEMA_VERSION.into(),
     tool: tool_info(),
     status: if error.is_none() { Status::Success } else { Status::Failure },
     build_id: build_id.into(),
     apk: apk.path,
     device: device_info,
     exit_code,
     transcript,
     expected: expect.map(str::to_string),
     expected_found,
     screenshot,
     keys: keys.to_vec(),
     key_shots,
     duration_ms: started.elapsed().as_millis() as u64,
     error: error.as_ref().map(|e| e.to_payload()),
     limits: vec![
  "Un programme qui attend une saisie atteint le délai maximal, sauf si --keys le pilote (ex. --keys UP,SHOT,q).".into(),
  "Un programme TUI qui quitte l'écran alternatif laisse un écran final vide : la preuve visuelle est alors dans les captures SHOT.".into(),
  "La transcription est l'écran final du terminal (2 000 lignes d'historique au plus).".into(),
     ],
 };
        let report_path = dir.join("verify.json");
        self.store
            .write(&report_path, &serde_json::to_vec_pretty(&report)?, true)?;
        Ok(VerifyOutcome {
            report,
            report_path,
            error,
        })
    }

    fn open(&self, path: &Path) -> Result<Box<dyn SourceTree>> {
        self.sources.open(path, self.options.inspect.max_files)
    }

    /// Racine canonique du projet désigné par `path` (dossier ou fichier).
    pub fn project_root(&self, path: &Path) -> Result<PathBuf> {
        Ok(self.open(path)?.root().to_path_buf())
    }

    // ───────────────────────────── Inspection ─────────────────────────────

    pub fn inspect(&self, path: &Path, opts: &InspectOptions) -> Result<Inspection> {
        let tree = self.open(path)?;
        inspect::inspect(tree.as_ref(), opts)
    }

    /// Inspecte puis archive le rapport dans `.w2a/reports/` (seul endroit écrit).
    pub fn inspect_and_archive(
        &self,
        path: &Path,
        opts: &InspectOptions,
    ) -> Result<(Inspection, PathBuf)> {
        let tree = self.open(path)?;
        let ins = inspect::inspect(tree.as_ref(), opts)?;
        let root = tree.root();
        let json = serde_json::to_vec_pretty(&ArchivedReport {
            fingerprint: ins.fingerprint.clone(),
            report: ins.report.clone(),
        })?;
        self.store.write(&layout::report_json(root), &json, true)?;
        self.store.write(
            &layout::report_md(root),
            w2a_domain::report::to_markdown(&ins.report).as_bytes(),
            true,
        )?;
        Ok((ins, layout::report_json(root)))
    }

    /// Dernier rapport archivé (sans relancer l'inspection).
    pub fn latest_report(&self, path: &Path) -> Result<(InspectionReport, String)> {
        let root = self.project_root(path)?;
        let file = layout::report_json(&root);
        if !self.store.exists(&file) {
            return Err(W2aError::NotFound {
                what: "inspection report".into(),
                id: file.display().to_string(),
            });
        }
        let a: ArchivedReport = serde_json::from_slice(&self.store.read(&file)?)?;
        Ok((a.report, a.fingerprint))
    }

    // ───────────────────────────── Plan ─────────────────────────────

    /// Ré-inspecte (pour lier le plan à l'état actuel des sources), valide les choix,
    /// et enregistre le plan dans `.w2a/plan.json` si `save`.
    pub fn plan(
        &self,
        path: &Path,
        req: &PlanRequest,
        save: bool,
    ) -> Result<(ConversionPlan, Inspection)> {
        let tree = self.open(path)?;
        let ins = inspect::inspect(tree.as_ref(), &self.options.inspect)?;
        let plan = make_plan(&ins.report, &ins.fingerprint, req)?;
        if save {
            self.store.write(
                &layout::plan_json(tree.root()),
                &serde_json::to_vec_pretty(&plan)?,
                true,
            )?;
        }
        Ok((plan, ins))
    }

    pub fn saved_plan(&self, path: &Path) -> Result<ConversionPlan> {
        let root = self.project_root(path)?;
        let file = layout::plan_json(&root);
        if !self.store.exists(&file) {
            return Err(W2aError::NotFound {
                what: "plan".into(),
                id: file.display().to_string(),
            });
        }
        Ok(serde_json::from_slice(&self.store.read(&file)?)?)
    }

    // ───────────────────────────── Build ─────────────────────────────

    /// Construit l'APK décrite par `plan`.
    ///
    /// Les préconditions (confirmation, plan à jour, méthode construisible, sortie
    /// autorisée, outils présents) sont vérifiées **avant** toute écriture : leur échec
    /// renvoie `Err` et ne laisse aucune trace. Une fois le build lancé, le résultat est
    /// toujours un `BuildOutcome` avec son rapport écrit sur disque.
    pub fn build(
        &self,
        path: &Path,
        plan: &ConversionPlan,
        req: &BuildRequest,
    ) -> Result<BuildOutcome> {
        let max_bytes = self.options.inspect.max_file_bytes;
        let tree = self.open(path)?;
        let root = tree.root().to_path_buf();
        let fp_before = inspect::fingerprint(tree.as_ref(), max_bytes);
        check_buildable(plan, &fp_before)?;
        check_method_buildable(plan)?;
        // Précondition comme les autres : une cible Python introuvable échoue sans trace.
        let python_main = python_main(tree.as_ref(), plan)?;

        let dest = match &req.output {
            Some(p) => p.clone(),
            None => layout::out_dir(&root).join(format!("{}.apk", slug(&plan.label))),
        };
        let dest = match req.policy {
            OutputPolicy::Anywhere => dest,
            OutputPolicy::WithinProject => ensure_within(&root, &dest)?,
        };
        if self.store.exists(&dest) && !req.overwrite {
            return Err(W2aError::OutputExists(dest));
        }
        self.builder.check_toolchain(plan)?;

        let _lock = self.store.lock(&layout::lock_file(&root))?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let build_id = layout::build_id(now.as_secs(), now.subsec_nanos());
        let build_dir = layout::build_dir(&root, &build_id);
        let work_dir = build_dir.join("work");
        let logs_dir = build_dir.join("logs");
        let source_copy = work_dir.join("src");
        for d in [&work_dir, &logs_dir, &source_copy] {
            self.store.create_dir_all(d)?;
        }

        let started = Instant::now();
        let mut steps: Vec<StepRecord> = Vec::new();
        let files: Vec<String> = tree.listing().files.iter().map(|f| f.rel.clone()).collect();
        let (compile_units, include_dirs) = c_sources(tree.as_ref(), plan);

        let result = self
            .store
            .copy_tree(&root, &files, &source_copy)
            .and_then(|_| {
                let job = BuildJob {
                    plan,
                    source_copy: source_copy.clone(),
                    compile_units,
                    include_dirs,
                    python_main,
                    work_dir: work_dir.clone(),
                    logs_dir: logs_dir.clone(),
                    step_timeout_s: self.options.step_timeout_s,
                };
                self.builder.build(&job, &mut steps)
            });

        // Invariant : les sources sont identiques avant et après (nouveau parcours complet).
        let fp_after = self
            .open(&root)
            .map(|t| inspect::fingerprint(t.as_ref(), max_bytes))
            .ok();

        let mut apk_info = None;
        let error = match result {
            Err(e) => Some(e),
            Ok(_) if fp_after.as_deref() != Some(fp_before.as_str()) => {
                Some(W2aError::InvariantViolated(
                    "project sources changed during the build; the APK was not published".into(),
                ))
            }
            Ok(built) => match self.store.publish(&built.path, &dest, req.overwrite) {
                Ok(()) => {
                    let mut info = built.info;
                    info.path = dest.display().to_string();
                    apk_info = Some(info);
                    None
                }
                Err(e) => Some(e),
            },
        };

        let mut limits = vec![
            "Le binaire est compilé pour Android mais n'est pas exécuté pendant le build : \
      lancez `w2a verify` (émulateur) pour une preuve d'exécution."
                .to_string(),
        ];
        if plan.rendering == Rendering::Gui {
            limits.push("Rendu gui demandé : l'APK utilise le terminal tui (gabarit Compose non construit).".into());
        }
        if plan.signing == plan::Signing::Debug {
            limits
                .push("Signature debug : à ne pas distribuer (utilisez --signing release).".into());
        }

        let report = BuildReport {
            schema_version: BUILD_SCHEMA_VERSION.into(),
            tool: tool_info(),
            build_id: build_id.clone(),
            status: if error.is_none() {
                Status::Success
            } else {
                Status::Failure
            },
            plan: plan.clone(),
            apk: apk_info,
            steps,
            source_fingerprint_before: fp_before,
            source_fingerprint_after: fp_after,
            started_at_unix: now.as_secs(),
            duration_ms: started.elapsed().as_millis() as u64,
            error: error.as_ref().map(|e| e.to_payload()),
            limits,
        };
        let report_path = build_dir.join("build.json");
        self.store
            .write(&report_path, &serde_json::to_vec_pretty(&report)?, true)?;
        self.store.write(
            &build_dir.join("build.md"),
            w2a_domain::build::build_to_markdown(&report).as_bytes(),
            true,
        )?;
        Ok(BuildOutcome {
            report,
            report_path,
            error,
        })
    }

    pub fn list_builds(&self, path: &Path) -> Result<Vec<BuildSummary>> {
        let root = self.project_root(path)?;
        let mut ids = self.store.list_dir(&layout::builds_dir(&root))?;
        ids.sort();
        ids.reverse();
        let mut out = Vec::new();
        for id in ids {
            if let Ok(r) = self.build_report(&root, &id) {
                out.push(BuildSummary {
                    build_id: r.build_id,
                    status: r.status,
                    label: r.plan.label,
                    apk: r.apk.map(|a| a.path),
                    duration_ms: r.duration_ms,
                });
            }
        }
        Ok(out)
    }

    pub fn build_report(&self, path: &Path, build_id: &str) -> Result<BuildReport> {
        // L'identifiant vient de l'extérieur (MCP, web) : pas de séparateur ni de « .. ».
        if build_id.is_empty()
            || !build_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err(W2aError::NotFound {
                what: "build".into(),
                id: build_id.into(),
            });
        }
        let root = self.project_root(path)?;
        let file = layout::build_dir(&root, build_id).join("build.json");
        if !self.store.exists(&file) {
            return Err(W2aError::NotFound {
                what: "build".into(),
                id: build_id.into(),
            });
        }
        Ok(serde_json::from_slice(&self.store.read(&file)?)?)
    }
}

#[derive(Serialize, Deserialize)]
struct ArchivedReport {
    fingerprint: String,
    report: InspectionReport,
}

fn check_method_buildable(plan: &ConversionPlan) -> Result<()> {
    match plan.method {
        Method::Ndk => Ok(()),
        Method::Runtime if plan.kind == ProjectKind::Python => Ok(()),
 Method::Runtime => Err(W2aError::Unsupported {
     what: format!("runtime build for {}", plan.kind.as_str()),
     reason: "Seul le runtime Python (CPython officiel pour Android) est construit par \
       w2a build ; Node n'est pas encore pris en charge : voir docs/user-guide.md, \
       section « Méthode runtime »."
  .into(),
        }),
 Method::Hybrid => Err(W2aError::Unsupported {
     what: "hybrid build".into(),
     reason: "La méthode hybrid produit une analyse et un plan de réécriture assistée, pas d'APK : \
       sans code source, utilisez `w2a reconstruct init <exe>` (REA + tests différentiels, voir \
       docs/migration-exe.md), puis construisez l'espace reconstruit avec la méthode ndk."
  .into(),
 }),
    }
}

/// Méthode runtime Python : point d'entrée généré à partir de la cible du plan,
/// retrouvée par la même inspection que le rapport.
fn python_main(tree: &dyn SourceTree, plan: &ConversionPlan) -> Result<Option<String>> {
    if !(plan.method == Method::Runtime && plan.kind == ProjectKind::Python) {
        return Ok(None);
    }
    let ins = inspect::inspect(tree, &InspectOptions::default())?;
    let target = ins
        .report
        .targets
        .iter()
        .find(|t| t.name == plan.target)
        .ok_or_else(|| {
            W2aError::InvalidPlan(format!(
                "cible Python « {} » introuvable dans le projet (relancez w2a plan)",
                plan.target
            ))
        })?;
    let entry = w2a_domain::python::entry_for(target)?;
    Ok(Some(w2a_domain::python::bootstrap(&entry, &plan.target)))
}

/// Unités de compilation C/C++ : tous les fichiers sources, sauf les points d'entrée
/// des **autres** cibles du projet. En-têtes : chaque dossier contenant un .h/.hpp.
fn c_sources(tree: &dyn SourceTree, plan: &ConversionPlan) -> (Vec<String>, Vec<String>) {
    if !matches!(plan.kind, ProjectKind::C | ProjectKind::Cpp) {
        return (Vec::new(), Vec::new());
    }
    let files = &tree.listing().files;
    let is_unit = |e: &str| matches!(e, "c" | "cc" | "cpp" | "cxx");
    let mut units: Vec<String> = files
        .iter()
        .filter(|f| f.extension_lower().as_deref().is_some_and(is_unit))
        .map(|f| f.rel.clone())
        .collect();
    // Exclure les fichiers qui contiennent un autre `main` que celui de la cible : on
    // relit les points d'entrée via une inspection légère (aucun coût disque en plus
    // sur les petits projets, et c'est la même règle que le rapport).
    if units.len() > 1 {
        if let Ok(ins) = inspect::inspect(tree, &InspectOptions::default()) {
            let target_file = ins
                .report
                .targets
                .iter()
                .find(|t| t.name == plan.target)
                .map(|t| t.entry.file.clone());
            let other_entries: Vec<String> = ins
                .report
                .targets
                .iter()
                .filter(|t| t.name != plan.target && Some(&t.entry.file) != target_file.as_ref())
                .map(|t| t.entry.file.clone())
                .collect();
            units.retain(|u| !other_entries.contains(u));
        }
    }
    let mut dirs: Vec<String> = files
        .iter()
        .filter(|f| {
            matches!(
                f.extension_lower().as_deref(),
                Some("h" | "hpp" | "hh" | "hxx")
            )
        })
        .map(|f| {
            f.rel
                .rsplit_once('/')
                .map(|(d, _)| d.to_string())
                .unwrap_or_else(|| ".".into())
        })
        .collect();
    dirs.push(".".into());
    dirs.sort();
    dirs.dedup();
    (units, dirs)
}
