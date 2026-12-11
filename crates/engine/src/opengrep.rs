//! The Opengrep adapter: run the pinned engine under the sandbox and turn its
//! output into evidence. Engine output is untrusted data (threat model
//! section 5). Only traces whose every node passes the locator checks and
//! whose identifiers match the source text survive, and free text is dropped.
//! A trace anchored at both ends of a candidate flow raises its standing and
//! never verifies it; no anchored trace means unknown, never "no flow"
//! (decision 0015 §3).

use appintel_model::{DropReason, Locator, LocatorValidator};
use appintel_runtime::{DataFolder, EngineRun, Invocation, Limits, OPENGREP, Sandbox};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    path::Path,
    time::Duration,
};

/// E1's cold scan of codu took 55 s; this leaves room for larger repositories.
const WALL_CLOCK: Duration = Duration::from_secs(600);
/// Cap on each of stdout and stderr. Capped output is never parsed.
const OUTPUT_BYTES: usize = 64 * 1024 * 1024;

/// A candidate flow, anchored at its source and sink spans.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowCandidate {
    pub source: Locator,
    pub sink: Locator,
    /// Spans inside `sink` that are not part of it, such as a callback passed
    /// to the sink call. A trace that ends in one does not reach the sink.
    pub sink_excludes: Vec<Locator>,
}

/// One Opengrep scan of the analysed repository for a set of candidates.
pub struct Request<'a> {
    /// The trusted snapshot manifest: repository-relative path to SHA-256.
    pub manifest: &'a BTreeMap<String, String>,
    /// Manifest units Opengrep is expected to analyse. Coverage reports each
    /// one it did not, masked files included.
    pub targets: &'a BTreeSet<String>,
    /// Repository-relative paths Opengrep must not scan: those outside the
    /// trusted analysis scope, and hidden ones. A directory excludes every
    /// path under it.
    pub excluded: &'a BTreeSet<String>,
    /// AppIntel's own rules file.
    pub rules: &'a Path,
    /// The ids of the rules in `rules`, the one engine-internal name the
    /// adapter keeps. A trace under any other rule id is dropped.
    pub rule_ids: &'a BTreeSet<String>,
    pub candidates: &'a [FlowCandidate],
}

/// The checked result of one scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// One answer per candidate, in request order.
    pub answers: Vec<Answer>,
    pub coverage: Coverage,
    /// Every trace the adapter refused, with why. Never the engine's text.
    pub dropped: Vec<DroppedTrace>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Answer {
    /// Validated traces anchored at both ends: evidence of origin static
    /// observation that raises the flow's standing. It never verifies it.
    Observed(Vec<TraceEvidence>),
    /// No anchored trace. This is never evidence that the flow is absent.
    Unknown(Unknown),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unknown {
    /// The engine did not complete; see `Coverage::engine`.
    EngineIncomplete,
    /// The source or sink unit was not scanned, failed, or was omitted from
    /// the interfile graph.
    EndpointNotAnalysed,
    /// The engine analysed both endpoint units and reported no anchored trace.
    NoAnchoredTrace,
}

/// A trace that passed every check. Each step's locator was read back from the
/// manifest unit and its text matched the engine's identifier.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceEvidence {
    pub rule: String,
    /// In execution order: a call site before its callee's steps, except that
    /// a source inside a call comes before the call.
    pub steps: Vec<TraceStep>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceStep {
    pub kind: StepKind,
    pub locator: Locator,
}

/// Opengrep 2.1.0's trace node kinds; any other kind drops the trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Source,
    SourceInCall,
    Through,
    ThroughCall,
    Parameter,
    Return,
    SinkInCall,
    Sink,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DroppedTrace {
    /// The rule id, when it is one of the request's rule ids.
    pub rule: Option<String>,
    /// The source text's own locator at the failing node's range, when the
    /// unit and range were valid.
    pub at: Option<Locator>,
    pub reason: TraceDrop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceDrop {
    /// The finding does not match the expected output shape or node kinds.
    Malformed,
    /// The rule id is not one of the request's rule ids.
    RuleName,
    /// A node's location failed a locator check (security test 12).
    Locator(DropReason),
    /// A node's identifier differs from the source text at its locator
    /// (security test 13).
    IdentifierMismatch,
}

/// What the scan examined. Every set holds target paths from the request,
/// never paths taken only from engine output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coverage {
    pub engine: EngineStatus,
    /// Targets Opengrep reported as scanned.
    pub scanned: BTreeSet<String>,
    /// Targets Opengrep did not report as scanned, such as masked files.
    pub not_scanned: BTreeSet<String>,
    /// Targets Opengrep named as absent from its interfile graph.
    pub interfile_omitted: BTreeSet<String>,
    /// Omitted files Opengrep counted but did not name as a target.
    pub interfile_omitted_unnamed: usize,
    /// Targets with their own engine error, such as a parse error.
    pub failed: BTreeSet<String>,
    /// Engine errors not tied to a target. Their text is dropped.
    pub other_errors: usize,
    pub skipped_rules: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineStatus {
    Completed,
    /// The runtime's own reason (sandbox unavailable, tool not verified).
    NotStarted {
        reason: String,
    },
    TimedOut,
    OutputCapped,
    Failed {
        exit_code: Option<i32>,
    },
    MalformedOutput,
}

/// Run pinned Opengrep under the sandbox over the folder's repository and
/// check its output. Nothing runs unsandboxed: an unavailable sandbox or an
/// unverified tool leaves every candidate unknown, with the reason.
pub fn confirm(sandbox: &Sandbox, folder: &DataFolder, request: &Request) -> Outcome {
    let root = folder.repository();
    let mut project_root = OsString::from("--project-root=");
    project_root.push(root);
    let mut args: Vec<OsString> = [
        "scan",
        "--enable-interfile",
        "--dataflow-traces",
        "--json",
        "--interfile-depth=-1",
        "--no-git-ignore",
        // Repository comments must not suppress findings.
        "--disable-nosem",
        // Keep check_id equal to our rule id, not prefixed by the rules path.
        "--no-rewrite-rule-ids",
    ]
    .map(OsString::from)
    .into();
    args.push(project_root);
    // Each out-of-scope path, anchored at the root, its glob characters
    // escaped as gitignore patterns escape them.
    for path in request.excluded {
        let mut pattern = String::from("--exclude=/");
        for c in path.chars() {
            if matches!(c, '\\' | '*' | '?' | '[' | ']' | '!' | '#' | ' ') {
                pattern.push('\\');
            }
            pattern.push(c);
        }
        args.push(pattern.into());
    }
    args.extend(["--config".into(), request.rules.into(), "--".into()]);
    // The whole root, not a file list: an explicit masked file stops the scan
    // with "File not found", whereas a walk skips it silently.
    args.push(root.into());
    let invocation = Invocation {
        args,
        reads: vec![request.rules.to_owned()],
        limits: Limits {
            wall_clock: WALL_CLOCK,
            output_bytes: OUTPUT_BYTES,
        },
    };
    check(root, request, sandbox.run(&OPENGREP, &invocation))
}

/// Check one engine run's output against the repository at `root`, which
/// must be the canonical path Opengrep was given.
pub fn check(root: &Path, request: &Request, run: EngineRun) -> Outcome {
    let stdout = match run {
        EngineRun::Exited { status, stdout, .. } if status.success() => stdout,
        EngineRun::Exited { status, .. } => {
            return incomplete(
                request,
                EngineStatus::Failed {
                    exit_code: status.code(),
                },
            );
        }
        EngineRun::TimedOut { .. } => return incomplete(request, EngineStatus::TimedOut),
        EngineRun::OutputCapped { .. } => return incomplete(request, EngineStatus::OutputCapped),
        EngineRun::NotStarted { reason } => {
            return incomplete(request, EngineStatus::NotStarted { reason });
        }
    };
    // serde_json's recursion limit bounds the nesting of `children`.
    let Ok(output) = serde_json::from_slice::<Output>(&stdout) else {
        return incomplete(request, EngineStatus::MalformedOutput);
    };
    let coverage = coverage(root, request, &output);
    let mut checker = Checker {
        root,
        rule_ids: request.rule_ids,
        validator: LocatorValidator::new(root, request.manifest).ok(),
        units: BTreeMap::new(),
    };
    let mut traces = Vec::new();
    let mut dropped = Vec::new();
    for finding in output.results {
        match checker.finding(finding) {
            Ok(trace) => traces.push(trace),
            Err(drop) => dropped.push(*drop),
        }
    }
    let answers = request
        .candidates
        .iter()
        .map(|candidate| answer(candidate, &traces, &coverage))
        .collect();
    Outcome {
        answers,
        coverage,
        dropped,
    }
}

fn incomplete(request: &Request, engine: EngineStatus) -> Outcome {
    Outcome {
        answers: vec![Answer::Unknown(Unknown::EngineIncomplete); request.candidates.len()],
        coverage: Coverage {
            engine,
            scanned: BTreeSet::new(),
            not_scanned: request.targets.clone(),
            interfile_omitted: BTreeSet::new(),
            interfile_omitted_unnamed: 0,
            failed: BTreeSet::new(),
            other_errors: 0,
            skipped_rules: 0,
        },
        dropped: Vec::new(),
    }
}

fn answer(candidate: &FlowCandidate, traces: &[TraceEvidence], coverage: &Coverage) -> Answer {
    let anchored: Vec<TraceEvidence> = traces
        .iter()
        .filter(|trace| {
            matches!(
                (trace.steps.first(), trace.steps.last()),
                (Some(first), Some(last))
                    if first.kind == StepKind::Source
                        && last.kind == StepKind::Sink
                        && starts_in(&first.locator, &candidate.source)
                        && starts_in(&last.locator, &candidate.sink)
                        && !candidate
                            .sink_excludes
                            .iter()
                            .any(|span| starts_in(&last.locator, span))
            )
        })
        .cloned()
        .collect();
    if !anchored.is_empty() {
        return Answer::Observed(anchored);
    }
    let analysed = |path: &String| {
        coverage.scanned.contains(path)
            && !coverage.interfile_omitted.contains(path)
            && !coverage.failed.contains(path)
    };
    if analysed(&candidate.source.path) && analysed(&candidate.sink.path) {
        Answer::Unknown(Unknown::NoAnchoredTrace)
    } else {
        Answer::Unknown(Unknown::EndpointNotAnalysed)
    }
}

/// A node anchors at a span when it starts inside the span's half-open range.
fn starts_in(node: &Locator, span: &Locator) -> bool {
    node.path == span.path && (span.start_byte..span.end_byte).contains(&node.start_byte)
}

/// The repository-relative path for an engine path. An absolute path must
/// lie under the root; a relative one is left to the locator checks.
fn relative(root: &Path, path: &str) -> Option<String> {
    let path = Path::new(path);
    if path.is_absolute() {
        path.strip_prefix(root).ok()?.to_str().map(str::to_owned)
    } else {
        path.to_str().map(str::to_owned)
    }
}

fn coverage(root: &Path, request: &Request, output: &Output) -> Coverage {
    let target = |path: &str| relative(root, path).filter(|path| request.targets.contains(path));
    let scanned: BTreeSet<String> = output
        .paths
        .scanned
        .iter()
        .filter_map(|path| target(path))
        .collect();
    let mut coverage = Coverage {
        engine: EngineStatus::Completed,
        not_scanned: request.targets.difference(&scanned).cloned().collect(),
        scanned,
        interfile_omitted: BTreeSet::new(),
        interfile_omitted_unnamed: 0,
        failed: BTreeSet::new(),
        other_errors: 0,
        skipped_rules: output.skipped_rules.len(),
    };
    for error in &output.errors {
        let message = error.get("message").and_then(Value::as_str).unwrap_or("");
        if let Some((count, names)) = omitted(message) {
            let named: BTreeSet<String> = names.filter_map(target).collect();
            coverage.interfile_omitted_unnamed += count.saturating_sub(named.len());
            coverage.interfile_omitted.extend(named);
        } else if let Some(path) = error.get("path").and_then(Value::as_str).and_then(target) {
            coverage.failed.insert(path);
        } else {
            coverage.other_errors += 1;
        }
    }
    coverage
}

/// Parse Opengrep 2.1.0's warning "N <language> target(s) under <dir> absent
/// from the interfile graph: <a>, <b>; their interfile taint rules did not run
/// on them" into its count and the names it lists.
fn omitted(message: &str) -> Option<(usize, impl Iterator<Item = &str>)> {
    let (head, rest) = message.split_once(" absent from the interfile graph: ")?;
    let (names, _) = rest.split_once("; their interfile taint rules did not run on them")?;
    let count = head.split_whitespace().find_map(|word| word.parse().ok())?;
    Some((count, names.split(", ")))
}

struct Checker<'a> {
    root: &'a Path,
    rule_ids: &'a BTreeSet<String>,
    validator: Option<LocatorValidator<'a>>,
    /// Each unit is read and checked once per scan.
    units: BTreeMap<String, Result<String, DropReason>>,
}

impl Checker<'_> {
    fn finding(&mut self, finding: Value) -> Result<TraceEvidence, Box<DroppedTrace>> {
        let drop = |rule, at: Option<Box<Locator>>, reason| {
            Box::new(DroppedTrace {
                rule,
                at: at.map(|at| *at),
                reason,
            })
        };
        let finding: Finding =
            serde_json::from_value(finding).map_err(|_| drop(None, None, TraceDrop::Malformed))?;
        let rule = self
            .rule_ids
            .get(&finding.check_id)
            .cloned()
            .ok_or_else(|| drop(None, None, TraceDrop::RuleName))?;
        let mut nodes = Vec::new();
        flatten(&finding.extra.dataflow_trace, &mut nodes);
        if nodes.is_empty() {
            return Err(drop(Some(rule), None, TraceDrop::Malformed));
        }
        let steps = nodes
            .into_iter()
            .map(|node| {
                self.step(node)
                    .map_err(|(reason, at)| drop(Some(rule.clone()), at, reason))
            })
            .collect::<Result<_, _>>()?;
        Ok(TraceEvidence { rule, steps })
    }

    fn step(&mut self, node: &Node) -> Result<TraceStep, (TraceDrop, Option<Box<Locator>>)> {
        let location = &node.location;
        let path = relative(self.root, &location.path)
            .ok_or((TraceDrop::Locator(DropReason::UnsafePath), None))?;
        let validator = &self.validator;
        let source = self
            .units
            .entry(path.clone())
            .or_insert_with(|| match validator {
                Some(validator) => validator.unit_source(&path),
                None => Err(DropReason::UnreadableFile),
            })
            .as_ref()
            .map_err(|reason| (TraceDrop::Locator(*reason), None))?;
        let range = location.start.offset..location.end.offset;
        let locator = Locator::from_source(&path, source, range.clone())
            .ok_or((TraceDrop::Locator(DropReason::InvalidRange), None))?;
        if !location.start.agrees(source, locator.sl) || !location.end.agrees(source, locator.el) {
            let at = Some(Box::new(locator));
            return Err((TraceDrop::Locator(DropReason::InvalidRange), at));
        }
        if source[range] != node.content {
            return Err((TraceDrop::IdentifierMismatch, Some(Box::new(locator))));
        }
        Ok(TraceStep {
            kind: node.kind,
            locator,
        })
    }
}

/// Execution order, as E1 anchored it: a call's nested steps follow the call,
/// except that a source inside a call runs before the call returns.
fn flatten<'n>(nodes: &'n [Node], out: &mut Vec<&'n Node>) {
    for node in nodes {
        if node.kind == StepKind::SourceInCall {
            flatten(&node.children, out);
            out.push(node);
        } else {
            out.push(node);
            flatten(&node.children, out);
        }
    }
}

// Wire types: only the fields the adapter uses. `message`, `lines`,
// `metavars` and the other free text are never read.

#[derive(Deserialize)]
struct Output {
    results: Vec<Value>,
    #[serde(default)]
    errors: Vec<Value>,
    paths: Paths,
    #[serde(default)]
    skipped_rules: Vec<Value>,
}

#[derive(Deserialize)]
struct Paths {
    #[serde(default)]
    scanned: Vec<String>,
}

#[derive(Deserialize)]
struct Finding {
    check_id: String,
    extra: Extra,
}

#[derive(Deserialize)]
struct Extra {
    dataflow_trace: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    kind: StepKind,
    location: Location,
    content: String,
    #[serde(default)]
    children: Vec<Node>,
}

#[derive(Deserialize)]
struct Location {
    path: String,
    start: Position,
    end: Position,
}

/// Opengrep positions: one-based line, one-based column in UTF-8 bytes, and
/// a byte offset.
#[derive(Deserialize)]
struct Position {
    line: usize,
    col: usize,
    offset: usize,
}

impl Position {
    /// The reported line and byte column agree with the offset in `source`,
    /// whose line at the offset is `line`.
    fn agrees(&self, source: &str, line: usize) -> bool {
        let line_start = source[..self.offset]
            .rfind('\n')
            .map_or(0, |index| index + 1);
        self.line == line && self.col == self.offset - line_start + 1
    }
}
