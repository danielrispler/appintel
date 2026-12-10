//! Best-effort redaction of secret-like and personal values (threat model
//! section 6, decision 0008).
//!
//! Secrets are matched by gitleaks' vendored rule set
//! (`vendor/gitleaks/gitleaks.toml`, see `vendor/gitleaks/VERSION`) with each
//! rule's entropy threshold, by a matcher written here after gitleaks'
//! `detect/detect.go`. Personal values are matched by a small pattern set:
//! email, phone, IBAN (mod-97 checked) and card numbers (Luhn checked).
//!
//! Differences from gitleaks, all on the side of redacting more: the text is a
//! single value, not a file, so path and commit allowlists never apply and
//! path-scoped rules run on every value; repository-controlled suppressions
//! (`gitleaks:allow`, `.gitleaksignore`) do not exist here; encoded text is
//! not decoded and scanned again.

use appintel_model::{Fact, FactKey, content_sha256};
use regex::bytes::{Regex, RegexBuilder};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    sync::OnceLock,
};

const GITLEAKS_RULES: &str = include_str!("../vendor/gitleaks/gitleaks.toml");
/// The vendored rule set's release, for reports.
pub const GITLEAKS_VERSION: &str = "v8.30.1";

/// A personal-value kind. Each has a pattern in `PERSONAL` and a check in
/// `Personal::accepts`, matched exhaustively, so no kind can skip its check.
#[derive(Clone, Copy, Debug)]
enum Personal {
    Email,
    Phone,
    Iban,
    CardNumber,
}

impl Personal {
    /// Whether a match of the kind's pattern is a value of the kind.
    fn accepts(self, text: &[u8]) -> bool {
        match self {
            Self::Email => true,
            Self::Phone => (8..=15).contains(&digits(text).len()),
            Self::Iban => iban(text),
            Self::CardNumber => luhn(text),
        }
    }
}

/// Personal-value kinds, their names and their patterns. A match is redacted
/// only if its kind accepts it.
const PERSONAL: [(Personal, &str, &str); 4] = [
    (
        Personal::Email,
        "email",
        r"(?i)\b[a-z0-9._%+-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}\b",
    ),
    // International numbers with a leading `+`, or North American numbers
    // written with separators.
    (
        Personal::Phone,
        "phone",
        r"\+[1-9][0-9 .()-]{6,20}[0-9]|\(?\b[2-9][0-9]{2}\)?[ .-][0-9]{3}[ .-][0-9]{4}\b",
    ),
    (
        Personal::Iban,
        "iban",
        r"\b[A-Z]{2}[0-9]{2}(?: ?[A-Z0-9]{4}){2,7}(?: ?[A-Z0-9]{1,4})?\b",
    ),
    (
        Personal::CardNumber,
        "card_number",
        r"\b[0-9](?:[ -]?[0-9]){12,18}\b",
    ),
];

/// Identifies the rule inputs: this crate's version, the vendored rules and
/// the personal-value patterns. Cached results computed under another
/// fingerprint are not reused.
pub fn fingerprint() -> String {
    let personal = PERSONAL.map(|(_, name, pattern)| (name, pattern));
    let inputs = serde_json::to_vec(&(GITLEAKS_RULES, personal)).expect("rule inputs serialise");
    format!("{}/{}", env!("CARGO_PKG_VERSION"), content_sha256(&inputs))
}

/// The redactor over the vendored rules, compiled once per process.
pub fn redactor() -> &'static Redactor {
    static REDACTOR: OnceLock<Redactor> = OnceLock::new();
    REDACTOR.get_or_init(|| Redactor::new().expect("the vendored rules compile"))
}

/// A value with what was redacted from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redacted {
    /// The value with each redacted span replaced by `<redacted:KIND>`.
    pub text: String,
    /// The kinds found: a gitleaks rule id or a personal-value kind.
    pub kinds: BTreeSet<String>,
}

pub struct Redactor {
    rules: Vec<Rule>,
    global: Vec<Allowlist>,
    personal: Vec<(Personal, &'static str, Regex)>,
}

struct Rule {
    id: String,
    regex: Regex,
    entropy: Option<f64>,
    keywords: Vec<String>,
    secret_group: usize,
    allowlists: Vec<Allowlist>,
}

#[derive(Clone, Copy)]
enum Target {
    Secret,
    Match,
    Line,
}

struct Allowlist {
    target: Target,
    regexes: Vec<Regex>,
    stopwords: Vec<String>,
    /// AND: every check that is present must hold. A path or commit check
    /// never holds here, so such an allowlist never applies.
    all: bool,
    has_path_or_commit: bool,
}

struct Finding {
    rule: String,
    secret: Range<usize>,
    line: usize,
}

#[derive(Deserialize)]
struct Config {
    allowlist: AllowlistSpec,
    rules: Vec<RuleSpec>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuleSpec {
    id: String,
    regex: Option<String>,
    entropy: Option<f64>,
    #[serde(default)]
    keywords: Vec<String>,
    secret_group: Option<usize>,
    #[serde(default)]
    allowlists: Vec<AllowlistSpec>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AllowlistSpec {
    regex_target: Option<String>,
    #[serde(default)]
    regexes: Vec<String>,
    #[serde(default)]
    stopwords: Vec<String>,
    condition: Option<String>,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    commits: Vec<String>,
}

/// RE2 reads a `{` that starts no repetition (`{n}`, `{n,}`, `{n,m}`) as a
/// literal brace; Rust's `regex` rejects it, so it is escaped here.
fn literal_braces(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut chars = pattern.char_indices().peekable();
    let mut class = false;
    while let Some((i, ch)) = chars.next() {
        match ch {
            '\\' => {
                out.push(ch);
                if let Some((_, next)) = chars.next() {
                    out.push(next);
                }
                continue;
            }
            '[' if !class => {
                class = true;
                out.push(ch);
                // A `]` right after `[` or `[^` is a literal member.
                if let Some(&(_, '^')) = chars.peek() {
                    out.push('^');
                    chars.next();
                }
                if let Some(&(_, ']')) = chars.peek() {
                    out.push(']');
                    chars.next();
                }
                continue;
            }
            ']' if class => class = false,
            '{' if !class => {
                let rest = &pattern[i + 1..];
                let repetition = rest.find('}').is_some_and(|end| {
                    let inner = &rest[..end];
                    let (low, high) = inner.split_once(',').unwrap_or((inner, "0"));
                    !low.is_empty()
                        && low.bytes().all(|b| b.is_ascii_digit())
                        && high.bytes().all(|b| b.is_ascii_digit())
                });
                if !repetition {
                    out.push_str("\\{");
                    continue;
                }
            }
            _ => {}
        }
        out.push(ch);
    }
    out
}

/// Go's RE2 classes (`\w`, `\d`, `\s`, `\b`) are ASCII; so are these.
fn compile(pattern: &str) -> Result<Regex, String> {
    RegexBuilder::new(&literal_braces(pattern))
        .unicode(false)
        .size_limit(1 << 26)
        .build()
        .map_err(|err| err.to_string())
}

impl AllowlistSpec {
    fn compile(self) -> Result<Allowlist, String> {
        Ok(Allowlist {
            target: match self.regex_target.as_deref() {
                None | Some("secret") => Target::Secret,
                Some("match") => Target::Match,
                Some("line") => Target::Line,
                Some(other) => return Err(format!("unknown regexTarget {other}")),
            },
            regexes: self
                .regexes
                .iter()
                .map(|r| compile(r))
                .collect::<Result<_, _>>()?,
            stopwords: self.stopwords.iter().map(|s| s.to_lowercase()).collect(),
            all: self.condition.as_deref() == Some("AND"),
            has_path_or_commit: !self.paths.is_empty() || !self.commits.is_empty(),
        })
    }
}

impl Allowlist {
    /// gitleaks' `checkFindingAllowed` for one allowlist.
    fn allows(&self, secret: &[u8], matched: &[u8], line: &[u8]) -> bool {
        let target = match self.target {
            Target::Secret => secret,
            Target::Match => matched,
            Target::Line => line,
        };
        let regex = self.regexes.iter().any(|r| r.is_match(target));
        let lower = String::from_utf8_lossy(secret).to_lowercase();
        let stopword = self.stopwords.iter().any(|w| lower.contains(w.as_str()));
        if self.all {
            !self.has_path_or_commit
                && (self.regexes.is_empty() || regex)
                && (self.stopwords.is_empty() || stopword)
        } else {
            regex || stopword
        }
    }
}

/// gitleaks' `shannonEntropy`: frequencies are counted per character but
/// divided by the byte length.
fn entropy(text: &str) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let mut counts: BTreeMap<char, usize> = BTreeMap::new();
    for ch in text.chars() {
        *counts.entry(ch).or_default() += 1;
    }
    let length = text.len() as f64;
    counts
        .values()
        .map(|&n| {
            let p = n as f64 / length;
            -p * p.log2()
        })
        .sum()
}

fn digits(text: &[u8]) -> Vec<u32> {
    text.iter()
        .filter(|b| b.is_ascii_digit())
        .map(|b| u32::from(b - b'0'))
        .collect()
}

fn luhn(text: &[u8]) -> bool {
    let digits = digits(text);
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| match (i % 2, d * 2) {
            (0, _) => d,
            (_, doubled) if doubled > 9 => doubled - 9,
            (_, doubled) => doubled,
        })
        .sum();
    (13..=19).contains(&digits.len()) && sum.is_multiple_of(10)
}

fn iban(text: &[u8]) -> bool {
    let compact: Vec<u8> = text.iter().copied().filter(|b| *b != b' ').collect();
    if !(15..=34).contains(&compact.len()) {
        return false;
    }
    let (head, tail) = compact.split_at(4);
    let remainder = tail.iter().chain(head).fold(0u32, |acc, &b| {
        let value = if b.is_ascii_digit() {
            u32::from(b - b'0')
        } else {
            u32::from(b - b'A') + 10
        };
        if value >= 10 {
            (acc * 100 + value) % 97
        } else {
            (acc * 10 + value) % 97
        }
    });
    remainder == 1
}

fn line_bounds(text: &[u8], at: usize) -> Range<usize> {
    let start = text[..at]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |i| i + 1);
    let end = text[at..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(text.len(), |i| at + i);
    start..end
}

impl Redactor {
    /// Compile the vendored rules and the personal-value patterns.
    pub fn new() -> Result<Self, String> {
        let config: Config = toml::from_str(GITLEAKS_RULES).map_err(|err| err.to_string())?;
        let mut rules = Vec::new();
        for spec in config.rules {
            // A path-only rule reports a file, not a value.
            let Some(pattern) = &spec.regex else {
                continue;
            };
            rules.push(Rule {
                regex: compile(pattern).map_err(|err| format!("{}: {err}", spec.id))?,
                entropy: spec.entropy.filter(|e| *e != 0.0),
                keywords: spec.keywords.iter().map(|k| k.to_lowercase()).collect(),
                secret_group: spec.secret_group.unwrap_or(0),
                allowlists: spec
                    .allowlists
                    .into_iter()
                    .map(AllowlistSpec::compile)
                    .collect::<Result<_, _>>()?,
                id: spec.id,
            });
        }
        let personal = PERSONAL
            .iter()
            .map(|(kind, name, pattern)| {
                let regex = RegexBuilder::new(pattern)
                    .build()
                    .map_err(|err| err.to_string())?;
                Ok((*kind, *name, regex))
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            rules,
            global: vec![config.allowlist.compile()?],
            personal,
        })
    }

    /// gitleaks' `detectRule` and `filter` over one value.
    fn secrets(&self, text: &str) -> Vec<Finding> {
        let bytes = text.as_bytes();
        let lower = text.to_lowercase();
        let mut findings = Vec::new();
        for rule in &self.rules {
            if !rule.keywords.is_empty() && !rule.keywords.iter().any(|k| lower.contains(k)) {
                continue;
            }
            for captures in rule.regex.captures_iter(bytes) {
                let whole = captures.get(0).expect("group 0 is the match");
                let mut secret = whole.range();
                // gitleaks trims newlines from both ends of the match.
                while secret.start < secret.end && bytes[secret.start] == b'\n' {
                    secret.start += 1;
                }
                while secret.end > secret.start && bytes[secret.end - 1] == b'\n' {
                    secret.end -= 1;
                }
                let matched = secret.clone();
                if captures.len() >= 2 {
                    let group = if rule.secret_group > 0 {
                        captures.get(rule.secret_group)
                    } else {
                        (1..captures.len())
                            .filter_map(|i| captures.get(i))
                            .find(|m| !m.is_empty())
                    };
                    if let Some(group) = group {
                        secret = group.range();
                    }
                }
                if secret.is_empty() {
                    continue;
                }
                let value = String::from_utf8_lossy(&bytes[secret.clone()]);
                if rule
                    .entropy
                    .is_some_and(|threshold| entropy(&value) <= threshold)
                {
                    continue;
                }
                let line = line_bounds(bytes, matched.start);
                let allowed = self.global.iter().chain(&rule.allowlists).any(|a| {
                    a.allows(
                        &bytes[secret.clone()],
                        &bytes[matched.clone()],
                        &bytes[line.clone()],
                    )
                });
                if !allowed {
                    findings.push(Finding {
                        rule: rule.id.clone(),
                        secret,
                        line: line.start,
                    });
                }
            }
        }
        // A generic rule's finding gives way to a specific rule's finding on
        // the same line whose secret contains it.
        let generic = |f: &Finding| f.rule.to_lowercase().contains("generic");
        let keep: Vec<bool> = findings
            .iter()
            .map(|f| {
                !generic(f)
                    || !findings.iter().any(|g| {
                        !generic(g)
                            && g.line == f.line
                            && g.secret.start <= f.secret.start
                            && f.secret.end <= g.secret.end
                    })
            })
            .collect();
        findings
            .into_iter()
            .zip(keep)
            .filter_map(|(f, keep)| keep.then_some(f))
            .collect()
    }

    /// Redact one value.
    pub fn redact(&self, text: &str) -> Redacted {
        let bytes = text.as_bytes();
        let mut spans: Vec<(Range<usize>, String)> = self
            .secrets(text)
            .into_iter()
            .map(|f| (f.secret, f.rule))
            .collect();
        for (kind, name, regex) in &self.personal {
            for m in regex.find_iter(bytes) {
                if kind.accepts(m.as_bytes()) {
                    spans.push((m.range(), (*name).to_owned()));
                }
            }
        }
        let kinds = spans.iter().map(|(_, kind)| kind.clone()).collect();
        spans.sort_by_key(|(range, _)| (range.start, std::cmp::Reverse(range.end)));
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for (range, kind) in spans {
            // Widen to character boundaries: the secret rules match bytes.
            let start = (0..=range.start)
                .rev()
                .find(|&i| text.is_char_boundary(i))
                .unwrap_or(0);
            let end = (range.end..=text.len())
                .find(|&i| text.is_char_boundary(i))
                .unwrap_or(text.len());
            if end <= at {
                continue;
            }
            if start >= at {
                out.push_str(&text[at..start]);
                out.push_str(&format!("<redacted:{kind}>"));
            }
            // An overlapping span extends the redaction already written.
            at = end;
        }
        out.push_str(&text[at..]);
        Redacted { text: out, kinds }
    }

    /// Redact every string inside `value`; returns the kinds found.
    pub fn redact_json(&self, value: &mut Value) -> BTreeSet<String> {
        let mut kinds = BTreeSet::new();
        match value {
            Value::String(text) => {
                let redacted = self.redact(text);
                if !redacted.kinds.is_empty() {
                    *text = redacted.text;
                    kinds = redacted.kinds;
                }
            }
            Value::Array(items) => {
                for item in items {
                    kinds.extend(self.redact_json(item));
                }
            }
            Value::Object(map) => {
                for item in map.values_mut() {
                    kinds.extend(self.redact_json(item));
                }
            }
            _ => {}
        }
        kinds
    }

    /// Redact the facts' key fields, enclosing-function symbols and
    /// attributes, and append one `redaction` fact per site and kind, located
    /// at the fact the value was found in. A fact whose key no longer parses
    /// once redacted is dropped; its redaction is still recorded.
    pub fn redact_facts(&self, facts: Vec<Fact>) -> Vec<Fact> {
        let mut out = Vec::with_capacity(facts.len());
        let mut redactions = Vec::new();
        let mut seen = BTreeSet::new();
        for mut fact in facts {
            let mut kinds = BTreeSet::new();
            let mut key = serde_json::to_value(&fact.key).expect("fact keys serialise");
            if let Some(fields) = key.get_mut("key") {
                kinds.extend(self.redact_json(fields));
            }
            if let Some(function) = &mut fact.function {
                let redacted = self.redact(&function.symbol);
                function.symbol = redacted.text;
                kinds.extend(redacted.kinds);
            }
            for value in fact.attrs.values_mut() {
                kinds.extend(self.redact_json(value));
            }
            for kind in kinds {
                let site = (
                    fact.unit.path.clone(),
                    fact.unit.start_byte,
                    fact.unit.end_byte,
                    kind.clone(),
                );
                if seen.insert(site) {
                    redactions.push(Fact {
                        repo: fact.repo.clone(),
                        unit: fact.unit.clone(),
                        function: fact.function.clone(),
                        key: FactKey::Redaction { kind: kind.into() },
                        attrs: Default::default(),
                    });
                }
            }
            if let Ok(key) = serde_json::from_value(key) {
                fact.key = key;
                out.push(fact);
            }
        }
        out.extend(redactions);
        out
    }
}
