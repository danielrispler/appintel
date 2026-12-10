use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(about = "Build an evidence-backed model of an application")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Initialize AppIntel for local use.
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

fn main() -> ExitCode {
    let (command, result) = match Cli::parse().command {
        Command::Init => {
            println!("AppIntel init stub: no setup performed.");
            return ExitCode::SUCCESS;
        }
        // The extractor library is not wired into the CLI yet.
        Command::Analyze { .. } => (
            "analyze",
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "TypeScript extraction is not implemented",
            )),
        ),
        Command::Export => ("export", appintel_export::export()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {command}: {error}");
            ExitCode::FAILURE
        }
    }
}
