//! `w2a` — interface en ligne de commande.
//!
//! Codes de sortie : 0 succès, 2 erreur d'usage, 3 entrée invalide, 4 type de projet
//! inconnu, 5 sortie existante, 10 E/S, 11 sérialisation.

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use std::process::ExitCode;
use w2a_core::{inspect, io, report, InspectOptions, InspectionReport, ProjectKind, W2aError};

#[derive(Parser)]
#[command(
    name = "w2a",
    version,
    about = "Convertit un programme Windows en ligne de commande en APK Android autonome.",
    long_about = "Convertit un programme Windows en ligne de commande en APK Android autonome.\n\
 Phases explicites : inspect → plan → build → verify. Rien n'est converti sans validation."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Analyse un projet (lecture seule) et produit un rapport avec preuves.
    Inspect(InspectArgs),
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    /// Résumé lisible (Markdown).
    Markdown,
    /// Rapport complet structuré.
    Json,
}

#[derive(Args)]
struct InspectArgs {
    /// Dossier du projet ou fichier source/binaire unique.
    path: PathBuf,
    /// Écrit le rapport dans ce fichier (.md → Markdown, sinon JSON).
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Format affiché sur la sortie standard.
    #[arg(long, value_enum, default_value_t = Format::Markdown)]
    format: Format,
    /// Impose le type de projet : c, cpp, rust, go, python, node, pe.
    #[arg(long = "type", value_name = "TYPE")]
    force_type: Option<String>,
    /// Autorise l'écrasement du fichier de sortie.
    #[arg(long)]
    force: bool,
    /// Nombre maximal de fichiers parcourus.
    #[arg(long, default_value_t = 20_000)]
    max_files: usize,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let (result, json_errors) = match cli.command {
        Command::Inspect(args) => {
            let json = args.format == Format::Json;
            (run_inspect(args), json)
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            report_error(&err, json_errors);
            ExitCode::from(err.exit_code() as u8)
        }
    }
}

fn run_inspect(args: InspectArgs) -> Result<(), W2aError> {
    let force_kind = args
        .force_type
        .as_deref()
        .map(str::parse::<ProjectKind>)
        .transpose()?;
    let opts = InspectOptions {
        force_kind,
        max_files: args.max_files,
        ..Default::default()
    };
    let report = inspect(&args.path, &opts)?;

    if let Some(out) = &args.output {
        let is_md = out
            .extension()
            .map(|e| e.eq_ignore_ascii_case("md"))
            .unwrap_or(false);
        let bytes = if is_md {
            report::to_markdown(&report).into_bytes()
        } else {
            to_json(&report)?.into_bytes()
        };
        io::write_atomic(out, &bytes, args.force)?;
        eprintln!("Rapport écrit : {}", out.display());
    }

    match args.format {
        Format::Json => println!("{}", to_json(&report)?),
        Format::Markdown if args.output.is_none() => print!("{}", report::to_markdown(&report)),
        Format::Markdown => print_summary(&report),
    }
    Ok(())
}

fn to_json(r: &InspectionReport) -> Result<String, W2aError> {
    Ok(serde_json::to_string_pretty(r)?)
}

fn print_summary(r: &InspectionReport) {
    let c = &r.compatibility;
    println!(
 "{} ({}) — score {}/100, {} blocker(s), {} warning(s) — méthode recommandée : {}, rendu : {}",
 r.metadata.project_name,
 r.metadata.primary_kind,
 c.score,
 c.blockers,
        c.warnings,
        r.recommendation.method.as_str(),
        r.recommendation.rendering.as_str()
    );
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
        if let Some(r) = err.remediation() {
            eprintln!("  → {r}");
        }
    }
}
