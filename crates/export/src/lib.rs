//! JSON export of stored application knowledge.
//!
//! The document is the repository's latest run as stored: entities, claims
//! with their standing, evidence locators and verification records, open
//! questions and coverage, together with the requirement results on the
//! current basis (`verification.md` section 7). Evidence is locators and
//! hashes, never source text (decision 0006), so nothing the store does not
//! hold can reach an export.

use appintel_store::{Evaluation, KnowledgeStore, Run};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};

/// The export format's name and version. Version 2 adds the evaluation.
pub const FORMAT: &str = "appintel-export/2";

/// The export's JSON Schema. It requires every result object's value,
/// coverage, deciding and limiting children, so a value without coverage
/// fails validation. It describes the run only as an object.
pub const SCHEMA: &str = include_str!("../schema/export.schema.json");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub format: String,
    pub run: Run,
    pub evaluation: Evaluation,
}

/// The latest run of `repository`, or an error that says to analyse first.
pub fn latest_run(store: &dyn KnowledgeStore, repository: &str) -> io::Result<Run> {
    store
        .latest_run(repository)
        .map_err(io::Error::other)?
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "no analysis recorded for this repository; run `appintel analyze --deterministic-only`",
            )
        })
}

/// Write `run` with the results evaluated on its current basis as JSON.
pub fn export(run: Run, evaluation: Evaluation, output: &mut dyn Write) -> io::Result<()> {
    let document = Document {
        format: FORMAT.into(),
        run,
        evaluation,
    };
    serde_json::to_writer_pretty(&mut *output, &document)?;
    writeln!(output)
}
