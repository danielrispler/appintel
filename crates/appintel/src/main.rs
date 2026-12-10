use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use appintel_runtime::{DataFolder, OPENGREP, Pin};
use clap::{Parser, Subcommand};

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
    },
    /// Export the application knowledge model.
    Export,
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
                appintel_store::SqliteStore::open(path).map_err(io::Error::other)?;
                writeln!(output, "AppIntel data folder ready.")?;
                folder.ensure_tool(opengrep)?;
                writeln!(
                    output,
                    "{} {} verified (sha256 {})",
                    opengrep.name, opengrep.version, opengrep.sha256
                )
            }),
        ),
        Command::Analyze { .. } => (
            "analyze",
            folder.configuration().and_then(|config| {
                for key in config.ignored_repository_settings {
                    writeln!(
                        diagnostics,
                        "warning: ignored repository setting {key} in .appintel.toml"
                    )?;
                }
                // The extractor library is not wired into the CLI yet.
                Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "TypeScript extraction is not implemented",
                ))
            }),
        ),
        Command::Export => ("export", appintel_export::export()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(diagnostics, "error: {command}: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod cli_tests;
