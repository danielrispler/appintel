//! `analyze --deterministic-only`, in a straight line: snapshot the repository,
//! extract structural facts, store them as claims with their evidence, build
//! candidate flows, confirm them with Opengrep under the sandbox and record
//! each answer as a supported flow claim or an open question, with coverage.

use appintel_engine::opengrep::{Answer, EngineStatus, FlowCandidate, Outcome, StepKind, Unknown};
use appintel_engine::{rules, runner};
use appintel_extractor_ts::{
    CODE_EXTENSIONS, Compose, PackageManifest, TypeScript, is_hidden, walk_files_and_links,
};
use appintel_model::{
    EntityKind, Extraction, Extractor, Fact, FactKey, Locator, LocatorValidator, Origin,
    ParseManifestRecord, ParseStatus, StandingBasis, content_sha256,
};
use appintel_pack::Catalogue;
use appintel_runtime::{DataFolder, OPENGREP, Sandbox, is_masked};
use appintel_store::{
    AnswerSchema, Claim, ClaimTarget, Coverage, Evidence, IndexEntry, IndexOf, InputVersion,
    KnowledgeStore, Manifest, OpenQuestion, QuestionKind, Run, Snapshot, SqliteStore, UnitVersion,
    VerificationRecord,
};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::{self, Read},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const REDACTOR: &str = "appintel-redact";
/// M1 claims hold for the code of the run's snapshot.
const SCOPE: &str = "code";
const FLOW_CLAIM: &str = "data_reaches";

/// Analyse the folder's repository and record the run. Returns the run as stored.
pub fn analyze(
    folder: &DataFolder,
    store: &mut SqliteStore,
    started: SystemTime,
    excludes: &[String],
    catalogue: &Catalogue,
) -> io::Result<Run> {
    analyze_with(
        folder,
        store,
        started,
        excludes,
        catalogue,
        &mut Pinned(folder),
    )
}

/// The two computations a run reuses from the store when their inputs are
/// unchanged: extraction, through the extractor interface, and the engine scan.
pub(crate) trait Tools {
    fn extract(
        &mut self,
        extractor: &dyn Extractor,
        root: &Path,
        repository: &str,
    ) -> io::Result<Extraction>;
    /// `excluded` are the paths kept out of the scan: those the trusted
    /// scope excludes, and hidden paths, which are never analysed.
    fn confirm(
        &mut self,
        manifest: &Manifest,
        targets: &BTreeSet<String>,
        excluded: &BTreeSet<String>,
        candidates: &[FlowCandidate],
    ) -> io::Result<Outcome>;
}

/// The ported extractor and the pinned Opengrep under the sandbox.
struct Pinned<'a>(&'a DataFolder);

impl Tools for Pinned<'_> {
    fn extract(
        &mut self,
        extractor: &dyn Extractor,
        root: &Path,
        repository: &str,
    ) -> io::Result<Extraction> {
        extractor.extract(root, repository)
    }

    fn confirm(
        &mut self,
        manifest: &Manifest,
        targets: &BTreeSet<String>,
        excluded: &BTreeSet<String>,
        candidates: &[FlowCandidate],
    ) -> io::Result<Outcome> {
        let sandbox = Sandbox::new(self.0);
        runner::confirm_flows(&sandbox, self.0, manifest, targets, excluded, candidates)
    }
}

/// `analyze` with its tools supplied.
///
/// Reuse (decision 0005 section 6, model section 7). The extractor resolves
/// imports, router mounts, outbound route targets and Prisma models across
/// files, so every fact may depend on every unit it reads: its output is
/// kept under the snapshot's revision and the extractor's analysis fingerprint. An
/// engine answer is kept under the engine's input set (every code file it
/// scans, the resolver's inputs, its version and its rules) and the
/// candidate's two anchors.
pub(crate) fn analyze_with(
    folder: &DataFolder,
    store: &mut SqliteStore,
    started: SystemTime,
    excludes: &[String],
    catalogue: &Catalogue,
    tools: &mut impl Tools,
) -> io::Result<Run> {
    let root = folder.repository();
    let repository = crate::repository::key(root)?;
    // The trusted analysis scope (`--exclude`): no extractor's facts from a
    // path outside it are kept, and coverage lists those paths as not
    // examined. The TypeScript extractor's fingerprint holds the patterns,
    // so a scope change re-extracts and changes the evaluation basis.
    let scope = appintel_extractor_ts::Scope::new(excludes)?;
    let (manifest, masked, hidden, configs, links) = scan(root)?;
    let listing: String = manifest
        .iter()
        .map(|(path, hash)| format!("{path}\t{hash}\n"))
        .collect();
    let revision = format!("working:{}", content_sha256(listing.as_bytes()));
    let snapshot = Snapshot {
        repository: repository.clone(),
        revision: revision.clone(),
    };
    store
        .write_manifest(&snapshot, &manifest, None)
        .map_err(io::Error::other)?;

    let typescript = TypeScript {
        excludes: excludes.to_vec(),
        providers: catalogue.packages.clone(),
    };
    // Every extractor is driven through the extractor interface (decision
    // 0010); none is named below this list.
    let extractors: [&dyn Extractor; 3] = [&typescript, &PackageManifest, &Compose];
    // Results computed by this run, to keep for the next one.
    let mut fresh = Vec::new();
    // Extraction is kept after redaction, so the redaction rules key it too.
    // The whole loaded catalogue keys it, not only the package list the
    // TypeScript extractor reads.
    let extraction_fingerprint = format!(
        "{} {REDACTOR}/{} catalogue/{}",
        extractors
            .iter()
            .map(|extractor| format!("{}/{}", extractor.name(), extractor.fingerprint()))
            .collect::<Vec<_>>()
            .join(" "),
        appintel_redact::fingerprint(),
        catalogue.sha256
    );
    // The resolver follows links, which the manifest skips, so what each
    // resolver-input link resolves to keys the extraction too.
    let followed: String = (links.iter())
        .map(|(path, resolved)| format!("\nlink\t{path}\t{resolved}"))
        .collect();
    let key = content_sha256(format!("{extraction_fingerprint}\n{revision}{followed}").as_bytes());
    let cached = store.cached(&repository, &key).map_err(io::Error::other)?;
    let reused = cached.is_some();
    // Each extractor's in-scope facts and parse manifest, in the order of
    // `extractors`. Out-of-scope facts are dropped before the result is kept.
    let extracted: Vec<(Vec<Fact>, Vec<ParseManifestRecord>)> = match cached {
        Some(result) => serde_json::from_str(&result)?,
        None => {
            let mut results = Vec::new();
            for extractor in extractors {
                let extraction = tools.extract(extractor, root, &repository)?;
                let mut found = extraction.facts;
                let mut parsed = extraction.manifest;
                found.retain(|fact| !scope.excludes(&fact.unit.path));
                for record in &mut parsed {
                    if scope.excludes(&record.path) {
                        record.status = ParseStatus::Excluded;
                    }
                }
                results.push((redacted(found), parsed));
            }
            fresh.push((key.clone(), serde_json::to_string(&results)?));
            results
        }
    };
    let mut validator = LocatorValidator::new(root, &manifest)?;
    // Each fact with the index of the extractor that produced it.
    let mut facts: Vec<(usize, Fact)> = Vec::new();
    let mut dropped = Vec::new();
    for (origin, (found, _)) in extracted.iter().enumerate() {
        let before = validator.dropped().len();
        facts.extend(
            found
                .iter()
                .filter(|fact| validator.read(&fact.unit).is_some())
                .map(|fact| (origin, fact.clone())),
        );
        dropped.push((validator.dropped().len() - before) as i64);
    }
    // The structural index is built from the redacted facts (model section 5),
    // under the extraction's input set, so a run under another scope keeps
    // its own. Definitions feed only the index; claims, counts and candidates
    // are made from the other facts.
    let index = IndexOf {
        snapshot: &snapshot,
        input_set: &key,
    };
    store
        .write_index(index, &index_entries(facts.iter().map(|(_, fact)| fact)))
        .map_err(io::Error::other)?;
    facts.retain(|(_, fact)| !matches!(fact.key, FactKey::Definition { .. }));
    let rules_hash = content_sha256(
        rules::generate()
            .map_err(io::Error::other)?
            .to_string()
            .as_bytes(),
    );
    let millis = started
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_millis();
    let mut run = Run {
        id: format!("run-{millis}-{}", &revision["working:".len()..][..12]),
        snapshot,
        started_at: rfc3339(started),
        analyser_fingerprint: format!(
            "{extraction_fingerprint} {}/{} o1/{rules_hash}",
            OPENGREP.name, OPENGREP.version
        ),
        entities: BTreeMap::new(),
        claims: Vec::new(),
        coverage: BTreeMap::new(),
        questions: BTreeSet::new(),
    };
    // An extractor does not say which units each fact read (the TypeScript
    // extractor resolves across files), so an extraction claim rests on its
    // extractor and on the whole extraction's input set: the snapshot, with
    // tsconfig `paths` and every other resolver input, under every
    // extractor's fingerprint.
    let origins: Vec<BTreeSet<InputVersion>> = extractors
        .iter()
        .map(|extractor| {
            BTreeSet::from([
                InputVersion {
                    kind: "extractor".into(),
                    key: extractor.name().into(),
                    version: extractor.fingerprint(),
                },
                InputVersion {
                    kind: "extractor_input_set".into(),
                    key: extractor.name().into(),
                    version: key.clone(),
                },
            ])
        })
        .collect();
    let mut basis: BTreeSet<InputVersion> = origins.iter().flatten().cloned().collect();
    let methods: Vec<(&str, String)> = extractors
        .iter()
        .map(|extractor| {
            let name = extractor.name();
            (name, format!("{name} {}", extractor.fingerprint()))
        })
        .collect();
    add_facts(&mut run, &manifest, &facts, &origins, &methods);
    if !excludes.is_empty() {
        let outside: BTreeSet<String> = (manifest.keys())
            .filter(|path| scope.excludes(path))
            .cloned()
            .collect();
        run.coverage.insert(
            "scope".into(),
            coverage(
                "completed",
                &format!(
                    "paths matching the trusted --exclude patterns are not examined: {}",
                    excludes.join(", ")
                ),
                [("not_examined".into(), outside.clone())].into(),
                [("not_examined".into(), outside.len() as i64)].into(),
            ),
        );
    }
    run.coverage.insert(
        "snapshot".into(),
        coverage(
            "completed",
            "",
            [("masked".into(), masked.clone())].into(),
            [("units".into(), manifest.len() as i64)].into(),
        ),
    );
    let redacted = facts
        .iter()
        .filter(|(_, fact)| matches!(fact.key, FactKey::Redaction { .. }))
        .count();
    run.coverage.insert(
        "redaction".into(),
        coverage(
            "completed",
            &format!(
                "best-effort: secrets by gitleaks {} rules with their entropy thresholds; \
                 email, phone, IBAN and card numbers; file paths are not redacted",
                appintel_redact::GITLEAKS_VERSION
            ),
            BTreeMap::new(),
            [("redacted".into(), redacted as i64)].into(),
        ),
    );
    for (origin, (extractor, (_, parsed))) in extractors.iter().zip(&extracted).enumerate() {
        let mut units = BTreeMap::new();
        for status in parsed {
            let name = match status.status {
                ParseStatus::Parsed => "parsed",
                ParseStatus::ParseError => "parse_error",
                ParseStatus::Excluded => "excluded",
            };
            units
                .entry(name.to_owned())
                .or_insert_with(BTreeSet::new)
                .insert(status.path.clone());
        }
        let found = facts.iter().filter(|(by, _)| *by == origin).count();
        let mut entry = coverage(
            "completed",
            "",
            units,
            [
                ("facts".into(), found as i64),
                ("locator_dropped".into(), dropped[origin]),
                ("reused".into(), i64::from(reused)),
            ]
            .into(),
        );
        entry.support = extractor.declaration().support;
        run.coverage.insert(extractor.name().into(), entry);
    }

    let facts: Vec<Fact> = facts.into_iter().map(|(_, fact)| fact).collect();
    third_parties::add(&mut run, &facts, catalogue);
    let (candidates, counts) = candidates(&validator, &facts);
    run.coverage.insert(
        "candidates".into(),
        coverage("completed", "", BTreeMap::new(), counts),
    );
    if candidates.is_empty() {
        run.coverage.insert(
            "opengrep".into(),
            coverage(
                "not_run",
                "no candidate flows",
                BTreeMap::new(),
                BTreeMap::new(),
            ),
        );
    } else {
        // Opengrep reads import `paths` from the root's tsconfig.build.json,
        // else its tsconfig.json, whatever the scope (Ts_modules.ml in
        // v2.1.0). One outside the scope, or not a regular file the manifest
        // holds, could choose which module a trace enters.
        let untrusted_paths = ["tsconfig.build.json", "tsconfig.json"]
            .into_iter()
            .find(|name| root.join(name).exists())
            .filter(|name| scope.excludes(name) || !manifest.contains_key(*name));
        let (answers, engine, computed) = confirm(
            store,
            tools,
            &repository,
            (
                &manifest,
                &masked,
                &hidden,
                &configs,
                &links,
                untrusted_paths,
                &scope,
            ),
            &rules_hash,
            &candidates,
            &mut fresh,
        )?;
        let inputs = engine_inputs(&rules_hash, computed);
        add_flows(&mut run, &manifest, &candidates, &answers, &inputs);
        basis.extend(inputs);
        run.coverage.insert("opengrep".into(), engine);
    }
    // A claim is visible at a snapshot only if its inputs are in the
    // snapshot's basis (model section 6). The run keeps its own inputs too,
    // since another run of this snapshot may replace the snapshot's before
    // this one is evaluated; both are recorded with the run, in one
    // transaction, so no reader sees the run without them.
    store
        .record_run_with_inputs(&run, &basis)
        .map_err(io::Error::other)?;
    // A result is kept under this snapshot's fingerprints only if the
    // repository did not change while it was computed.
    if !fresh.is_empty() && scan(root)? == (manifest, masked, hidden, configs, links) {
        store.cache(&repository, &fresh).map_err(io::Error::other)?;
    }
    Ok(run)
}

/// Answer each candidate from the answers kept for the engine's input set
/// and ask the engine only about the others. The read set of an engine
/// result is every code file it scans and every resolver input, plus its
/// version and rules (model section 7), so a change to any of them asks
/// about every candidate again. Only answers from a completed scan are kept.
/// Also returns the engine input set's identity, that read set's hash.
///
/// The trusted scope binds the engine too: it is given only the in-scope
/// manifest, so a trace through an out-of-scope file fails its locator check
/// and is no evidence; it does not scan the out-of-scope files, nor hidden
/// ones, which are never analysed; and its read set is the in-scope code
/// files and resolver inputs, so a scope change changes it.
///
/// Opengrep also reads tsconfig files outside the scope and under hidden
/// paths: each one's `exclude` narrows its scan, so every tsconfig is in its
/// read set, and it follows links, so what each resolver-input link resolves
/// to is too. A root config it takes import `paths` from that is outside the
/// scope (`untrusted_paths`) keeps it from running: every candidate is left
/// unknown, with coverage naming the config, nothing is reused, and the input
/// set names the stop, so no flow an earlier scan confirmed rests on it.
fn confirm(
    store: &SqliteStore,
    tools: &mut impl Tools,
    repository: &str,
    (manifest, masked, hidden, configs, links, untrusted_paths, scope): (
        &Manifest,
        &BTreeSet<String>,
        &BTreeSet<String>,
        &Manifest,
        &Manifest,
        Option<&str>,
        &appintel_extractor_ts::Scope,
    ),
    rules_hash: &str,
    candidates: &[Candidate],
    fresh: &mut Vec<(String, String)>,
) -> io::Result<(Vec<Answer>, Coverage, String)> {
    let (in_scope, excluded): (Manifest, Manifest) = manifest
        .iter()
        .map(|(path, hash)| (path.clone(), hash.clone()))
        .partition(|(path, _)| !scope.excludes(path));
    // Hidden paths are never analysed, so they are kept out of the scan too.
    let excluded: BTreeSet<String> = excluded.into_keys().chain(hidden.iter().cloned()).collect();
    // Masked code files stay in the targets, so coverage names them.
    let targets: BTreeSet<String> = in_scope
        .keys()
        .chain(masked.iter().filter(|path| !scope.excludes(path)))
        .filter(|path| is_code(path))
        .cloned()
        .collect();
    // Opengrep also reads the resolver's inputs: it parses TypeScript's
    // module-only extensions and resolves imports through tsconfig `paths`.
    let resolution = in_scope.keys().filter(|path| is_resolution_input(path));
    let mut inputs: String = targets
        .iter()
        .chain(resolution)
        .map(|path| {
            let hash = manifest.get(path).map_or("masked", String::as_str);
            format!("{path}\t{hash}\n")
        })
        .collect();
    for (path, hash) in configs {
        inputs.push_str(&format!("tsconfig\t{path}\t{hash}\n"));
    }
    // It follows links, which the manifest skips.
    for (path, resolved) in links {
        inputs.push_str(&format!("link\t{path}\t{resolved}\n"));
    }
    // A stopped engine answers nothing, so its input set is its own and no
    // flow an earlier scan of the same files confirmed rests on it.
    if let Some(config) = untrusted_paths {
        inputs.push_str(&format!("stopped\t{config}\n"));
    }
    let key = content_sha256(
        format!(
            "{} {}\n{rules_hash}\n{inputs}",
            OPENGREP.name, OPENGREP.version
        )
        .as_bytes(),
    );
    let cached = match untrusted_paths {
        Some(_) => None,
        None => store.cached(repository, &key).map_err(io::Error::other)?,
    };
    let (mut engine, mut kept): (Option<Coverage>, BTreeMap<String, Answer>) = match cached {
        Some(result) => {
            let (coverage, answers) = serde_json::from_str(&result)?;
            (Some(coverage), answers)
        }
        None => (None, BTreeMap::new()),
    };
    let anchors = |candidate: &Candidate| {
        let request = &candidate.request;
        serde_json::to_string(&(&request.source, &request.sink, &request.sink_excludes))
            .expect("locators serialise")
    };
    let ask: Vec<&Candidate> = candidates
        .iter()
        .filter(|candidate| !kept.contains_key(&anchors(candidate)))
        .collect();
    let mut incomplete = BTreeMap::new();
    if !ask.is_empty() {
        let requests: Vec<FlowCandidate> = ask.iter().map(|c| c.request.clone()).collect();
        let outcome = match untrusted_paths {
            Some(config) => Outcome {
                answers: vec![Answer::Unknown(Unknown::EngineIncomplete); requests.len()],
                coverage: appintel_engine::opengrep::Coverage {
                    engine: EngineStatus::NotStarted {
                        reason: format!(
                            "Opengrep would take import paths from {config}, which is outside \
                             the analysis scope or not a regular file"
                        ),
                    },
                    scanned: BTreeSet::new(),
                    not_scanned: targets.clone(),
                    interfile_omitted: BTreeSet::new(),
                    interfile_omitted_unnamed: 0,
                    failed: BTreeSet::new(),
                    other_errors: 0,
                    skipped_rules: 0,
                },
                dropped: Vec::new(),
            },
            None => tools.confirm(&in_scope, &targets, &excluded, &requests)?,
        };
        let completed = outcome.coverage.engine == EngineStatus::Completed;
        let scanned = engine_coverage(&outcome);
        let answered = if completed {
            &mut kept
        } else {
            &mut incomplete
        };
        for (candidate, answer) in ask.iter().zip(outcome.answers) {
            answered.insert(anchors(candidate), answer);
        }
        if completed {
            fresh.push((key.clone(), serde_json::to_string(&(&scanned, &kept))?));
        }
        engine = Some(scanned);
    }
    let mut engine = engine.expect("kept answers are kept with their scan's coverage");
    engine.counts.extend([
        ("asked".into(), ask.len() as i64),
        ("reused".into(), (candidates.len() - ask.len()) as i64),
    ]);
    let answers = candidates
        .iter()
        .map(|candidate| {
            let anchors = anchors(candidate);
            incomplete
                .remove(&anchors)
                .or_else(|| kept.get(&anchors).cloned())
                .expect("every candidate is answered")
        })
        .collect();
    Ok((answers, engine, key))
}

/// The redaction pass, run before anything is kept (threat model section 6):
/// over key fields, such as a route path, and attributes alike, recording
/// each redaction as a fact.
fn redacted(facts: Vec<Fact>) -> Vec<Fact> {
    let mut facts = appintel_redact::redactor().redact_facts(facts);
    // Redaction is best-effort: gitleaks' stopwords let a token such as
    // `?token=CANARY-URL-TOKEN-0d4e` through (security test 5). Keep only
    // anchor ranges, the architecture fields and the M3 site attributes
    // below. Full URL templates are discarded even after redaction.
    for fact in &mut facts {
        fact.attrs.retain(|name, _| {
            matches!(
                name.as_str(),
                "call_end"
                    | "call_excludes"
                    | "function_range"
                    | "external_host"
                    | "same_origin"
                    | "transport_scheme"
                    | "datastore_type"
                    | "compose_ports"
                    | "endpoint"
                    | "sdk_level"
                    | "data_transfer"
                    | "where_fields"
                    | "may_delete_related"
                    | "registration"
            )
        });
    }
    facts
}

/// The snapshot's structural index: each definition, import and call fact,
/// in file and byte order. An import or call is scoped to its enclosing
/// function's symbol path, or to its module.
fn index_entries<'a>(facts: impl Iterator<Item = &'a Fact>) -> Vec<IndexEntry> {
    let text = |field: &appintel_model::KeyField| field.value().unwrap_or("unresolved").to_owned();
    let mut entries: Vec<IndexEntry> = facts
        .filter_map(|fact| {
            let at = fact.unit.clone();
            let scope = fact.function.as_ref().map(|f| f.symbol.clone());
            Some(match &fact.key {
                FactKey::Definition { symbol, kind } => IndexEntry::Definition {
                    symbol: text(symbol),
                    kind: text(kind),
                    at,
                },
                FactKey::ImportResolution { target } => IndexEntry::Import {
                    scope,
                    target: text(target),
                    at,
                },
                FactKey::CallEdge { target } => IndexEntry::Call {
                    scope,
                    target: text(target),
                    at,
                },
                _ => return None,
            })
        })
        .collect();
    entries.sort_by_key(|entry| {
        let (IndexEntry::Definition { at, .. }
        | IndexEntry::Import { at, .. }
        | IndexEntry::Call { at, .. }) = entry;
        (at.path.clone(), at.start_byte, at.end_byte)
    });
    entries
}

/// What a flow claim rests on besides its units: the engine, its rules and
/// the engine input set computed for the snapshot (model sections 6 and 7).
fn engine_inputs(rules_hash: &str, input_set: String) -> BTreeSet<InputVersion> {
    BTreeSet::from([
        InputVersion {
            kind: "engine".into(),
            key: OPENGREP.name.into(),
            version: OPENGREP.version.into(),
        },
        InputVersion {
            kind: "rules".into(),
            key: "o1".into(),
            version: rules_hash.into(),
        },
        InputVersion {
            kind: "engine_input_set".into(),
            key: OPENGREP.name.into(),
            version: input_set,
        },
    ])
}

fn is_code(path: &str) -> bool {
    CODE_EXTENSIONS.iter().any(|e| path.ends_with(e))
}

/// Files the extractor's module resolver reads, or may resolve an import to,
/// besides code: package manifests, tsconfig files, JSON modules, the pnpm
/// workspace file and TypeScript's module-only extensions. Reuse is keyed on
/// the manifest, so each of them must be in it.
fn is_resolution_input(path: &str) -> bool {
    path == "pnpm-workspace.yaml" || [".json", ".mts", ".cts"].iter().any(|e| path.ends_with(e))
}

/// Artifact inputs outside the code and resolver file sets. Package manifests
/// are resolver inputs, and Drizzle configs use the existing code or resolver
/// extensions.
fn is_artifact(path: &str) -> bool {
    path.ends_with(".prisma") || appintel_extractor_ts::is_compose_file(Path::new(path))
}

/// What [`scan`] returns: the manifest, the masked paths, the hidden paths,
/// the tsconfig hashes and the resolver-input links.
type Scanned = (
    Manifest,
    BTreeSet<String>,
    BTreeSet<String>,
    Manifest,
    Manifest,
);

/// Hash the units extraction reads outside hidden paths. Masked files are
/// recorded by path only and their contents are never read. Also returns the
/// hidden paths, each at its first hidden component (a directory once), the
/// hash of every tsconfig file Opengrep may read, hidden ones included, and
/// every symlink named as a resolver input (a tsconfig, say), hidden or not,
/// with what it resolves to ([`resolved_link`]): the manifest skips links,
/// but Opengrep and the resolver follow them.
fn scan(root: &Path) -> io::Result<Scanned> {
    let mut manifest = Manifest::new();
    let mut masked = BTreeSet::new();
    let mut hidden = BTreeSet::new();
    let mut configs = Manifest::new();
    let mut links = Manifest::new();
    let link = |path: &Path| {
        let name = path
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "non-UTF-8 path"))?;
        if is_resolution_input(name) && !is_masked(name) {
            links.insert(name.to_owned(), resolved_link(root, &root.join(path)));
        }
        Ok(())
    };
    let visit = |path: &Path, mut file: std::fs::File| {
        let path = path
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "non-UTF-8 path"))?;
        let name = path.rsplit('/').next().unwrap_or(path);
        let config = name == "tsconfig.json" || name == "tsconfig.build.json";
        let hidden_path = is_hidden(Path::new(path));
        if is_masked(path) {
            masked.insert(path.to_owned());
            return Ok(());
        }
        if hidden_path {
            let parts: Vec<&str> = path.split('/').collect();
            let top = parts.iter().position(|part| part.starts_with('.'));
            hidden.insert(parts[..=top.expect("a hidden path has a hidden part")].join("/"));
        }
        let unit =
            !hidden_path && (is_code(path) || is_artifact(path) || is_resolution_input(path));
        if unit || config {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            let hash = content_sha256(&bytes);
            if config {
                configs.insert(path.to_owned(), hash.clone());
            }
            if unit {
                manifest.insert(path.to_owned(), hash);
            }
        }
        Ok(())
    };
    walk_files_and_links(root, visit, link)?;
    Ok((manifest, masked, hidden, configs, links))
}

/// A symlink's real target, relative to the repository root, and the hash of
/// the regular file it resolves to, or `unresolved`. Recording the real path,
/// not the link text, catches a switch of any link along the way. A target
/// outside the repository is recorded as such and never read. The content is
/// hashed, never kept.
fn resolved_link(root: &Path, path: &Path) -> String {
    let Ok(target) = path.canonicalize() else {
        return "unresolved".to_owned();
    };
    let inside = root
        .canonicalize()
        .ok()
        .and_then(|root| target.strip_prefix(&root).ok().map(Path::to_path_buf));
    let Some(relative) = inside else {
        return "outside the repository".to_owned();
    };
    format!("{}\t{}", relative.to_string_lossy(), link_content(&target))
}

/// The most of a link's target read to hash it. A resolver input is small;
/// the cap bounds the read even if the checkout changes during the scan.
const LINK_TARGET_LIMIT: u64 = 1 << 20;

/// The hash of the regular file at `target`, opened without following a
/// final symlink (one swapped in after `canonicalize`) and read up to
/// [`LINK_TARGET_LIMIT`]; `unresolved` or `too large` otherwise.
fn link_content(target: &Path) -> String {
    use rustix::fs::{Mode, OFlags, open};
    use std::io::Read;
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let Ok(file) = open(target, flags, Mode::empty()).map(std::fs::File::from) else {
        return "unresolved".to_owned();
    };
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return "unresolved".to_owned();
    }
    let mut bytes = Vec::new();
    match file.take(LINK_TARGET_LIMIT + 1).read_to_end(&mut bytes) {
        Ok(_) if bytes.len() as u64 > LINK_TARGET_LIMIT => "too large".to_owned(),
        Ok(_) => content_sha256(&bytes),
        Err(_) => "unresolved".to_owned(),
    }
}

fn coverage(
    status: &str,
    detail: &str,
    units: BTreeMap<String, BTreeSet<String>>,
    counts: BTreeMap<String, i64>,
) -> Coverage {
    Coverage {
        status: status.into(),
        detail: detail.into(),
        // The store keeps unit rows only; an empty status is no rows.
        units: units
            .into_iter()
            .filter(|(_, paths)| !paths.is_empty())
            .collect(),
        counts,
        support: BTreeMap::new(),
    }
}

fn class(key: &FactKey) -> String {
    serde_json::to_value(key).expect("fact keys serialise")["class"]
        .as_str()
        .expect("fact keys carry a class")
        .to_owned()
}

/// The fact's key fields as canonical JSON: identifiers only, never other
/// attributes, except the site attributes a check reads from the claim (each
/// only when the extractor recorded it): an SDK call's level and data
/// transfer mark, and the endpoint on a direct call or client region, so
/// otherwise identical calls to different recipients keep separate evidence; an ORM
/// site's where-clause fields, so a subject-targeted deletion is told from a
/// clean-up job, and whether its payload may delete related records; and an
/// Express registration's router and order, so a guard counts only for the
/// routes registered after it (#140).
fn key_text(fact: &Fact) -> String {
    let mut key = serde_json::to_value(&fact.key).expect("fact keys serialise")["key"].take();
    let names: &[&str] = match fact.key {
        FactKey::OutboundCall { .. } => &["sdk_level", "data_transfer", "endpoint"],
        FactKey::ClientRegion { .. } => &["endpoint"],
        FactKey::OrmSite { .. } => &["where_fields", "may_delete_related"],
        FactKey::RouteHandler { .. } | FactKey::Middleware { .. } | FactKey::AccessGuard { .. } => {
            &["registration"]
        }
        _ => &[],
    };
    for name in names {
        if let Some(value) = fact.attrs.get(*name) {
            key[*name] = value.clone();
        }
    }
    key.to_string()
}

/// The entity a fact is about: a declared service, its enclosing function, or its file.
fn subject_entity(fact: &Fact, repository: &str) -> (String, EntityKind) {
    if let FactKey::ComposeService { name, .. } = &fact.key
        && let Some(name) = name.value().filter(|name| !name.is_empty())
    {
        return (format!("service:{repository}/{name}"), EntityKind::Service);
    }
    if let Some((_, name)) = package_root(fact) {
        return (format!("service:{repository}/{name}"), EntityKind::Service);
    }
    match &fact.function {
        Some(_) => (fact_scope(fact), EntityKind::Function),
        None => (format!("file:{}", fact.unit.path), EntityKind::File),
    }
}

/// A package manifest's directory and its service name: the package's name,
/// or for a nested root that names none, the directory.
fn package_root(fact: &Fact) -> Option<(&str, &str)> {
    let FactKey::WorkspacePackage { name } = &fact.key else {
        return None;
    };
    let root = fact.unit.path.rsplit_once('/').map_or("", |(root, _)| root);
    match name.value()? {
        "" if root.is_empty() => None,
        "" => Some((root, root)),
        name => Some((root, name)),
    }
}

/// Find the service name of the nearest package root for a file in the repository.
fn package_service<'a>(path: &str, packages: &BTreeMap<&str, &'a str>) -> &'a str {
    let mut directory = path;
    while let Some((parent, _)) = directory.rsplit_once('/') {
        if let Some(name) = packages.get(parent) {
            return name;
        }
        directory = parent;
    }
    packages.get("").copied().unwrap_or(".")
}

/// The entity a fact points to, when its target key is known. A resolved
/// repository target is a function when one was attributed, else a symbol.
fn target_entity(
    fact: &Fact,
    repository: &str,
    functions: &BTreeSet<String>,
    packages: &BTreeMap<&str, &str>,
) -> Option<(String, EntityKind)> {
    let target = match &fact.key {
        FactKey::ComposeService { name, .. } if fact.attrs.contains_key("datastore_type") => {
            let name = name.value()?;
            return Some((
                format!(
                    "datastore:{repository}/{name}@{repository}/definition:{}#{name}",
                    fact.unit.path
                ),
                EntityKind::Datastore,
            ));
        }
        FactKey::Datasource { name, env, .. } if fact.key.is_resolved() => {
            let service = package_service(&fact.unit.path, packages);
            let binding = match env.value()? {
                "" => format!("definition:{}#{}", fact.unit.path, name.value()?),
                env => format!("env:{env}"),
            };
            return Some((
                format!("datastore:{repository}/{service}@{repository}/{binding}"),
                EntityKind::Datastore,
            ));
        }
        FactKey::RouteHandler { method, path, .. } if fact.key.is_resolved() => {
            let service = package_service(&fact.unit.path, packages);
            return Some((
                format!(
                    "endpoint:{repository}/{service}/http/{}{}",
                    method.value()?,
                    path.value()?
                ),
                EntityKind::Endpoint,
            ));
        }
        FactKey::ServerAction { name } if fact.key.is_resolved() => {
            let service = package_service(&fact.unit.path, packages);
            return Some((
                format!(
                    "endpoint:{repository}/{service}/next-action/{}#{}",
                    fact.unit.path,
                    name.value()?
                ),
                EntityKind::Endpoint,
            ));
        }
        FactKey::OutboundCall { .. } => {
            let host = fact.attrs.get("external_host")?.as_str()?;
            if host.contains('<') {
                return None;
            }
            let address = host
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .map(|ip| ip.to_canonical());
            let private = match address {
                Ok(std::net::IpAddr::V4(ip)) => {
                    ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified()
                }
                Ok(std::net::IpAddr::V6(ip)) => {
                    ip.is_unique_local()
                        || ip.is_loopback()
                        || ip.is_unicast_link_local()
                        || ip.is_unspecified()
                }
                Err(_) => {
                    !host.contains('.') || host.ends_with(".local") || host.ends_with(".localhost")
                }
            };
            let key = if private {
                format!("external_host:{repository}/{host}")
            } else {
                format!("external_host:{host}")
            };
            return Some((key, EntityKind::ExternalHost));
        }
        FactKey::DataField {
            orm,
            container,
            path,
        } => {
            if *orm == appintel_model::Orm::Unresolved {
                return None;
            }
            // The ORM by its stored name, as the fact key serialises it.
            let orm = serde_json::to_value(orm).expect("ORMs serialise");
            let orm = orm.as_str().expect("an ORM serialises as text");
            let container = container.value()?.replace('%', "%25").replace('/', "%2F");
            let path = path.value()?;
            return Some((
                format!("data_field:{repository}/{orm}/{container}/{path}"),
                EntityKind::DataField,
            ));
        }
        FactKey::PackageDependency { purl } => {
            return purl
                .value()
                .filter(|purl| !purl.is_empty())
                .map(|purl| (purl.to_owned(), EntityKind::Package));
        }
        FactKey::CallEdge { target } | FactKey::ImportResolution { target } => target.value()?,
        _ => return None,
    };
    if let Some(symbol) = target.strip_prefix("repo:") {
        let function = format!("function:{symbol}");
        Some(if functions.contains(&function) {
            (function, EntityKind::Function)
        } else {
            (format!("symbol:{symbol}"), EntityKind::Symbol)
        })
    } else {
        target
            .strip_prefix("ext:")
            .map(|symbol| (format!("external:{symbol}"), EntityKind::ExternalSymbol))
    }
}

fn unit(run: &Run, manifest: &Manifest, path: &str) -> UnitVersion {
    UnitVersion {
        repository: run.snapshot.repository.clone(),
        path: path.into(),
        content_hash: manifest[path].clone(),
    }
}

fn place(locator: &Locator) -> String {
    format!("{}:{}:{}", locator.path, locator.sl, locator.sc)
}

/// One claim per (subject, fact class, target), with one evidence item per site.
/// The extraction is its own evidence check (overview section 5), and no M1
/// claim type declares verification criteria, so each enters supported. Each
/// fact comes with the index of its extractor, whose `inputs` the claim rests
/// on and whose `methods` entry (its name, and its name and fingerprint)
/// names the check.
fn add_facts(
    run: &mut Run,
    manifest: &Manifest,
    facts: &[(usize, Fact)],
    inputs: &[BTreeSet<InputVersion>],
    methods: &[(&str, String)],
) {
    // (subject, predicate, entity target, value target) to each site, with its extractor.
    type Sites<'a> = Vec<(usize, &'a Fact)>;
    let mut grouped: BTreeMap<(String, String, Option<String>, String), Sites> = BTreeMap::new();
    let functions = facts
        .iter()
        .map(|(_, fact)| fact)
        .filter(|fact| fact.function.is_some())
        .map(fact_scope)
        .collect();
    let packages = facts
        .iter()
        .filter_map(|(_, fact)| package_root(fact))
        .collect();
    for (origin, fact) in facts {
        let site = (*origin, fact);
        let (subject, kind) = subject_entity(fact, &run.snapshot.repository);
        run.entities.insert(subject.clone(), kind.as_str().into());
        if let Some(ports) = fact
            .attrs
            .get("compose_ports")
            .and_then(|ports| ports.as_array())
        {
            for port in ports {
                grouped
                    .entry((
                        subject.clone(),
                        "compose_port".into(),
                        None,
                        port.to_string(),
                    ))
                    .or_default()
                    .push(site);
            }
        }
        let (entity, value) =
            match target_entity(fact, &run.snapshot.repository, &functions, &packages) {
                Some((key, kind)) => {
                    run.entities.insert(key.clone(), kind.as_str().into());
                    let property = match kind {
                        EntityKind::ExternalHost => Some("transport_scheme"),
                        EntityKind::Datastore => Some("datastore_type"),
                        _ => None,
                    };
                    if let Some(name) = property
                        && let Some(value) = fact.attrs.get(name).and_then(|v| v.as_str())
                    {
                        grouped
                            .entry((key.clone(), name.into(), None, value.into()))
                            .or_default()
                            .push(site);
                    }
                    let relationship = match (&fact.key, kind) {
                        (FactKey::ComposeService { .. }, _) => Some("compose_datastore"),
                        (_, EntityKind::Endpoint) => Some("implements_endpoint"),
                        (_, EntityKind::ExternalHost) => Some("external_host"),
                        _ => None,
                    };
                    if let Some(relationship) = relationship {
                        grouped
                            .entry((
                                subject.clone(),
                                relationship.into(),
                                Some(key),
                                String::new(),
                            ))
                            .or_default()
                            .push(site);
                        (None, key_text(fact))
                    } else {
                        (Some(key), String::new())
                    }
                }
                None => (None, key_text(fact)),
            };
        grouped
            .entry((subject, class(&fact.key), entity, value))
            .or_default()
            .push(site);
    }
    let standing = StandingBasis {
        evidence_checked_without_ai: true,
        ..Default::default()
    }
    .standing();
    for ((subject, predicate, entity, value), mut sites) in grouped {
        sites.sort_by_key(|(_, fact)| (fact.unit.path.clone(), fact.unit.start_byte));
        let origins: BTreeSet<usize> = sites.iter().map(|(origin, _)| *origin).collect();
        let method = (origins.iter())
            .map(|&origin| methods[origin].1.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let found_by = (origins.iter())
            .map(|&origin| methods[origin].0)
            .collect::<Vec<_>>()
            .join(" and ");
        let shown = entity.clone().unwrap_or_else(|| value.clone());
        let more = match sites.len() {
            1 => String::new(),
            n => format!(" and {} more sites", n - 1),
        };
        run.claims.push(Claim {
            target: match entity {
                Some(key) => ClaimTarget::Entity(key),
                None => ClaimTarget::Value(value),
            },
            scope: SCOPE.into(),
            standing: standing.as_str().into(),
            confidence: "high".into(),
            units: sites
                .iter()
                .flat_map(|(_, fact)| {
                    std::iter::once(&fact.unit.path)
                        .chain(fact.function.as_ref().map(|function| &function.path))
                })
                .map(|path| unit(run, manifest, path))
                .collect(),
            inputs: origins
                .iter()
                .flat_map(|&origin| inputs[origin].iter().cloned())
                .collect(),
            evidence: sites
                .iter()
                .map(|(_, fact)| Evidence {
                    origin: Origin::StaticObservation,
                    role: "supports".into(),
                    source: run.snapshot.clone(),
                    locator: fact.unit.clone().into(),
                })
                .collect(),
            verification: vec![VerificationRecord {
                criterion: "evidence-exists".into(),
                version: "1".into(),
                method,
                result: standing.as_str().into(),
                established: format!(
                    "{found_by} found {predicate} {shown} at {}{more}",
                    place(&sites[0].1.unit)
                ),
            }],
            subject,
            predicate,
        });
    }
}

/// A candidate flow: its natural key, its destination's key and the anchors
/// handed to the engine.
#[derive(Debug, Clone)]
struct Candidate {
    flow: String,
    destination: String,
    request: FlowCandidate,
}

fn fact_scope(fact: &Fact) -> String {
    match &fact.function {
        Some(function) => format!("function:{}#{}", function.path, function.symbol),
        None => format!("module:{}", fact.unit.path),
    }
}

/// Pair each route handler or server action with sinks its scope can reach
/// over resolved calls. The anchors cover the entry function and the sink call.
fn candidates(
    validator: &LocatorValidator,
    facts: &[Fact],
) -> (Vec<Candidate>, BTreeMap<String, i64>) {
    let mut calls: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut triggers = BTreeMap::new();
    let mut sinks = Vec::new();
    for fact in facts {
        match &fact.key {
            FactKey::RouteHandler { .. } | FactKey::ServerAction { .. } => {
                triggers.entry(fact_scope(fact)).or_insert(fact);
            }
            // A construction or hand-off sends nothing itself, so it is no sink.
            FactKey::OutboundCall { .. }
                if matches!(
                    fact.attrs.get("sdk_level").and_then(|level| level.as_str()),
                    Some("construction" | "indirect")
                ) => {}
            FactKey::OrmSite { .. } | FactKey::OutboundCall { .. } => sinks.push(fact),
            FactKey::CallEdge { target } => {
                if let Some(symbol) = target.value().and_then(|t| t.strip_prefix("repo:")) {
                    calls
                        .entry(fact_scope(fact))
                        .or_default()
                        .insert(format!("function:{symbol}"));
                }
            }
            _ => {}
        }
    }
    sinks.sort_by_key(|fact| (fact.unit.path.clone(), fact.unit.start_byte));
    let mut sources = BTreeMap::new();
    // Destination keys: the site's ordinal among same-keyed sites in its scope.
    let mut ordinals: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut anchored = Vec::new();
    let mut without_extent = 0;
    for fact in &sinks {
        let label = format!("{}({})", class(&fact.key), labels(&fact.key));
        let scope = fact_scope(fact);
        let n = ordinals.entry((scope.clone(), label.clone())).or_default();
        let destination = format!("sink:{scope}/{label}#{n}");
        *n += 1;
        let span = fact
            .attrs
            .get("call_end")
            .and_then(|end| end.as_u64())
            .zip(
                sources
                    .entry(fact.unit.path.clone())
                    .or_insert_with(|| validator.unit_source(&fact.unit.path).ok())
                    .as_deref(),
            )
            .and_then(|(end, source)| {
                let span = Locator::from_source(
                    &fact.unit.path,
                    source,
                    fact.unit.start_byte..end as usize,
                )?;
                // Code in callbacks passed to the call, other than operator
                // operands, is not part of its extent.
                let excludes: Vec<std::ops::Range<usize>> = match fact.attrs.get("call_excludes") {
                    Some(ranges) => serde_json::from_value(ranges.clone()).ok()?,
                    None => Vec::new(),
                };
                let excludes = excludes
                    .into_iter()
                    .map(|range| Locator::from_source(&fact.unit.path, source, range))
                    .collect::<Option<Vec<_>>>()?;
                Some((span, excludes))
            });
        match span {
            Some(span) => anchored.push((scope, destination, span)),
            None => without_extent += 1,
        }
    }
    let mut out = Vec::new();
    for (scope, trigger) in &triggers {
        let path = trigger
            .function
            .as_ref()
            .map_or(&trigger.unit.path, |function| &function.path);
        let Some(source) = sources
            .entry(path.clone())
            .or_insert_with(|| validator.unit_source(path).ok())
            .as_deref()
            .and_then(|source| {
                let range = match &trigger.function {
                    Some(_) => {
                        serde_json::from_value(trigger.attrs.get("function_range")?.clone()).ok()?
                    }
                    None => 0..source.len(),
                };
                Locator::from_source(path, source, range)
            })
        else {
            continue;
        };
        let reached = reachable(&calls, scope);
        let anchor = match scope.strip_prefix("function:") {
            Some(function) => format!("entry:{function}"),
            None => scope.clone(),
        };
        for (sink_scope, destination, sink) in &anchored {
            if reached.contains(sink_scope.as_str()) {
                out.push(Candidate {
                    flow: format!("flow:{anchor}|{anchor}/input$|{destination}"),
                    destination: destination.clone(),
                    request: FlowCandidate {
                        source: source.clone(),
                        sink: sink.0.clone(),
                        sink_excludes: sink.1.clone(),
                    },
                });
            }
        }
    }
    let counts = [
        ("triggers".into(), triggers.len() as i64),
        ("sinks".into(), sinks.len() as i64),
        ("sinks_without_extent".into(), without_extent),
        ("candidates".into(), out.len() as i64),
    ]
    .into();
    (out, counts)
}

/// The key fields of a sink fact, comma-separated, as identifiers.
fn labels(key: &FactKey) -> String {
    let value = serde_json::to_value(key).expect("fact keys serialise");
    let fields: Vec<String> = match key {
        FactKey::OrmSite { .. } => ["orm", "model", "op"].to_vec(),
        _ => ["client", "package", "operation"].to_vec(),
    }
    .into_iter()
    .map(|field| value["key"][field].as_str().unwrap_or_default().to_owned())
    .collect();
    fields.join(",")
}

/// The scopes reachable from `start` over call edges, including `start`.
fn reachable<'a>(
    calls: &'a BTreeMap<String, BTreeSet<String>>,
    start: &'a str,
) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(scope) = queue.pop_front() {
        for next in calls.get(scope).into_iter().flatten().map(String::as_str) {
            if seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    seen
}

/// Record each candidate as a flow entity. An anchored trace makes a
/// supported `data_reaches` claim; an unknown answer an open question.
fn add_flows(
    run: &mut Run,
    manifest: &Manifest,
    candidates: &[Candidate],
    answers: &[Answer],
    inputs: &BTreeSet<InputVersion>,
) {
    let method = format!("{} {}", OPENGREP.name, OPENGREP.version);
    for (candidate, answer) in candidates.iter().zip(answers) {
        run.entities
            .insert(candidate.flow.clone(), EntityKind::Flow.as_str().into());
        run.entities.insert(
            candidate.destination.clone(),
            EntityKind::SinkSite.as_str().into(),
        );
        let traces = match answer {
            Answer::Observed(traces) => traces,
            Answer::Unknown(reason) => {
                run.questions.insert(OpenQuestion {
                    claim_type: FLOW_CLAIM.into(),
                    subject: candidate.flow.clone(),
                    scope: SCOPE.into(),
                    reason: match reason {
                        Unknown::EngineIncomplete => "engine_incomplete",
                        Unknown::EndpointNotAnalysed => "endpoint_not_analysed",
                        Unknown::NoAnchoredTrace => "no_anchored_trace",
                    }
                    .into(),
                    kind: QuestionKind::UnconfirmedFlow,
                    answer: AnswerSchema::YesNoWithReference,
                    ordering: Default::default(),
                });
                continue;
            }
        };
        // The adapter checked every step against the manifest and the source.
        let standing = StandingBasis {
            evidence_checked_without_ai: true,
            ..Default::default()
        }
        .standing();
        let steps = traces.iter().flat_map(|trace| &trace.steps);
        run.claims.push(Claim {
            subject: candidate.flow.clone(),
            predicate: FLOW_CLAIM.into(),
            target: ClaimTarget::Entity(candidate.destination.clone()),
            scope: SCOPE.into(),
            standing: standing.as_str().into(),
            // Path coverage is never complete (verification section 2).
            confidence: "medium".into(),
            units: steps
                .clone()
                .map(|step| unit(run, manifest, &step.locator.path))
                .collect(),
            inputs: inputs.clone(),
            evidence: steps
                .map(|step| Evidence {
                    origin: Origin::StaticObservation,
                    // The adapter anchored each trace's source and sink step.
                    role: match step.kind {
                        StepKind::Source => "source",
                        StepKind::Sink => "sink",
                        _ => "supports",
                    }
                    .into(),
                    source: run.snapshot.clone(),
                    locator: step.locator.clone().into(),
                })
                .collect(),
            verification: traces
                .iter()
                .map(|trace| VerificationRecord {
                    criterion: "anchored-trace".into(),
                    version: "1".into(),
                    method: method.clone(),
                    result: standing.as_str().into(),
                    established: format!(
                        "{method} rule {} traced {} to {} in {} steps",
                        trace.rule,
                        place(&trace.steps[0].locator),
                        place(&trace.steps[trace.steps.len() - 1].locator),
                        trace.steps.len()
                    ),
                })
                .collect(),
        });
    }
}

fn engine_coverage(outcome: &Outcome) -> Coverage {
    let c = &outcome.coverage;
    let (status, detail) = match &c.engine {
        EngineStatus::Completed => ("completed", String::new()),
        EngineStatus::NotStarted { reason } => ("not_started", reason.clone()),
        EngineStatus::TimedOut => ("timed_out", String::new()),
        EngineStatus::OutputCapped => ("output_capped", String::new()),
        EngineStatus::Failed { exit_code } => (
            "failed",
            exit_code.map_or("killed by a signal".into(), |code| {
                format!("exit code {code}")
            }),
        ),
        EngineStatus::MalformedOutput => ("malformed_output", String::new()),
    };
    coverage(
        status,
        &detail,
        [
            ("scanned".into(), c.scanned.clone()),
            ("not_scanned".into(), c.not_scanned.clone()),
            ("interfile_omitted".into(), c.interfile_omitted.clone()),
            ("failed".into(), c.failed.clone()),
        ]
        .into(),
        [
            (
                "interfile_omitted_unnamed".into(),
                c.interfile_omitted_unnamed as i64,
            ),
            ("other_errors".into(), c.other_errors as i64),
            ("skipped_rules".into(), c.skipped_rules as i64),
            ("dropped_traces".into(), outcome.dropped.len() as i64),
        ]
        .into(),
    )
}

/// UTC, millisecond precision, so that start times sort as text.
fn rfc3339(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = since.as_secs() as i64;
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60,
        since.subsec_millis()
    )
}

mod third_parties;

#[cfg(test)]
pub(crate) mod tests;
