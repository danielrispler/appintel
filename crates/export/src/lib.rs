//! JSON export of stored application knowledge.
//!
//! The document is the repository's latest run as stored: entities, claims
//! with their standing, evidence locators and verification records, open
//! questions and coverage. Evidence is locators and hashes, never source text
//! (decision 0006), so nothing the store does not hold can reach an export.

use appintel_store::{KnowledgeStore, Run};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};

/// The export format's name and version.
pub const FORMAT: &str = "appintel-export/1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub format: String,
    pub run: Run,
}

/// Write the latest run of `repository` as JSON. Nothing is written when the
/// repository has no recorded run.
pub fn export(
    store: &dyn KnowledgeStore,
    repository: &str,
    output: &mut dyn Write,
) -> io::Result<()> {
    let run = store
        .latest_run(repository)
        .map_err(io::Error::other)?
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "no analysis recorded for this repository; run `appintel analyze --deterministic-only`",
            )
        })?;
    let document = Document {
        format: FORMAT.into(),
        run,
    };
    serde_json::to_writer_pretty(&mut *output, &document)?;
    writeln!(output)
}
