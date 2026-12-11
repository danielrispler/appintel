//! Business context (`business-context.md` sections 2, 5 and 7; decision
//! 0011): the declarations and proposals files, ingest with redaction, item
//! hashing and version manifests, and the approved version from trusted
//! configuration.
//!
//! Each object of a group in the declarations file, and each single-object
//! group, is one declaration item. Its hash is the SHA-256 of its canonical
//! JSON after redaction, so the hash covers exactly the content stored and
//! evaluated. A version's hash is the SHA-256 of its sorted item hashes.
//! AppIntel prints the trusted-configuration line that would approve a
//! version and never writes it.

use appintel_model::{
    DeclarationLocator, DocumentLocator, EvidenceLocator, Origin, content_sha256,
};
use appintel_runtime::{DataFolder, TrustedSettings};
use appintel_store::{
    Claim, ClaimTarget, Evidence, KnowledgeStore, Run, Snapshot, SqliteStore, VerificationRecord,
};
use saphyr::{LoadableYamlNode, Scalar, Yaml};
use serde_json::{Map, Number, Value, json};
use std::{
    collections::BTreeSet,
    fs, io,
    io::Read,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::LazyLock,
};

/// Where a repository's business-context files are.
pub(crate) struct Files {
    pub declarations: PathBuf,
    pub proposals: PathBuf,
}

/// The repository's folder in the data folder, outside every repository,
/// holds both files by default; trusted configuration may name a
/// declarations file elsewhere. The folder is created private.
pub(crate) fn files(
    folder: &DataFolder,
    trusted: &TrustedSettings,
    repository: &str,
) -> io::Result<Files> {
    let dir = folder
        .path()?
        .join("repositories")
        .join(&content_sha256(repository.as_bytes())[..16]);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    Ok(Files {
        declarations: (trusted.declarations_file.clone())
            .unwrap_or_else(|| dir.join("context.yaml")),
        proposals: dir.join("context.proposed.yaml"),
    })
}

/// One declaration item: its group, its redacted content and its hash.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub hash: String,
    pub group: String,
    pub item: Value,
}

impl Item {
    fn new(group: &str, item: Value) -> Self {
        let mut content = json!({ "group": group, "item": item });
        appintel_redact::redactor().redact_json(&mut content);
        Item {
            hash: content_sha256(canonical(&content).as_bytes()),
            group: group.to_owned(),
            item: content["item"].take(),
        }
    }

    /// What the store keeps under the item's hash.
    fn stored(&self) -> String {
        canonical(&json!({ "group": self.group, "item": self.item }))
    }
}

/// One business-context version: its items, ordered by hash, and its hash.
#[derive(Clone, Debug)]
pub(crate) struct Version {
    pub hash: String,
    pub items: Vec<Item>,
}

impl Version {
    fn new(mut items: Vec<Item>) -> Self {
        items.sort_by(|a, b| a.hash.cmp(&b.hash));
        items.dedup_by(|a, b| a.hash == b.hash);
        let hashes: Vec<&str> = items.iter().map(|item| item.hash.as_str()).collect();
        let manifest = serde_json::to_string(&hashes).expect("hashes serialise");
        Version {
            hash: content_sha256(manifest.as_bytes()),
            items,
        }
    }

    /// The version of an absent or empty declarations file.
    pub(crate) fn empty() -> Self {
        Version::new(Vec::new())
    }
}

/// JSON with every object's keys sorted, whatever the map's own order.
pub(crate) fn canonical(value: &Value) -> String {
    fn sorted(value: &Value) -> Value {
        match value {
            Value::Object(map) => {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                Value::Object(
                    keys.into_iter()
                        .map(|k| (k.clone(), sorted(&map[k])))
                        .collect(),
                )
            }
            Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
            other => other.clone(),
        }
    }
    serde_json::to_string(&sorted(value)).expect("JSON serialises")
}

const DECLARATIONS_URL: &str = "urn:appintel:context";
const PROPOSALS_URL: &str = "urn:appintel:context-proposed";
const DECISION_URL: &str = "urn:appintel:decision";

pub(crate) struct Schemas {
    pub schemas: boon::Schemas,
    pub declarations: boon::SchemaIndex,
    pub proposals: boon::SchemaIndex,
    pub decision: boon::SchemaIndex,
}

pub(crate) static SCHEMAS: LazyLock<Schemas> = LazyLock::new(|| {
    let mut schemas = boon::Schemas::new();
    let mut compiler = boon::Compiler::new();
    for (url, text) in [
        (
            DECLARATIONS_URL,
            include_str!("../schema/context.schema.json"),
        ),
        (
            PROPOSALS_URL,
            include_str!("../schema/context.proposed.schema.json"),
        ),
        (DECISION_URL, include_str!("../schema/decision.schema.json")),
    ] {
        let schema = serde_json::from_str(text).expect("the context schemas are JSON");
        compiler
            .add_resource(url, schema)
            .expect("the context schemas load");
    }
    let mut compile = |url| {
        compiler
            .compile(url, &mut schemas)
            .expect("the context schemas compile")
    };
    let declarations = compile(DECLARATIONS_URL);
    let proposals = compile(PROPOSALS_URL);
    let decision = compile(DECISION_URL);
    Schemas {
        schemas,
        declarations,
        proposals,
        decision,
    }
});

pub(crate) fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// A file's text, or `None` when it does not exist.
fn read(path: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid(format!(
            "{} exceeds {} MiB",
            path.display(),
            limit >> 20
        )));
    }
    Ok(Some(bytes))
}

/// A file as JSON, validated against `schema`; `None` when it does not
/// exist. An empty file is an empty object. Schema errors are redacted.
pub(crate) fn load(
    path: &Path,
    schema: boon::SchemaIndex,
    what: &str,
) -> io::Result<Option<Value>> {
    let Some(bytes) = read(path, 1 << 20)? else {
        return Ok(None);
    };
    let fail = |e: String| {
        let e = appintel_redact::redactor().redact(&e).text;
        invalid(format!("{what} {}: {e}", path.display()))
    };
    let text = String::from_utf8(bytes).map_err(|_| fail("not UTF-8".into()))?;
    let value = yaml_document(&text).map_err(fail)?;
    SCHEMAS
        .schemas
        .validate(&value, schema)
        .map_err(|e| fail(format!("{e:#}")))?;
    Ok(Some(value))
}

/// Ingest the declarations file: validate it, read and hash each supplied
/// document, redact and hash each item. `None` when there is no file.
pub(crate) fn ingest(path: &Path) -> io::Result<Option<Version>> {
    let Some(Value::Object(groups)) = load(path, SCHEMAS.declarations, "declarations file")? else {
        return Ok(None);
    };
    let base = path.parent().unwrap_or(Path::new("/"));
    let mut items = Vec::new();
    for (group, value) in groups {
        let entries = match value {
            Value::Array(entries) => entries,
            single => vec![single],
        };
        for mut entry in entries {
            if group == "documents" {
                supply(&mut entry, base)?;
            }
            items.push(Item::new(&group, entry));
        }
    }
    Ok(Some(Version::new(items)))
}

/// Add a supplied document's hash, size and whether it is text to its item,
/// so a changed document is a changed version.
fn supply(document: &mut Value, base: &Path) -> io::Result<()> {
    let named = document["path"].as_str().unwrap_or_default();
    let path = base.join(named);
    let bytes = read(&path, 16 << 20)?.ok_or_else(|| {
        invalid(format!(
            "declarations file: supplied document {} not found",
            path.display()
        ))
    })?;
    document["sha256"] = content_sha256(&bytes).into();
    document["bytes"] = bytes.len().into();
    document["text"] = (std::str::from_utf8(&bytes).is_ok() && !bytes.is_empty()).into();
    Ok(())
}

/// The number of proposals in the proposals file, validated against its
/// schema; `None` when AppIntel has not written one.
pub(crate) fn proposals(path: &Path) -> io::Result<Option<usize>> {
    Ok(
        load(path, SCHEMAS.proposals, "proposals file")?.map(|value| {
            value
                .as_object()
                .into_iter()
                .flat_map(|groups| groups.values())
                .filter_map(Value::as_array)
                .map(Vec::len)
                .sum()
        }),
    )
}

/// The approved version named in trusted configuration.
pub(crate) enum Approval {
    /// No approved hash: before the first approval, the approved version is
    /// empty.
    None,
    Held(Version),
    /// An approved hash whose content AppIntel does not hold: no approved
    /// version (`business-context.md` section 5).
    Unavailable {
        hash: String,
        cause: &'static str,
    },
}

/// Never-ingested and lost content cannot be told apart.
const CAUSE_UNKNOWN: &str = "approved content unavailable; cause unknown";

/// Keep `version` in the store (every ingest does), then read the approved
/// version back, checking each stored item against its hash.
pub(crate) fn approval(
    store: &mut SqliteStore,
    repository: &str,
    trusted: &TrustedSettings,
    ingested: &Version,
) -> io::Result<Approval> {
    let stored: Vec<(String, String)> = (ingested.items.iter())
        .map(|item| (item.hash.clone(), item.stored()))
        .collect();
    store
        .record_context_version(repository, &ingested.hash, &stored)
        .map_err(io::Error::other)?;
    let Some(hash) = &trusted.approved_context_hash else {
        return Ok(Approval::None);
    };
    let unavailable = |cause| {
        Ok(Approval::Unavailable {
            hash: hash.clone(),
            cause,
        })
    };
    let Some(manifest) = (store.context_manifest(repository, hash)).map_err(io::Error::other)?
    else {
        return unavailable(CAUSE_UNKNOWN);
    };
    let mut items = Vec::new();
    for item_hash in &manifest {
        let content = store
            .declaration_item(repository, item_hash)
            .map_err(io::Error::other)?;
        let Some(content) = content else {
            return unavailable("approved content unavailable: a stored item is missing");
        };
        let mut value: Value = serde_json::from_str(&content).map_err(io::Error::other)?;
        if content_sha256(canonical(&value).as_bytes()) != *item_hash {
            return unavailable(
                "approved content unavailable: a stored item does not match its hash",
            );
        }
        items.push(Item {
            hash: item_hash.clone(),
            group: value["group"].as_str().unwrap_or_default().to_owned(),
            item: value["item"].take(),
        });
    }
    let version = Version::new(items);
    if version.hash != *hash {
        return unavailable(
            "approved content unavailable: the stored manifest does not match its hash",
        );
    }
    Ok(Approval::Held(version))
}

/// Whether any text in a declared item is blank: empty, or only Unicode
/// white space (and U+FEFF, which the schema's ECMAScript class counts).
pub(crate) fn holds_blank_text(value: &Value) -> bool {
    match value {
        Value::String(text) => text.chars().all(|c| c.is_whitespace() || c == '\u{feff}'),
        Value::Array(items) => items.iter().any(holds_blank_text),
        Value::Object(fields) => fields.values().any(holds_blank_text),
        _ => false,
    }
}

/// The declarations as claims with origin user declaration, beside the
/// run's claims (`business-context.md` section 2). A confirmed version (the
/// approved one) is a grouped confirmation: its claims are verified. The
/// impact scope's are only supported.
pub(crate) fn claims(version: &Version, run: &Run, confirmed: bool) -> Vec<Claim> {
    let repository = &run.snapshot.repository;
    let system = format!("system:{repository}");
    let source = Snapshot {
        repository: repository.clone(),
        revision: format!("context:{}", version.hash),
    };
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let mut claims = Vec::new();
    for item in &version.items {
        let fields = &item.item;
        // The schema refuses blank text, but a version stored before it did
        // is read back without the schema: such an item declares nothing.
        if holds_blank_text(fields) {
            continue;
        }
        if item.group == "recipients" {
            claims.extend(recipient_claims(version, confirmed, item, &source));
            continue;
        }
        if item.group == "processing_activities" {
            claims.extend(activity_claims(
                version, confirmed, item, &source, repository,
            ));
            continue;
        }
        let (subject, predicate, target) = match item.group.as_str() {
            "system" => (system.clone(), "system_name", text(&fields["name"])),
            "scope" => (
                system.clone(),
                "gdpr:scope",
                if fields["applies"] == true {
                    "applies"
                } else {
                    "does not apply"
                }
                .to_owned(),
            ),
            "retention" => {
                let subject = match fields["datastore"].as_str() {
                    Some(datastore) => datastore_key(run, datastore),
                    None => format!("data_category:{}", text(&fields["category"])),
                };
                (subject, "gdpr:retention_period", text(&fields["period"]))
            }
            "encryption_at_rest" => (
                datastore_key(run, fields["datastore"].as_str().unwrap_or_default()),
                "encryption_at_rest",
                text(&fields["measure"]),
            ),
            "data_categories" => {
                let subject = match fields["datastore"].as_str() {
                    Some(datastore) => datastore_key(run, datastore),
                    None => field_key(run, &text(&fields["field"])),
                };
                (subject, "gdpr:data_category", text(&fields["category"]))
            }
            "documents" => (
                system.clone(),
                match fields["kind"].as_str() {
                    Some("privacy_notice") => "gdpr:privacy_notice",
                    Some("records_of_processing") => "gdpr:records_of_processing",
                    _ => "gdpr:agreement_list",
                },
                text(&fields["sha256"]),
            ),
            "transfers" => (
                appintel_pack::third_party_key(fields["recipient"].as_str().unwrap_or_default()),
                "gdpr:transfer_mechanism",
                text(&fields["mechanism"]),
            ),
            "erasure_triggers" => (
                system.clone(),
                appintel_pack::TRIGGER,
                text(&fields["trigger"]),
            ),
            "subject_identifiers" => (
                system.clone(),
                appintel_pack::IDENTIFIER,
                field_key(run, &text(&fields["field"])),
            ),
            "erasure_processes" => (
                format!("holder:{}", text(&fields["holder"])),
                appintel_pack::PROCESS,
                text(&fields["process"]),
            ),
            "exceptions" => (
                system.clone(),
                "gdpr:exception_recorded",
                text(&fields["provision"]),
            ),
            _ => continue,
        };
        let mut evidence = vec![Evidence {
            origin: Origin::UserDeclaration,
            role: "declaration".into(),
            source: source.clone(),
            locator: EvidenceLocator::Declaration(DeclarationLocator {
                item_hash: item.hash.clone(),
                context_version: version.hash.clone(),
            }),
        }];
        if item.group == "documents" && fields["text"] == true {
            // The whole supplied file is the passage.
            let sha256 = text(&fields["sha256"]);
            evidence.push(Evidence {
                origin: Origin::Documented,
                role: "document".into(),
                source: source.clone(),
                locator: EvidenceLocator::Document(DocumentLocator {
                    document_sha256: sha256.clone(),
                    start_byte: 0,
                    end_byte: fields["bytes"].as_u64().unwrap_or_default() as usize,
                    quote_sha256: sha256,
                }),
            });
        }
        claims.push(declared(
            version,
            confirmed,
            (subject, predicate, ClaimTarget::Value(target)),
            evidence,
        ));
    }
    claims
}

/// A declaration as a claim with origin user declaration: verified when its
/// version is confirmed, otherwise supported.
fn declared(
    version: &Version,
    confirmed: bool,
    (subject, predicate, target): (String, &str, ClaimTarget),
    evidence: Vec<Evidence>,
) -> Claim {
    Claim {
        subject,
        predicate: predicate.into(),
        target,
        scope: "declarations".into(),
        standing: if confirmed { "verified" } else { "supported" }.into(),
        confidence: "high".into(),
        units: BTreeSet::new(),
        inputs: BTreeSet::new(),
        evidence,
        verification: if confirmed {
            vec![VerificationRecord {
                criterion: "context version approved in trusted configuration".into(),
                version: version.hash.clone(),
                method: "confirmation".into(),
                result: "passed".into(),
                established: format!("declared in approved context version {}", version.hash),
            }]
        } else {
            vec![]
        },
    }
}

/// A declared recipient: a third party keyed by its normalised organisation
/// name, with its organisation, hosts and region as claims of their own
/// (`gdpr-pack.md` section 4.1). A declared region is shown, never deciding.
fn recipient_claims(
    version: &Version,
    confirmed: bool,
    item: &Item,
    source: &Snapshot,
) -> Vec<Claim> {
    let fields = &item.item;
    let name = fields["organisation"].as_str().unwrap_or_default();
    let subject = appintel_pack::third_party_key(name);
    let mut targets = vec![("organisation", ClaimTarget::Value(name.to_owned()))];
    if let Some(region) = fields["region"].as_str() {
        targets.push(("declared_region", ClaimTarget::Value(region.to_owned())));
    }
    if let Some(stores) = fields["stores_personal_data"].as_bool() {
        targets.push((
            appintel_pack::STORES,
            ClaimTarget::Value(stores.to_string()),
        ));
    }
    if let Some(met) = fields["adequacy_condition_met"].as_bool() {
        targets.push((
            "gdpr:adequacy_condition_met",
            ClaimTarget::Value(met.to_string()),
        ));
    }
    for host in fields["hosts"].as_array().into_iter().flatten() {
        let host = host.as_str().unwrap_or_default().to_ascii_lowercase();
        targets.push((
            "has_host",
            ClaimTarget::Entity(format!("external_host:{host}")),
        ));
    }
    targets
        .into_iter()
        .map(|(predicate, target)| {
            let evidence = vec![Evidence {
                origin: Origin::UserDeclaration,
                role: "declaration".into(),
                source: source.clone(),
                locator: EvidenceLocator::Declaration(DeclarationLocator {
                    item_hash: item.hash.clone(),
                    context_version: version.hash.clone(),
                }),
            }];
            declared(
                version,
                confirmed,
                (subject.clone(), predicate, target),
                evidence,
            )
        })
        .collect()
}

/// The natural key of a declared processing activity: its name, lowercased
/// with every run of other characters as one hyphen, under the repository.
pub(crate) fn activity_key(repository: &str, name: &str) -> String {
    let words: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    format!("gdpr:processing_activity:{repository}/{}", words.join("-"))
}

/// A declared processing activity: a `gdpr:recipient` claim per recipient
/// (the third party's key) and, for a recipient with a role, a
/// `gdpr:recipient_role` claim whose value is `<third party key>=<role>`.
/// A recipient with no role says nothing about roles.
fn activity_claims(
    version: &Version,
    confirmed: bool,
    item: &Item,
    source: &Snapshot,
    repository: &str,
) -> Vec<Claim> {
    let fields = &item.item;
    let subject = activity_key(repository, fields["name"].as_str().unwrap_or_default());
    let mut targets = Vec::new();
    for entry in fields["recipients"].as_array().into_iter().flatten() {
        let party = appintel_pack::third_party_key(entry["recipient"].as_str().unwrap_or_default());
        if let Some(role) = entry["role"].as_str() {
            targets.push((
                "gdpr:recipient_role",
                ClaimTarget::Value(format!("{party}={role}")),
            ));
        }
        targets.push(("gdpr:recipient", ClaimTarget::Entity(party)));
    }
    targets
        .into_iter()
        .map(|(predicate, target)| {
            let evidence = vec![Evidence {
                origin: Origin::UserDeclaration,
                role: "declaration".into(),
                source: source.clone(),
                locator: EvidenceLocator::Declaration(DeclarationLocator {
                    item_hash: item.hash.clone(),
                    context_version: version.hash.clone(),
                }),
            }];
            declared(
                version,
                confirmed,
                (subject.clone(), predicate, target),
                evidence,
            )
        })
        .collect()
}

/// A declared datastore reference resolved to the run's datastore: its
/// natural key, the key without its kind or without the repository, or a
/// name that only one datastore has. Unresolved, the reference is kept as
/// declared, under the datastore kind.
fn datastore_key(run: &Run, declared: &str) -> String {
    let repository = &run.snapshot.repository;
    let datastores: Vec<&String> = (run.entities.iter())
        .filter(|(_, kind)| kind.as_str() == "datastore")
        .map(|(key, _)| key)
        .collect();
    let bare = |key: &str| key.strip_prefix("datastore:").unwrap_or(key).to_owned();
    let display = |key: &str| bare(key).replace(&format!("{repository}/"), "");
    let name = |key: &str| {
        display(key)
            .split('@')
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    if let Some(key) = datastores
        .iter()
        .find(|key| key.as_str() == declared || bare(key) == declared || display(key) == declared)
    {
        return (*key).clone();
    }
    match datastores
        .iter()
        .filter(|key| name(key) == declared)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [key] => (**key).clone(),
        _ => format!("datastore:{declared}"),
    }
}

/// A declared data field reference resolved to the run's data field: its
/// natural key, or the key without its kind or without the repository.
/// Unresolved, the reference is kept as declared, under the data field kind.
fn field_key(run: &Run, declared: &str) -> String {
    let repository = &run.snapshot.repository;
    let bare = |key: &str| key.strip_prefix("data_field:").unwrap_or(key).to_owned();
    let display = |key: &str| bare(key).replace(&format!("{repository}/"), "");
    (run.entities.iter())
        .filter(|(_, kind)| kind.as_str() == "data_field")
        .map(|(key, _)| key)
        .find(|key| key.as_str() == declared || bare(key) == declared || display(key) == declared)
        .cloned()
        .unwrap_or_else(|| format!("data_field:{declared}"))
}

/// One YAML document as JSON; an empty file is an empty object. Tags,
/// aliases and non-string keys are refused. As the pack's build reads its
/// requirement files.
pub(crate) fn yaml_document(text: &str) -> Result<Value, String> {
    let documents = Yaml::load_from_str(text).map_err(|e| e.to_string())?;
    match documents.as_slice() {
        [] => Ok(Value::Object(Map::new())),
        [document] => match json(document)? {
            Value::Null => Ok(Value::Object(Map::new())),
            value => Ok(value),
        },
        _ => Err("expected exactly one YAML document".into()),
    }
}

fn json(node: &Yaml) -> Result<Value, String> {
    Ok(match node {
        Yaml::Value(Scalar::Null) => Value::Null,
        Yaml::Value(Scalar::Boolean(b)) => Value::Bool(*b),
        Yaml::Value(Scalar::Integer(i)) => Value::from(*i),
        Yaml::Value(Scalar::FloatingPoint(f)) => Number::from_f64(f.into_inner())
            .map(Value::Number)
            .ok_or("a non-finite number")?,
        Yaml::Value(Scalar::String(s)) => Value::String(s.to_string()),
        Yaml::Sequence(items) => Value::Array(items.iter().map(json).collect::<Result<_, _>>()?),
        Yaml::Mapping(entries) => {
            let mut object = Map::new();
            for (key, value) in entries {
                let Yaml::Value(Scalar::String(key)) = key else {
                    return Err("a mapping key is not a string".into());
                };
                object.insert(key.to_string(), json(value)?);
            }
            Value::Object(object)
        }
        _ => return Err("tags, aliases and invalid values are not allowed".into()),
    })
}

/// A repository's business context as one command sees it.
pub(crate) struct Context {
    pub files: Files,
    /// The declarations file's current version; `None` without a file.
    pub current: Option<Version>,
    pub approval: Approval,
    /// The decision records in the `decisions` folder beside the
    /// declarations file.
    pub decisions: crate::decisions::Decisions,
}

impl Context {
    /// Ingest the declarations file, keep its version and read the approved
    /// version back.
    pub(crate) fn load(
        folder: &DataFolder,
        trusted: &TrustedSettings,
        store: &mut SqliteStore,
        repository: &str,
    ) -> io::Result<Context> {
        let files = files(folder, trusted, repository)?;
        let current = ingest(&files.declarations)?;
        let approval = approval(
            store,
            repository,
            trusted,
            current.as_ref().unwrap_or(&Version::empty()),
        )?;
        let decisions = crate::decisions::load(
            &files.declarations.with_file_name("decisions"),
            trusted,
            store,
            repository,
            appintel_pack::Date::of(std::time::SystemTime::now()),
        )?;
        Ok(Context {
            files,
            current,
            approval,
            decisions,
        })
    }

    /// The version the impact scope evaluates: the current declarations.
    pub(crate) fn proposed(&self) -> Version {
        self.current.clone().unwrap_or_else(Version::empty)
    }
}
