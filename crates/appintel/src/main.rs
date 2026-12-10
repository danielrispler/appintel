use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use std::{collections::BTreeMap, time::SystemTime};

use appintel_pack::{Catalogue, Date};
use appintel_runtime::{DataFolder, OPENGREP, Pin};
use appintel_store::{Run, SqliteStore};
use clap::{Parser, Subcommand};

mod analysis;
mod evaluation;
mod report;
mod repository;

#[derive(Parser)]
#[command(about = "Build an evidence-backed model of an application")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Initialize AppIntel for local use and install the pinned Opengrep.
    Init,
    /// Analyze an application.
    Analyze {
        /// Run only the deterministic stages.
        #[arg(long)]
        deterministic_only: bool,
        /// Skip TypeScript and JavaScript extraction for matching repository-relative paths. Repeatable.
        #[arg(long = "exclude", value_name = "REGEX")]
        excludes: Vec<String>,
    },
    /// Export the application knowledge model.
    Export,
    /// Write the Markdown report on the current basis to a file.
    Report {
        /// Where to write the report.
        out: PathBuf,
    },
}

fn repository_root(cwd: &Path) -> io::Result<PathBuf> {
    for ancestor in cwd.ancestors() {
        if ancestor.join(".git").try_exists()? {
            return Ok(ancestor.to_owned());
        }
    }
    Ok(cwd.to_owned())
}

fn main() -> ExitCode {
    let command = Cli::parse().command;
    let folder = match std::env::current_dir()
        .and_then(|cwd| repository_root(&cwd))
        .and_then(|repo| DataFolder::open(&repo))
    {
        Ok(folder) => folder,
        Err(error) => {
            eprintln!("error: AppIntel data folder: {error}");
            return ExitCode::FAILURE;
        }
    };
    dispatch(
        command,
        &folder,
        &OPENGREP,
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
    )
}

fn dispatch(
    command: Command,
    folder: &DataFolder,
    opengrep: &Pin,
    output: &mut dyn Write,
    diagnostics: &mut dyn Write,
) -> ExitCode {
    let (command, result) = match command {
        Command::Init => (
            "init",
            folder.path().and_then(|path| {
                SqliteStore::open(path).map_err(io::Error::other)?;
                writeln!(output, "AppIntel data folder ready.")?;
                folder.ensure_tool(opengrep)?;
                writeln!(
                    output,
                    "{} {} verified (sha256 {})",
                    opengrep.name, opengrep.version, opengrep.sha256
                )
            }),
        ),
        Command::Analyze {
            deterministic_only,
            excludes,
        } => (
            "analyze",
            folder.configuration().and_then(|config| {
                for key in config.ignored_repository_settings {
                    writeln!(
                        diagnostics,
                        "warning: ignored repository setting {key} in .appintel.toml"
                    )?;
                }
                if !deterministic_only {
                    return Err(io::Error::new(
                        io::ErrorKind::Unsupported,
                        "AI analysis is not implemented; use --deterministic-only",
                    ));
                }
                let catalogue = Catalogue::load(config.trusted.provider_catalogue.as_deref())?;
                let mut store = open_store(folder)?;
                let now = SystemTime::now();
                let run = analysis::analyze(folder, &mut store, now, &excludes, &catalogue)?;
                writeln!(output, "{}", summary(&run))?;
                let (evaluation, reused) = evaluation::current(
                    &config.trusted,
                    &mut store,
                    &run,
                    &catalogue,
                    Date::of(now),
                )?;
                writeln!(
                    output,
                    "Evaluated {} on basis {} ({}).",
                    match evaluation.requirements.len() {
                        1 => "1 requirement".to_owned(),
                        n => format!("{n} requirements"),
                    },
                    &evaluation.basis_id[..12],
                    if reused { "reused" } else { "evaluated" }
                )
            }),
        ),
        Command::Export => (
            "export",
            folder.configuration().and_then(|config| {
                let catalogue = Catalogue::load(config.trusted.provider_catalogue.as_deref())?;
                let mut store = open_store(folder)?;
                let repository = repository::key(folder.repository())?;
                let run = appintel_export::latest_run(&store, &repository)?;
                let (evaluation, _) = evaluation::current(
                    &config.trusted,
                    &mut store,
                    &run,
                    &catalogue,
                    Date::of(SystemTime::now()),
                )?;
                appintel_export::export(run, evaluation, output)
            }),
        ),
        Command::Report { out } => (
            "report",
            folder.configuration().and_then(|config| {
                let catalogue = Catalogue::load(config.trusted.provider_catalogue.as_deref())?;
                let mut store = open_store(folder)?;
                let repository = repository::key(folder.repository())?;
                let run = appintel_export::latest_run(&store, &repository)?;
                let (evaluation, reused) = evaluation::current(
                    &config.trusted,
                    &mut store,
                    &run,
                    &catalogue,
                    Date::of(SystemTime::now()),
                )?;
                let text =
                    report::render(&run, &evaluation, config.trusted.allow_unsandboxed_engine);
                std::fs::write(&out, text)?;
                writeln!(
                    output,
                    "Report written to {} (basis {}, {}).",
                    report::terminal(&out.to_string_lossy()),
                    &evaluation.basis_id[..12],
                    if reused { "reused" } else { "evaluated" }
                )
            }),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let error = report::terminal(&error.to_string());
            let _ = writeln!(diagnostics, "error: {command}: {error}");
            ExitCode::FAILURE
        }
    }
}

fn open_store(folder: &DataFolder) -> io::Result<SqliteStore> {
    SqliteStore::open(folder.path()?).map_err(io::Error::other)
}

/// Counts only: nothing taken from the repository reaches the terminal.
fn summary(run: &Run) -> String {
    let mut standings = BTreeMap::<&str, usize>::new();
    for claim in &run.claims {
        *standings.entry(&claim.standing).or_default() += 1;
    }
    let standings: Vec<String> = standings
        .iter()
        .map(|(standing, count)| format!("{count} {standing}"))
        .collect();
    let observed = run
        .claims
        .iter()
        .filter(|claim| claim.predicate == "data_reaches")
        .count();
    format!(
        "Run {} recorded: {} claims ({}); {} candidate flows observed by the engine, {} unknown; engine {}.",
        run.id,
        run.claims.len(),
        standings.join(", "),
        observed,
        run.questions.len(),
        run.coverage
            .get("opengrep")
            .map_or("not run", |coverage| coverage.status.as_str()),
    )
}

#[cfg(test)]
mod cli_tests;
#[cfg(test)]
mod report_tests;
