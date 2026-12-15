use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use std::{collections::BTreeMap, time::SystemTime};

use appintel_pack::{Catalogue, Date};
use appintel_runtime::{Configuration, DataFolder, OPENGREP, Pin};
use appintel_store::{KnowledgeStore, Run, SqliteStore};
use clap::{Parser, Subcommand};
use context::{Approval, Context};

mod analysis;
mod context;
mod decisions;
mod erasure;
mod evaluation;
#[cfg(test)]
mod evaluation_sources;
mod questions;
mod report;
mod repository;
mod skeleton;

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
        /// Leave matching repository-relative paths out of the analysis scope: no extractor's facts from them are kept, and coverage lists them as not examined. Repeatable.
        #[arg(long = "exclude", value_name = "REGEX")]
        excludes: Vec<String>,
    },
    /// Export the application knowledge model.
    Export {
        /// The format: appintel-export/2 (the default) or appintel-eval/1,
        /// the evaluation document.
        #[arg(long)]
        format: Option<String>,
    },
    /// Write the Markdown report on the current basis to a file.
    Report {
        /// Where to write the report.
        out: PathBuf,
    },
    /// List the open questions in order, or answer one.
    Questions {
        /// How many questions to list in full; the rest are listed by id.
        #[arg(long, default_value_t = questions::DEFAULT_TOP)]
        top: usize,
        #[command(subcommand)]
        action: Option<QuestionsAction>,
    },
    /// Business context: the declarations and proposals files.
    Context {
        #[command(subcommand)]
        action: ContextAction,
    },
}

#[derive(Subcommand)]
enum QuestionsAction {
    /// Validate a typed value and write it as a stub into the proposals
    /// file. Never approves anything: it counts only after `context accept`
    /// and approval of the declarations version.
    Answer {
        /// The question's id, as `questions` prints it.
        id: String,
        /// The value: an enum option, a key, a duration such as P30D, or
        /// `yes:<reference>` or `no:<reference>`.
        value: String,
    },
}

#[derive(Subcommand)]
enum ContextAction {
    /// Ingest the declarations file and print its version and the trusted
    /// configuration line that would approve it. Never approves anything.
    Status,
    /// Copy one group of the proposals file into the declarations file.
    /// Never approves anything: the copied items count only once their
    /// version is approved.
    Accept {
        /// The group, such as `recipients` or `processing_activities`.
        group: String,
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
                warn_ignored(&config, diagnostics)?;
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
                let context = Context::load(
                    folder,
                    &config.trusted,
                    &mut store,
                    &run.snapshot.repository,
                )?;
                skeleton::write(&context, &run, &catalogue)?;
                let evaluated = evaluation::current(
                    &config.trusted,
                    &mut store,
                    &run,
                    &context,
                    &catalogue,
                    Date::of(now),
                )?;
                writeln!(output, "{}", evaluated_line(&evaluated))
            }),
        ),
        Command::Export { format } => (
            "export",
            folder.configuration().and_then(|config| {
                warn_ignored(&config, diagnostics)?;
                let native = match format.as_deref() {
                    None | Some(appintel_export::FORMAT) => true,
                    Some(appintel_export::eval::FORMAT) => false,
                    Some(other) => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            format!(
                                "unknown format `{other}`; the supported formats are {} and {}",
                                appintel_export::FORMAT,
                                appintel_export::eval::FORMAT
                            ),
                        ));
                    }
                };
                let (run, _, evaluated) = latest(folder, &config)?;
                if native {
                    appintel_export::export(run, evaluated.official, output)
                } else {
                    appintel_export::eval::export(&run, &evaluated.official, output)
                }
            }),
        ),
        Command::Report { out } => (
            "report",
            folder.configuration().and_then(|config| {
                warn_ignored(&config, diagnostics)?;
                let (run, context, evaluated) = latest(folder, &config)?;
                let catalogue = Catalogue::load(config.trusted.provider_catalogue.as_deref())?;
                let text = report::render(
                    &run,
                    &evaluated,
                    &context,
                    &catalogue,
                    config.trusted.allow_unsandboxed_engine,
                );
                std::fs::write(&out, text)?;
                writeln!(
                    output,
                    "Report written to {} (basis {}, {}).",
                    report::terminal(&out.to_string_lossy()),
                    &evaluated.official.basis_id[..12],
                    if evaluated.reused {
                        "reused"
                    } else {
                        "evaluated"
                    }
                )
            }),
        ),
        Command::Questions { top, action } => (
            "questions",
            folder.configuration().and_then(|config| {
                warn_ignored(&config, diagnostics)?;
                let (run, context, evaluated) = latest(folder, &config)?;
                let listed = questions::collect(&run, &evaluated, &context.files.proposals)?;
                match action {
                    None => questions::print(&listed, top, output),
                    Some(QuestionsAction::Answer { id, value }) => {
                        let group = questions::answer(
                            &listed,
                            &run,
                            &context.files.proposals,
                            &id,
                            &value,
                        )?;
                        writeln!(
                            output,
                            "Recorded as a proposal in {} (group {group}); nothing counts until `appintel context accept {group}` and approval of the declarations version (`appintel context status`).",
                            report::terminal(&context.files.proposals.to_string_lossy())
                        )
                    }
                }
            }),
        ),
        Command::Context {
            action: ContextAction::Accept { group },
        } => (
            "context accept",
            folder.configuration().and_then(|config| {
                warn_ignored(&config, diagnostics)?;
                let mut store = open_store(folder)?;
                let repository = repository::key(folder.repository())?;
                let context = Context::load(folder, &config.trusted, &mut store, &repository)?;
                let accepted = skeleton::accept(&context, &group)?;
                writeln!(
                    output,
                    "Accepted {} of {} proposed {} into {}; nothing counts until its version is approved (`appintel context status`).",
                    accepted.added,
                    accepted.proposed,
                    report::terminal(&group),
                    report::terminal(&context.files.declarations.to_string_lossy())
                )
            }),
        ),
        Command::Context {
            action: ContextAction::Status,
        } => (
            "context status",
            folder.configuration().and_then(|config| {
                warn_ignored(&config, diagnostics)?;
                let mut store = open_store(folder)?;
                let repository = repository::key(folder.repository())?;
                let context = Context::load(folder, &config.trusted, &mut store, &repository)?;
                context_status(folder, &context, output)?;
                match store.latest_run(&repository).map_err(io::Error::other)? {
                    Some(run)
                        if (store.run_inputs(&run.id))
                            .map_err(io::Error::other)?
                            .is_empty() =>
                    {
                        writeln!(output, "Not evaluated: {}.", evaluation::ANALYSE_AGAIN)
                    }
                    Some(run) => {
                        let catalogue =
                            Catalogue::load(config.trusted.provider_catalogue.as_deref())?;
                        let evaluated = evaluation::current(
                            &config.trusted,
                            &mut store,
                            &run,
                            &context,
                            &catalogue,
                            Date::of(SystemTime::now()),
                        )?;
                        writeln!(output, "{}", evaluated_line(&evaluated))
                    }
                    None => writeln!(
                        output,
                        "Not evaluated: no analysis yet; run `appintel analyze --deterministic-only`."
                    ),
                }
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

/// Report each repository setting trusted configuration ignored, by name
/// only, so untrusted values stay out of diagnostics.
fn warn_ignored(config: &Configuration, diagnostics: &mut dyn Write) -> io::Result<()> {
    for key in &config.ignored_repository_settings {
        writeln!(
            diagnostics,
            "warning: ignored repository setting {key} in .appintel.toml"
        )?;
    }
    Ok(())
}

/// The repository's latest run, its business context and the results on
/// its current basis.
fn latest(
    folder: &DataFolder,
    config: &Configuration,
) -> io::Result<(Run, Context, evaluation::Evaluated)> {
    let mut store = open_store(folder)?;
    let repository = repository::key(folder.repository())?;
    let run = appintel_export::latest_run(&store, &repository)?;
    let context = Context::load(folder, &config.trusted, &mut store, &repository)?;
    let catalogue = Catalogue::load(config.trusted.provider_catalogue.as_deref())?;
    let evaluated = evaluation::current(
        &config.trusted,
        &mut store,
        &run,
        &context,
        &catalogue,
        Date::of(SystemTime::now()),
    )?;
    Ok((run, context, evaluated))
}

fn evaluated_line(evaluated: &evaluation::Evaluated) -> String {
    format!(
        "Evaluated {} on basis {} ({}); impact basis {}.",
        match evaluated.official.requirements.len() {
            1 => "1 requirement".to_owned(),
            n => format!("{n} requirements"),
        },
        &evaluated.official.basis_id[..12],
        if evaluated.reused {
            "reused"
        } else {
            "evaluated"
        },
        &evaluated.impact.basis_id[..12],
    )
}

/// The files, the current and approved versions, and the exact line of
/// trusted configuration that would approve the current version. AppIntel
/// never writes that line (decision 0011).
fn context_status(
    folder: &DataFolder,
    context: &Context,
    output: &mut dyn Write,
) -> io::Result<()> {
    let path = |path: &Path| report::terminal(&path.to_string_lossy());
    writeln!(
        output,
        "Declarations file: {}",
        path(&context.files.declarations)
    )?;
    writeln!(output, "Proposals file: {}", path(&context.files.proposals))?;
    match context::proposals(&context.files.proposals)? {
        Some(count) => writeln!(output, "  {count} proposals.")?,
        None => writeln!(output, "  Not written yet.")?,
    }
    let current = context.proposed();
    match &context.current {
        Some(version) => writeln!(
            output,
            "Current version: {} ({} declaration items)",
            version.hash,
            version.items.len()
        )?,
        None => writeln!(
            output,
            "Current version: {} (no declarations file)",
            current.hash
        )?,
    }
    match &context.approval {
        Approval::None => writeln!(output, "Approved version: none")?,
        Approval::Held(version) if version.hash == current.hash => writeln!(
            output,
            "Approved version: {} (the current version)",
            version.hash
        )?,
        Approval::Held(version) => writeln!(
            output,
            "Approved version: {} (the declarations file has proposed changes)",
            version.hash
        )?,
        Approval::Unavailable { hash, cause } => writeln!(
            output,
            "Approved version: no approved version: {} ({cause})",
            report::terminal(hash)
        )?,
    }
    // The repository's path as a TOML basic string.
    let repository = folder.repository().to_string_lossy();
    let repository = report::terminal(&repository.replace('\\', "\\\\").replace('"', "\\\""));
    writeln!(
        output,
        "To approve the current version, add this line to the repository's table in {} \
         (AppIntel never writes it):\n[repositories.\"{repository}\"]\napproved_context_hash = \"{}\"",
        path(&folder.path()?.join("config.toml")),
        current.hash
    )?;
    decision_status(&context.decisions, output)
}

/// Each decision record with its hash and status, and the exact line of
/// trusted configuration that would approve every record AppIntel would
/// apply. AppIntel never writes it (threat model section 3).
fn decision_status(decisions: &decisions::Decisions, output: &mut dyn Write) -> io::Result<()> {
    use decisions::Status;
    writeln!(
        output,
        "Decision records folder: {}",
        report::terminal(&decisions.folder.to_string_lossy())
    )?;
    if decisions.records.is_empty() && decisions.missing.is_empty() {
        return writeln!(output, "  No decision records.");
    }
    for record in &decisions.records {
        let file = report::terminal(&record.file);
        let status = match &record.status {
            Status::Approved => "approved".to_owned(),
            Status::Unapproved => "unapproved".to_owned(),
            Status::Expired => "approved, expired".to_owned(),
            Status::Refused(reason) => format!("refused: {}", report::terminal(reason)),
            Status::Invalid(error) => {
                writeln!(output, "  {file}: invalid: {}", report::terminal(error))?;
                continue;
            }
        };
        writeln!(
            output,
            "  {file}: {}, record {}, {status}",
            record.kind, record.hash
        )?;
    }
    for hash in &decisions.missing {
        writeln!(
            output,
            "  Missing: approved hash {} names no decision record.",
            report::terminal(hash)
        )?;
    }
    let approvable: Vec<String> = decisions.approvable().into_iter().collect();
    if !approvable.is_empty() {
        writeln!(
            output,
            "To approve these decision records, set this line in the same table \
             (AppIntel never writes it):\napproved_decision_hashes = {approvable:?}"
        )?;
    }
    Ok(())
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
mod context_tests;
#[cfg(test)]
mod decisions_tests;
#[cfg(test)]
mod erasure_tests;
#[cfg(test)]
mod eval_export_tests;
#[cfg(test)]
mod notice_tests;
#[cfg(test)]
mod personal_data_tests;
#[cfg(test)]
mod question_tests;
#[cfg(test)]
mod recipient_tests;
#[cfg(test)]
mod report_tests;
#[cfg(test)]
mod retention_tests;
#[cfg(test)]
mod security_tests;
#[cfg(test)]
mod skeleton_tests;
#[cfg(test)]
mod transfer_tests;
