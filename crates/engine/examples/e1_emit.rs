//! Dev tool: run the O1 adapter on E1 candidates and write the E1 scorer's
//! answer rows.
//!
//! usage: e1_emit CORPUS_LOCK CORPUS_DIR CANDIDATES.jsonl NEW_OUTPUT_DIR OPENGREP_BINARY
//!
//! CORPUS_LOCK is `prototypes/static-analysis/corpus.json`; it supplies the
//! scope of each repository. Writes pooled `rows.jsonl`, and `<repo>/rows.jsonl`
//! per repository. `prefilter_hits` is the number of anchored traces: the
//! adapter does not expose the repository's other findings.
use appintel_engine::opengrep::{Answer, EngineStatus, FlowCandidate, Unknown};
use appintel_engine::runner::confirm_flows;
use appintel_model::{Locator, content_sha256};
use appintel_runtime::{DataFolder, Sandbox};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect()
}

/// The repository's in-scope code files, as E1's kit defines them.
fn scope(root: &Path, lock: &Value, repo: &str) -> Result<BTreeMap<String, String>> {
    let extensions = strings(&lock["code_extensions"]);
    let mut excludes = strings(&lock["global_exclude"]);
    for r in lock["repos"].as_array().into_iter().flatten() {
        if r["name"] == repo {
            excludes.extend(strings(&r["exclude"]));
        }
    }
    let excludes = excludes
        .iter()
        .map(|e| fancy_regex::Regex::new(e))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut files = BTreeMap::new();
    let mut stack = vec![root.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if entry.file_name() != "node_modules" {
                    stack.push(path);
                }
                continue;
            }
            let rel = path.strip_prefix(root)?.to_str().ok_or("non-UTF-8 path")?;
            if extensions.iter().any(|e| rel.ends_with(e.as_str()))
                && !excludes.iter().any(|re| re.is_match(rel).unwrap_or(true))
            {
                files.insert(rel.to_owned(), content_sha256(&fs::read(&path)?));
            }
        }
    }
    Ok(files)
}

/// The locator of an E1 span (one-based line and character column, end
/// exclusive), or None when the span does not read back from the file.
fn locator(root: &Path, span: &Value) -> Option<Locator> {
    let path = span["path"].as_str()?;
    let source = fs::read_to_string(root.join(path)).ok()?;
    let at = |line: u64, col: u64| -> Option<usize> {
        let mut offset = 0;
        for (index, text) in source.split('\n').enumerate() {
            if index as u64 + 1 == line {
                let chars = text.chars().count() as u64;
                let col = col.checked_sub(1).filter(|c| *c <= chars)?;
                return Some(
                    offset
                        + text
                            .char_indices()
                            .nth(col as usize)
                            .map_or(text.len(), |(b, _)| b),
                );
            }
            offset += text.len() + 1;
        }
        None
    };
    let start = at(span["sl"].as_u64()?, span["sc"].as_u64()?)?;
    let end = at(span["el"].as_u64()?, span["ec"].as_u64()?)?;
    Locator::from_source(path, &source, start..end)
}

fn row(id: &str, outcome: &str, reason: Option<&str>, paths: Vec<Value>) -> Value {
    let mut row = json!({
        "candidate_id": id, "arm": "O1", "outcome": outcome,
        "prefilter_hits": paths.len(), "paths": paths,
    });
    if let Some(reason) = reason {
        row["unknown_reason"] = json!(reason);
    }
    row
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [lock, corpus, candidates, out, binary] = args.as_slice() else {
        return Err(
            "usage: e1_emit CORPUS_LOCK CORPUS_DIR CANDIDATES.jsonl NEW_OUTPUT_DIR OPENGREP_BINARY"
                .into(),
        );
    };
    let lock: Value = serde_json::from_str(&fs::read_to_string(lock)?)?;
    let candidates: Vec<Value> = fs::read_to_string(candidates)?
        .lines()
        .map(serde_json::from_str)
        .collect::<std::result::Result<_, _>>()?;
    fs::create_dir(out)?;
    let platform = tempfile::tempdir()?;
    let mut rows: Vec<Value> = Vec::new();
    let repos: BTreeSet<&str> = candidates
        .iter()
        .filter_map(|c| c["repo"].as_str())
        .collect();
    let mut per_repo: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    let mut by_id: BTreeMap<String, Value> = BTreeMap::new();
    for repo in repos {
        let root = Path::new(corpus).join(repo).canonicalize()?;
        let manifest = scope(&root, &lock, repo)?;
        let targets: BTreeSet<String> = manifest.keys().cloned().collect();
        let folder = DataFolder::open_in(&platform.path().join(repo), &root)?;
        let tools = folder.path()?.join("tools");
        fs::DirBuilder::new().mode(0o700).create(&tools)?;
        let tool = tools.join("opengrep-2.1.0");
        fs::write(&tool, fs::read(binary)?)?;
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o500))?;
        let sandbox = Sandbox::new(&folder);
        let mut ids = Vec::new();
        let mut flows = Vec::new();
        for c in candidates.iter().filter(|c| c["repo"] == repo) {
            let id = c["candidate_id"].as_str().ok_or("candidate_id")?;
            let anchor = |end: &str| {
                locator(&root, &c[end]["span"]).filter(|l| manifest.contains_key(&l.path))
            };
            match (anchor("source"), anchor("sink")) {
                (Some(source), Some(sink)) => {
                    ids.push(id.to_owned());
                    flows.push(FlowCandidate {
                        source,
                        sink,
                        sink_excludes: Vec::new(),
                    });
                }
                _ => {
                    by_id.insert(
                        id.to_owned(),
                        row(id, "unknown", Some("missing_anchor"), vec![]),
                    );
                }
            }
        }
        let outcome = confirm_flows(
            &sandbox,
            &folder,
            &manifest,
            &targets,
            &BTreeSet::new(),
            &flows,
        )?;
        eprintln!(
            "{repo}: engine {:?}, {} dropped traces",
            outcome.coverage.engine,
            outcome.dropped.len()
        );
        for (id, answer) in ids.iter().zip(&outcome.answers) {
            let r = match answer {
                Answer::Observed(traces) => {
                    let paths = traces
                        .iter()
                        .map(|t| {
                            t.steps
                                .iter()
                                .map(|s| json!({"path": s.locator.path, "line": s.locator.sl, "col": s.locator.sc}))
                                .collect()
                        })
                        .map(Value::Array)
                        .collect();
                    row(id, "confirmed", None, paths)
                }
                Answer::Unknown(Unknown::NoAnchoredTrace) => row(id, "not_confirmed", None, vec![]),
                Answer::Unknown(Unknown::EndpointNotAnalysed) => {
                    row(id, "unknown", Some("skipped"), vec![])
                }
                Answer::Unknown(Unknown::EngineIncomplete) => {
                    let reason = if outcome.coverage.engine == EngineStatus::TimedOut {
                        "timeout"
                    } else {
                        "error"
                    };
                    row(id, "unknown", Some(reason), vec![])
                }
            };
            by_id.insert(id.clone(), r);
        }
        per_repo.insert(repo, Vec::new());
    }
    for c in &candidates {
        let id = c["candidate_id"].as_str().ok_or("candidate_id")?;
        let r = by_id.remove(id).ok_or("missing row")?;
        per_repo
            .entry(c["repo"].as_str().ok_or("repo")?)
            .or_default()
            .push(r.clone());
        rows.push(r);
    }
    let write = |path: &Path, rows: &[Value]| -> Result<()> {
        let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
        Ok(fs::write(path, text)?)
    };
    write(&Path::new(out).join("rows.jsonl"), &rows)?;
    for (repo, rows) in per_repo {
        fs::create_dir(Path::new(out).join(repo))?;
        write(&Path::new(out).join(repo).join("rows.jsonl"), &rows)?;
    }
    Ok(())
}
