//! `w2a` — interface en ligne de commande.
//!
//! Phases explicites : `inspect` → `plan` → `build` → `verify`. Rien n'est construit
//! sans confirmation (`--yes`, ou un plan déjà confirmé).
//!
//! Codes de sortie : 0 succès, 2 usage, 3 entrée invalide, 4 type de projet inconnu,
//! 5 sortie existante, 6 confirmation/plan périmé/non supporté, 7 outil manquant,
//! 8 étape de build en échec, 9 verrou, 10 E/S, 11 sérialisation, 12 invariant violé.

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use w2a_core::plan::{Abi, ConversionPlan, PlanRequest, Signing};
use w2a_core::reconstruct::{CaseComparison, ReaReadiness};
use w2a_core::*;

#[derive(Parser)]
#[command(
    name = "w2a",
    version,
    about = "Convertit un programme Windows en ligne de commande en APK Android autonome.",
    long_about = "Convertit un programme Windows en ligne de commande en APK Android autonome.\n\
 Phases explicites : inspect → plan → build → verify. Rien n'est construit sans validation."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Analyse un projet (lecture seule) et produit un rapport avec preuves.
    Inspect(InspectArgs),
    /// Valide les choix de conversion et enregistre le plan (.w2a/plan.json).
    Plan(PlanArgs),
    /// Construit, signe et vérifie l'APK décrite par le plan.
    Build(BuildArgs),
    /// Installe l'APK d'un build sur un émulateur/appareil et vérifie son exécution.
    Verify(VerifyArgs),
    /// Liste les builds d'un projet (le plus récent d'abord).
    Builds(PathArg),
    /// Vérifie la chaîne d'outils Android (SDK, NDK, JDK, adb).
    Doctor,
    /// Porte un programme console Windows sans code source : REA + tests différentiels.
    #[command(subcommand)]
    Reconstruct(ReconstructCmd),
    /// Ouvre la console web locale (http://127.0.0.1:<port>).
    #[cfg(feature = "web")]
    Ui {
        /// Port d'écoute (boucle locale uniquement).
        #[arg(long, default_value_t = 7878)]
        port: u16,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    /// Résumé lisible (Markdown).
    Markdown,
    /// Document complet structuré.
    Json,
}

#[derive(Args)]
struct PathArg {
    /// Dossier du projet.
    path: PathBuf,
    #[arg(long, value_enum, default_value_t = Format::Markdown)]
    format: Format,
}

#[derive(Args)]
struct InspectArgs {
    /// Dossier du projet ou fichier source/binaire unique.
    path: PathBuf,
    /// Écrit le rapport dans ce fichier (.md → Markdown, sinon JSON).
    #[arg(short, long)]
    output: Option<PathBuf>,
    #[arg(long, value_enum, default_value_t = Format::Markdown)]
    format: Format,
    /// Impose le type de projet : c, cpp, rust, go, python, node, pe.
    #[arg(long = "type", value_name = "TYPE")]
    force_type: Option<String>,
    /// Autorise l'écrasement du fichier de sortie.
    #[arg(long)]
    force: bool,
    /// Archive aussi le rapport dans <projet>/.w2a/reports/.
    #[arg(long)]
    archive: bool,
    #[arg(long, default_value_t = 20_000)]
    max_files: usize,
}

#[derive(Args)]
struct PlanArgs {
    path: PathBuf,
    /// ndk | runtime | hybrid (défaut : recommandation du rapport).
    #[arg(long)]
    method: Option<String>,
    /// raw | ansi | tui | gui (défaut : recommandation du rapport).
    #[arg(long)]
    rendering: Option<String>,
    /// Cible à convertir (voir la section Cibles du rapport).
    #[arg(long)]
    target: Option<String>,
    /// ABI, séparées par des virgules (défaut : arm64-v8a,x86_64).
    #[arg(long, value_delimiter = ',')]
    abi: Option<Vec<String>>,
    /// Permission Android (répétable) : INTERNET, ACCESS_NETWORK_STATE, WAKE_LOCK, VIBRATE, POST_NOTIFICATIONS.
    #[arg(long = "permission")]
    permissions: Option<Vec<String>>,
    /// Aucune permission, même si le rapport en recommande.
    #[arg(long, conflicts_with = "permissions")]
    no_permissions: bool,
    #[arg(long, value_enum, default_value_t = SigningArg::Debug)]
    signing: SigningArg,
    #[arg(long)]
    app_id: Option<String>,
    #[arg(long)]
    label: Option<String>,
    /// Argument passé au programme à chaque lancement (répétable).
    #[arg(long = "arg", allow_hyphen_values = true)]
    args: Vec<String>,
    #[arg(long)]
    version_name: Option<String>,
    #[arg(long)]
    version_code: Option<u32>,
    /// Confirme le plan (sinon il est enregistré non confirmé).
    #[arg(long)]
    yes: bool,
    /// Copie le plan dans ce fichier en plus de .w2a/plan.json.
    #[arg(short, long)]
    output: Option<PathBuf>,
    #[arg(long)]
    force: bool,
    #[arg(long, value_enum, default_value_t = Format::Markdown)]
    format: Format,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum SigningArg {
    Debug,
    Release,
}

#[derive(Args)]
struct BuildArgs {
    path: PathBuf,
    /// Plan à utiliser (défaut : <projet>/.w2a/plan.json).
    #[arg(long)]
    plan: Option<PathBuf>,
    /// Chemin de l'APK (défaut : <projet>/.w2a/out/<label>.apk).
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Écrase une APK existante à la destination.
    #[arg(long)]
    force: bool,
    /// Confirme le build même si le plan ne l'est pas.
    #[arg(long)]
    yes: bool,
    /// Délai maximal par étape, en secondes.
    #[arg(long, default_value_t = 900)]
    timeout: u64,
    #[arg(long, value_enum, default_value_t = Format::Markdown)]
    format: Format,
}

#[derive(Args)]
struct VerifyArgs {
    path: PathBuf,
    /// Identifiant du build (défaut : le plus récent réussi).
    #[arg(long)]
    build: Option<String>,
    /// Texte qui doit apparaître dans la sortie du programme.
    #[arg(long)]
    expect: Option<String>,
    /// Touches à envoyer après le lancement, séparées par des virgules :
    /// UP, DOWN, LEFT, RIGHT, ENTER, TAB, SPACE, ESC, BACKSPACE, SHOT (capture),
    /// WAIT:<ms>, ou du texte simple (`q`, `text:up`). Ex. : --keys UP,UP,SHOT,q
    #[arg(long, value_delimiter = ',')]
    keys: Vec<String>,
    #[arg(long, default_value_t = 90)]
    timeout: u64,
    /// Compare la sortie à ce cas de référence (`path` = espace de reconstruction).
    #[arg(long)]
    reference_case: Option<String>,
    #[arg(long, value_enum, default_value_t = Format::Markdown)]
    format: Format,
}

#[derive(Subcommand)]
enum ReconstructCmd {
    /// REA est-il installé ? État de l'espace de travail (binaire ou espace).
    Status {
        /// Binaire .exe ou espace de travail (facultatif).
        path: Option<PathBuf>,
        #[arg(long, value_enum, default_value_t = Format::Markdown)]
        format: Format,
    },
    /// Crée l'espace de travail (<nom>.w2a-src) : manifeste, consignes, src/.
    Init {
        /// Binaire Windows console (.exe) dont on n'a pas le code source.
        exe: PathBuf,
        /// Dossier de l'espace (défaut : à côté du binaire).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Réinitialise un espace existant (les cas capturés sont perdus).
        #[arg(long)]
        force: bool,
        #[arg(long, value_enum, default_value_t = Format::Markdown)]
        format: Format,
    },
    /// Lance le binaire d'origine sur ce PC et enregistre sa sortie (cas de référence).
    Capture {
        workspace: PathBuf,
        /// Nom du cas : A-Z a-z 0-9 _ - (remplace un cas de même nom).
        #[arg(long)]
        name: String,
        /// Argument passé au programme (répétable).
        #[arg(long = "arg", allow_hyphen_values = true)]
        args: Vec<String>,
        /// Entrée standard (texte ; `\n` pour un retour à la ligne).
        #[arg(long, conflicts_with = "stdin_file")]
        stdin: Option<String>,
        /// Entrée standard lue dans un fichier.
        #[arg(long)]
        stdin_file: Option<PathBuf>,
        #[arg(long, default_value_t = 30)]
        timeout: u64,
        /// Autorise l'exécution du binaire sur ce PC (aucun bac à sable).
        #[arg(long)]
        allow_host_run: bool,
        #[arg(long, value_enum, default_value_t = Format::Markdown)]
        format: Format,
    },
    /// Lance le programme reconstruit (compilé pour Windows) sur chaque cas et compare.
    Compare {
        workspace: PathBuf,
        /// Exécutable reconstruit pour l'hôte.
        #[arg(long)]
        candidate: PathBuf,
        #[arg(long, default_value_t = 30)]
        timeout: u64,
        #[arg(long)]
        allow_host_run: bool,
        #[arg(long, value_enum, default_value_t = Format::Markdown)]
        format: Format,
    },
}

impl ReconstructCmd {
    fn format(&self) -> Format {
        match self {
            ReconstructCmd::Status { format, .. }
            | ReconstructCmd::Init { format, .. }
            | ReconstructCmd::Capture { format, .. }
            | ReconstructCmd::Compare { format, .. } => *format,
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = match &cli.command {
        Command::Inspect(a) => a.format == Format::Json,
        Command::Plan(a) => a.format == Format::Json,
        Command::Build(a) => a.format == Format::Json,
        Command::Verify(a) => a.format == Format::Json,
        Command::Builds(a) => a.format == Format::Json,
        Command::Doctor => false,
        Command::Reconstruct(c) => c.format() == Format::Json,
        #[cfg(feature = "web")]
        Command::Ui { .. } => false,
    };
    let result = match cli.command {
        Command::Inspect(a) => run_inspect(a),
        Command::Plan(a) => run_plan(a),
        Command::Build(a) => run_build(a),
        Command::Verify(a) => run_verify(a),
        Command::Builds(a) => run_builds(a),
        Command::Doctor => run_doctor(),
        Command::Reconstruct(c) => run_reconstruct(c),
        #[cfg(feature = "web")]
        Command::Ui { port } => run_ui(port),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            report_error(&err, json);
            ExitCode::from(err.exit_code() as u8)
        }
    }
}

fn to_json<T: serde::Serialize>(v: &T) -> Result<String> {
    Ok(serde_json::to_string_pretty(v)?)
}

// ───────────────────────────── inspect ─────────────────────────────

fn run_inspect(args: InspectArgs) -> Result<()> {
    let force_kind = args
        .force_type
        .as_deref()
        .map(str::parse::<ProjectKind>)
        .transpose()?;
    let mut engine = engine();
    engine.options.inspect.max_files = args.max_files;
    let opts = InspectOptions {
        force_kind,
        max_files: args.max_files,
        ..Default::default()
    };
    let ins = if args.archive {
        let (ins, path) = engine.inspect_and_archive(&args.path, &opts)?;
        eprintln!("Rapport archivé : {}", path.display());
        ins
    } else {
        engine.inspect(&args.path, &opts)?
    };
    let report = &ins.report;

    if let Some(out) = &args.output {
        let is_md = out
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md"));
        let bytes = if is_md {
            report::to_markdown(report).into_bytes()
        } else {
            to_json(report)?.into_bytes()
        };
        write_atomic(out, &bytes, args.force)?;
        eprintln!("Rapport écrit : {}", out.display());
    }
    match args.format {
        Format::Json => println!("{}", to_json(report)?),
        Format::Markdown if args.output.is_none() => print!("{}", report::to_markdown(report)),
        Format::Markdown => {
            let c = &report.compatibility;
            println!(
  "{} ({}) — score {}/100, {} blocker(s), {} warning(s) — méthode recommandée : {}, rendu : {}",
  report.metadata.project_name,
  report.metadata.primary_kind,
  c.score,
  c.blockers,
  c.warnings,
  report.recommendation.method.as_str(),
  report.recommendation.rendering.as_str()
     );
        }
    }
    Ok(())
}

// ───────────────────────────── plan ─────────────────────────────

fn run_plan(a: PlanArgs) -> Result<()> {
    let abis = a
        .abi
        .as_ref()
        .map(|v| {
            v.iter()
                .map(|s| s.parse::<Abi>())
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?;
    let req = PlanRequest {
        method: a.method.as_deref().map(str::parse).transpose()?,
        rendering: a.rendering.as_deref().map(str::parse).transpose()?,
        target: a.target.clone(),
        abis,
        permissions: if a.no_permissions {
            Some(vec![])
        } else {
            a.permissions.clone()
        },
        signing: Some(match a.signing {
            SigningArg::Debug => Signing::Debug,
            SigningArg::Release => Signing::Release,
        }),
        app_id: a.app_id.clone(),
        label: a.label.clone(),
        version_name: a.version_name.clone(),
        version_code: a.version_code,
        args: a.args.clone(),
        confirm: a.yes,
    };
    let engine = engine();
    let (plan, _) = engine.plan(&a.path, &req, true)?;
    if let Some(out) = &a.output {
        write_atomic(out, to_json(&plan)?.as_bytes(), a.force)?;
    }
    match a.format {
        Format::Json => println!("{}", to_json(&plan)?),
        Format::Markdown => print_plan(&plan),
    }
    let root = engine.project_root(&a.path)?;
    eprintln!("Plan enregistré : {}", layout::plan_json(&root).display());
    if !plan.confirmed {
        eprintln!(
            "Plan NON confirmé : relisez-le, puis relancez avec --yes (ou `w2a build --yes`)."
        );
    }
    Ok(())
}

fn print_plan(p: &ConversionPlan) {
    println!("# Plan de conversion — {}\n", p.label);
    println!("- Cible        : {} ({})", p.target, p.kind);
    println!(
        "- Application  : {} v{} ({})",
        p.app_id, p.version_name, p.version_code
    );
    println!("- Méthode      : {}", p.method.as_str());
    println!("- Rendu        : {}", p.rendering.as_str());
    println!(
        "- ABI   : {}",
        p.abis
            .iter()
            .map(|a| a.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!(
        "- Permissions  : {}",
        if p.permissions.is_empty() {
            "aucune".to_string()
        } else {
            p.permissions.join(", ")
        }
    );
    println!("- Signature    : {:?}", p.signing);
    if !p.args.is_empty() {
        println!("- Arguments    : {}", p.args.join(" "));
    }
    println!("- Sources      : {}", p.source_fingerprint);
    println!(
        "- Confirmé     : {}",
        if p.confirmed { "oui" } else { "non" }
    );
    for w in &p.warnings {
        println!("  ⚠ {w}");
    }
}

// ───────────────────────────── build ─────────────────────────────

fn run_build(a: BuildArgs) -> Result<()> {
    let mut engine = engine();
    engine.options.step_timeout_s = a.timeout;
    let mut plan: ConversionPlan = match &a.plan {
        Some(file) => {
            let bytes = std::fs::read(file).map_err(|e| W2aError::io(file, e))?;
            serde_json::from_slice(&bytes)?
        }
        None => engine.saved_plan(&a.path)?,
    };
    if a.yes {
        plan.confirmed = true;
    }
    let req = BuildRequest {
        output: a.output.clone(),
        overwrite: a.force,
        policy: OutputPolicy::Anywhere,
    };
    eprintln!(
        "Build de {} ({}, {}) …",
        plan.label,
        plan.method.as_str(),
        plan.rendering.as_str()
    );
    let outcome = engine.build(&a.path, &plan, &req)?;
    match a.format {
        Format::Json => println!("{}", to_json(&outcome.report)?),
        Format::Markdown => print!("{}", build::build_to_markdown(&outcome.report)),
    }
    eprintln!("Rapport de build : {}", outcome.report_path.display());
    match outcome.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

// ───────────────────────────── verify ─────────────────────────────

fn run_verify(a: VerifyArgs) -> Result<()> {
    let engine = engine();
    let build_id = match a.build {
        Some(id) => id,
        None => engine
            .list_builds(&a.path)?
            .into_iter()
            .find(|b| b.status == Status::Success)
            .map(|b| b.build_id)
            .ok_or_else(|| W2aError::NotFound {
                what: "successful build".into(),
                id: a.path.display().to_string(),
            })?,
    };
    eprintln!("Vérification du build {build_id} sur appareil …");
    let keys = w2a_core::keys::parse_keys(&a.keys)?;
    let out = engine.verify(&a.path, &build_id, a.expect.as_deref(), a.timeout, &keys)?;
    match a.format {
        Format::Json => println!("{}", to_json(&out.report)?),
        Format::Markdown => {
            let r = &out.report;
            println!("# Vérification — build {}\n", r.build_id);
            if let Some(d) = &r.device {
                println!("- Appareil : {} ({}, API {})", d.serial, d.abi, d.sdk);
            }
            println!("- Code de sortie : {:?}", r.exit_code);
            if let (Some(e), Some(f)) = (&r.expected, r.expected_found) {
                println!(
                    "- Texte attendu « {e} » : {}",
                    if f { "trouvé" } else { "ABSENT" }
                );
            }
            if let Some(s) = &r.screenshot {
                println!("- Capture : {s}");
            }
            for (i, s) in r.key_shots.iter().enumerate() {
                println!("- Capture SHOT {} : {s}", i + 1);
            }
            println!("\nSortie du programme :\n");
            for l in &r.transcript {
                println!("    {l}");
            }
        }
    }
    if let Some(e) = out.error {
        return Err(e);
    }
    if let Some(case) = &a.reference_case {
        let cmp = reconstructor().compare_transcript(
            &a.path,
            case,
            &out.report.transcript,
            out.report.exit_code,
        )?;
        match a.format {
            Format::Json => println!("{}", to_json(&cmp)?),
            Format::Markdown => print_comparisons(std::slice::from_ref(&cmp)),
        }
        if !cmp.ok {
            return Err(W2aError::OutputMismatch {
                expected: format!("sortie du cas de référence « {case} »"),
            });
        }
    }
    Ok(())
}

// ───────────────────────────── reconstruct ─────────────────────────────

fn read_stdin_arg(text: Option<String>, file: Option<PathBuf>) -> Result<String> {
    match (text, file) {
        (Some(t), _) => Ok(t.replace("\\n", "\n")),
        (None, Some(f)) => std::fs::read_to_string(&f).map_err(|e| W2aError::io(&f, e)),
        (None, None) => Ok(String::new()),
    }
}

fn print_readiness(r: &ReaReadiness) {
    println!("## REA : {}\n", if r.ready { "prêt" } else { "incomplet" });
    for t in &r.tools {
        println!(
            "- {} {} {}",
            if t.found { "✔" } else { "✗" },
            t.kind.label(),
            t.location.as_deref().unwrap_or("")
        );
    }
    if !r.engines.is_empty() {
        println!("- Moteurs utilisables : {}", r.engines.join(", "));
    }
    for m in &r.missing {
        println!("- Manque : {m}");
    }
    for n in &r.notes {
        println!("- Note : {n}");
    }
}

fn print_comparisons(list: &[CaseComparison]) {
    let ok = list.iter().filter(|c| c.ok).count();
    println!("\n## Comparaison : {ok}/{} cas identiques\n", list.len());
    for c in list {
        let mark = if c.ok { "✔" } else { "✗" };
        print!("- {mark} `{}`", c.name);
        if !c.exit_ok {
            print!(
                " — code de sortie {:?} au lieu de {:?}",
                c.exit_actual, c.exit_expected
            );
        }
        if let Some(m) = &c.first_mismatch {
            print!(
                " — ligne {} : attendu « {} », obtenu « {} »",
                m.line,
                m.expected,
                m.actual.as_deref().unwrap_or("<absente>")
            );
        }
        println!();
    }
}

fn run_reconstruct(cmd: ReconstructCmd) -> Result<()> {
    let rc = reconstructor();
    match cmd {
        ReconstructCmd::Status { path, format } => {
            let st = match &path {
                Some(p) => rc.status(p)?,
                None => ReconstructStatus {
                    readiness: rc.readiness(),
                    workspace: None,
                    manifest: None,
                    verify_keys: Vec::new(),
                },
            };
            if format == Format::Json {
                println!("{}", to_json(&st)?);
                return Ok(());
            }
            print_readiness(&st.readiness);
            match (&st.workspace, &st.manifest) {
                (Some(ws), Some(m)) => {
                    println!("\n## Espace : {}\n", ws.display());
                    println!(
                        "- Binaire : {} (SHA-256 {})",
                        m.original.path, m.original.sha256
                    );
                    println!("- Cas capturés : {}", m.cases.len());
                    for (name, keys) in &st.verify_keys {
                        match keys {
                            Some(k) => println!(
           "  - `{name}` : w2a verify \"{}\" --reference-case {name} --keys {}",
    ws.display(),
    k.join(",")
       ),
                            None => println!(
    "  - `{name}` : entrée non rejouable par --keys (caractères spéciaux)"
       ),
                        }
                    }
                }
                _ if path.is_some() => {
                    println!(
                        "\nAucun espace de reconstruction : w2a reconstruct init <binaire.exe>"
                    )
                }
                _ => {}
            }
            Ok(())
        }
        ReconstructCmd::Init {
            exe,
            out,
            force,
            format,
        } => {
            let o = rc.init(&exe, out.as_deref(), force)?;
            if format == Format::Json {
                println!("{}", to_json(&o)?);
                return Ok(());
            }
            println!("Espace de reconstruction : {}", o.workspace.display());
            println!(
                "- Binaire : {} ({} octets, SHA-256 {})",
                o.manifest.original.file_name, o.manifest.original.size, o.manifest.original.sha256
            );
            println!(
                "- Consignes : {}",
                o.workspace.join(reconstruct::BRIEF_FILE).display()
            );
            print_readiness(&o.manifest.readiness);
            Ok(())
        }
        ReconstructCmd::Capture {
            workspace,
            name,
            args,
            stdin,
            stdin_file,
            timeout,
            allow_host_run,
            format,
        } => {
            let input = read_stdin_arg(stdin, stdin_file)?;
            let case = rc.capture(&workspace, &name, &args, &input, timeout, allow_host_run)?;
            if format == Format::Json {
                println!("{}", to_json(&case)?);
                return Ok(());
            }
            let lines = reconstruct::normalize_lines(&case.stdout);
            println!(
                "Cas « {} » capturé : code {:?}, {} ligne(s) de sortie\n",
                case.name,
                case.exit_code,
                lines.len()
            );
            for l in lines {
                println!("    {l}");
            }
            Ok(())
        }
        ReconstructCmd::Compare {
            workspace,
            candidate,
            timeout,
            allow_host_run,
            format,
        } => {
            let list = rc.compare_candidate(&workspace, &candidate, timeout, allow_host_run)?;
            match format {
                Format::Json => println!("{}", to_json(&list)?),
                Format::Markdown => print_comparisons(&list),
            }
            match list.iter().find(|c| !c.ok) {
                Some(c) => Err(W2aError::OutputMismatch {
                    expected: format!("sortie du cas de référence « {} »", c.name),
                }),
                None => Ok(()),
            }
        }
    }
}

#[cfg(feature = "web")]
fn run_ui(port: u16) -> Result<()> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let io_err = |e| W2aError::io(Path::new("127.0.0.1"), e);
    let listener = w2a_web::bind(addr).map_err(io_err)?;
    eprintln!("Console w2a : http://{addr}/  (Ctrl+C pour arrêter)");
    w2a_web::serve(listener).map_err(io_err)
}

fn run_builds(a: PathArg) -> Result<()> {
    let list = engine().list_builds(&a.path)?;
    match a.format {
        Format::Json => println!("{}", to_json(&list)?),
        Format::Markdown => {
            if list.is_empty() {
                println!("Aucun build.");
            }
            for b in list {
                println!(
                    "{}  {:<8}  {:<20}  {} ms  {}",
                    b.build_id,
                    format!("{:?}", b.status).to_lowercase(),
                    b.label,
                    b.duration_ms,
                    b.apk.unwrap_or_default()
                );
            }
        }
    }
    Ok(())
}

fn run_doctor() -> Result<()> {
    let tc = sdk::locate()?;
    for line in tc.summary() {
        println!("✔ {line}");
    }
    let adb = tc
        .sdk
        .join("platform-tools")
        .join(format!("adb{}", sdk::EXE));
    match std::process::Command::new(&adb).arg("devices").output() {
        Ok(o) => {
            let devices: Vec<String> = String::from_utf8_lossy(&o.stdout)
                .lines()
                .skip(1)
                .filter(|l| l.ends_with("\tdevice"))
                .map(|l| l.replace('\t', " "))
                .collect();
            if devices.is_empty() {
                println!("• adb : aucun appareil (w2a verify nécessite un émulateur démarré)");
            } else {
                println!("✔ appareils : {}", devices.join(", "));
            }
        }
        Err(_) => println!("• adb introuvable ({})", adb.display()),
    }
    let _ = Path::new(".");
    Ok(())
}

fn report_error(err: &W2aError, json: bool) {
    if json {
        // Sur stdout pour que l'appelant n'ait qu'un flux JSON à lire.
        match serde_json::to_string_pretty(
            &serde_json::json!({ "status": "failure", "error": err.to_payload() }),
        ) {
            Ok(s) => println!("{s}"),
            Err(_) => eprintln!("erreur [{}] : {err}", err.code()),
        }
    } else {
        eprintln!("erreur [{}] : {err}", err.code());
        if let W2aError::BuildStepFailed { tail, .. } = err {
            if !tail.is_empty() {
                eprintln!("--- fin du journal ---\n{tail}\n---");
            }
        }
        if let Some(r) = err.remediation() {
            eprintln!("  → {r}");
        }
    }
}
