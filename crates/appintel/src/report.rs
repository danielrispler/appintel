//! The Markdown report (spec #111, "Report"): the banners, each
//! requirement's applicability and facets with their coverage, the
//! recommended actions, and one Mermaid architecture view.
//!
//! Every string that is not this file's own text passes through redaction,
//! then through the escaping of its context (threat model section 7):
//! Markdown and HTML for prose, Mermaid's entity codes for diagram labels.

use crate::context::{Approval, Context, Version};
use crate::decisions::{Decisions, Status};
use crate::evaluation::Evaluated;
use appintel_pack::{Catalogue, RecipientInventory, location, recipients};
use appintel_store::{ResultChild, ResultCoverage, ResultObject, Run};
use std::{collections::BTreeSet, fmt::Write};

/// The report on `run` with the results on its current basis.
/// `unsandboxed` is whether trusted configuration lets the engine run
/// outside its sandbox (threat model section 5.1).
pub(crate) fn render(
    run: &Run,
    evaluated: &Evaluated,
    context: &Context,
    catalogue: &Catalogue,
    unsandboxed: bool,
) -> String {
    let evaluation = &evaluated.official;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# AppIntel report: {}\n",
        text(&run.snapshot.repository)
    );
    out.push_str(
        "> **Unreviewed draft, not legal advice.** The requirements are AppIntel's \
         reading of the GDPR, not reviewed by a qualified professional. AppIntel \
         never certifies compliance. Redaction of secrets and personal values is \
         best-effort.\n\n",
    );
    if unsandboxed {
        out.push_str(
            "> **Analysis engine allowed to run unsandboxed.** Trusted configuration \
             lets Opengrep run outside its sandbox for this repository.\n\n",
        );
    }
    let _ = writeln!(
        out,
        "Run {}, revision {}, basis {}, pack {}.\n",
        text(&run.id),
        text(&run.snapshot.revision),
        text(&evaluation.basis_id),
        text(&evaluation.basis.pack_version),
    );
    if let Some(scope) = run.coverage.get("scope") {
        let outside = scope.counts.get("not_examined").copied().unwrap_or(0);
        let paths = match outside {
            1 => "1 path outside the analysis scope was".to_owned(),
            n => format!("{n} paths outside the analysis scope were"),
        };
        let _ = writeln!(
            out,
            "Analysis scope: {paths} not examined ({}).\n",
            text(&scope.detail),
        );
    }
    business_context(&mut out, context);
    for result in &evaluation.requirements {
        let declared = appintel_pack::requirements()
            .iter()
            .find(|r| r.id == result.requirement);
        let _ = match declared {
            Some(r) => writeln!(
                out,
                "## {}: {} ({})\n",
                text(&r.id),
                text(&r.title),
                text(&r.review)
            ),
            None => writeln!(out, "## {}\n", text(&result.requirement)),
        };
        node(&mut out, "applicability", &result.applicability);
        for (facet, object) in &result.facets {
            node(&mut out, facet, object);
        }
        out.push('\n');
        if let Some(r) = declared
            && !(r.measures.is_empty() && r.guidance.is_empty())
        {
            // Pack text, escaped all the same: a URL stays plain text.
            out.push_str("Recommended actions:\n\n");
            for measure in &r.measures {
                let _ = write!(
                    out,
                    "- Measure ({}): {}",
                    text(&measure.source),
                    text(&measure.text)
                );
                if let Some(reference) = &measure.reference {
                    let _ = write!(out, " ({})", text(reference));
                }
                out.push('\n');
            }
            for guidance in &r.guidance {
                let _ = write!(
                    out,
                    "- Guidance: {}, {}",
                    text(&guidance.authority),
                    text(&guidance.title)
                );
                if let Some(url) = &guidance.url {
                    let _ = write!(out, ", {}", text(url));
                }
                out.push('\n');
            }
            out.push('\n');
        }
    }
    decision_records(&mut out, &context.decisions);
    top_questions(&mut out, run, evaluated, context);
    impact(&mut out, evaluated, context);
    architecture(&mut out, run, evaluated, catalogue);
    out
}

/// Which business-context version the official results use
/// (`business-context.md` section 5).
fn business_context(out: &mut String, context: &Context) {
    let _ = match &context.approval {
        Approval::None => writeln!(
            out,
            "Approved context version: none. Until a version is approved, official \
             results use no declarations.\n"
        ),
        Approval::Held(version) => {
            writeln!(out, "Approved context version: {}.\n", text(&version.hash))
        }
        Approval::Unavailable { hash, cause } => writeln!(
            out,
            "**No approved version.** The approved context hash {} in trusted \
             configuration names content AppIntel does not hold ({}). Official results \
             are as before the first approval.\n",
            text(hash),
            cause
        ),
    };
}

/// Each decision record, and why it counts or not (threat model section 3):
/// only an approved record changes or annotates a result.
fn decision_records(out: &mut String, decisions: &Decisions) {
    out.push_str("## Decision records\n\n");
    if decisions.records.is_empty() && decisions.missing.is_empty() {
        out.push_str("No decision records.\n\n");
        return;
    }
    for record in &decisions.records {
        let named = format!(
            "{} {}, record {}",
            text(&record.kind.replace('_', " ")),
            text(&record.file),
            text(&record.hash)
        );
        let _ = match &record.status {
            Status::Approved => writeln!(out, "- Approved: {named}."),
            Status::Unapproved => writeln!(
                out,
                "- **Unapproved**: {named}. Its hash is not in trusted configuration, so \
                 it changes nothing."
            ),
            Status::Expired => writeln!(
                out,
                "- **Expired**: {named}. The risk acceptance is past its expiry date and \
                 annotates nothing."
            ),
            Status::Refused(reason) => writeln!(
                out,
                "- **Refused**: {named}: {}. It changes nothing.",
                text(reason)
            ),
            Status::Invalid(error) => writeln!(
                out,
                "- **Invalid**: {}: {}. It changes nothing.",
                text(&record.file),
                text(error)
            ),
        };
    }
    for hash in &decisions.missing {
        let _ = writeln!(
            out,
            "- **Missing**: the approved hash {} in trusted configuration names no \
             decision record in the decisions folder.",
            text(hash)
        );
    }
    out.push('\n');
}

/// The first ten open questions in business-context order; the rest are
/// counted and left to `appintel questions`.
fn top_questions(out: &mut String, run: &Run, evaluated: &Evaluated, context: &Context) {
    use crate::questions;
    out.push_str("## Top questions\n\n");
    let listed = match questions::collect(run, evaluated, &context.files.proposals) {
        Ok(listed) => listed,
        Err(error) => {
            let _ = writeln!(out, "Questions unavailable: {}\n", text(&error.to_string()));
            return;
        }
    };
    if listed.is_empty() {
        out.push_str("No open questions.\n\n");
        return;
    }
    for l in listed.iter().take(questions::DEFAULT_TOP) {
        let q = &l.question;
        let requirements: Vec<&str> = (q.ordering.dependent_requirements.iter())
            .map(String::as_str)
            .collect();
        let _ = writeln!(
            out,
            "- {} ({}; risk: {}; requirements: {}): {} Answer with {}. Status: {}.",
            text(&q.id()),
            text(&questions::kind_text(q.kind)),
            text(&questions::risk_text(q)),
            text(&requirements.join(", ")),
            text(&q.reason),
            text(&questions::hint(&q.answer)),
            text(&questions::state_text(&l.state)),
        );
    }
    if listed.len() > questions::DEFAULT_TOP {
        let _ = writeln!(
            out,
            "\n{} further questions: `appintel questions` lists them.",
            listed.len() - questions::DEFAULT_TOP
        );
    }
    out.push('\n');
}

/// The proposed context changes, evaluated as their own scope: each result
/// that approving the current declarations would change, with the coverage
/// of the value it would have.
fn impact(out: &mut String, evaluated: &Evaluated, context: &Context) {
    out.push_str("## Impact of proposed context changes\n\n");
    let approved = match &context.approval {
        Approval::Held(version) => version.hash.clone(),
        Approval::None | Approval::Unavailable { .. } => Version::empty().hash,
    };
    let proposed = context.proposed().hash;
    if proposed == approved {
        out.push_str("No proposed context changes.\n\n");
        return;
    }
    let _ = writeln!(
        out,
        "The declarations file's version {} is not approved. If it were:\n",
        text(&proposed)
    );
    let mut changes = 0;
    for (official, impact) in evaluated
        .official
        .requirements
        .iter()
        .zip(&evaluated.impact.requirements)
    {
        let pairs = std::iter::once((
            "applicability",
            &official.applicability,
            &impact.applicability,
        ))
        .chain(
            official
                .facets
                .iter()
                .filter_map(|(facet, now)| Some((facet.as_str(), now, impact.facets.get(facet)?))),
        );
        for (name, now, would) in pairs {
            if now.value == would.value {
                continue;
            }
            changes += 1;
            let _ = writeln!(
                out,
                "- **{}**: would be {} (now {}). {}",
                text(&format!("{} {name}", official.requirement)),
                text(&would.value),
                text(&now.value),
                coverage(&would.coverage)
            );
        }
    }
    out.push_str(if changes == 0 {
        "No result would change.\n\n"
    } else {
        "\n"
    });
}

/// A result's value with its own coverage beside it, then each deciding
/// and limiting child with the child's coverage.
fn node(out: &mut String, name: &str, object: &ResultObject) {
    let _ = write!(out, "- **{}**: {}", text(name), text(&object.value));
    if object.children.is_empty() {
        let _ = write!(out, ", by {}", text(&object.label));
    }
    let _ = writeln!(out, ". {}", coverage(&object.coverage));
    for (role, labels) in [
        ("decided by", &object.decided_by),
        ("limited by", &object.limited_by),
    ] {
        for child in labels
            .iter()
            .filter_map(|label| object.children.iter().find(|c| &c.label == label))
        {
            let ResultChild {
                label,
                value,
                coverage: child_coverage,
                children: _,
                claims: _,
            } = child;
            let _ = writeln!(
                out,
                "  - {role} {}: {}. {}",
                text(label),
                text(value),
                coverage(child_coverage)
            );
        }
    }
    for key in &object.contradictions {
        let _ = writeln!(out, "  - contradiction: {}", text(key));
    }
    for accepted in &object.risk_acceptances {
        let _ = writeln!(
            out,
            "  - risk accepted by {} until {}, record {}: {}",
            text(&accepted.owner),
            text(&accepted.expires),
            text(&accepted.record),
            text(&accepted.rationale)
        );
    }
}

fn coverage(coverage: &ResultCoverage) -> String {
    format!(
        "Coverage {}: {}",
        if coverage.complete {
            "complete"
        } else {
            "incomplete"
        },
        text(&coverage.statement)
    )
}

/// Services, datastores, recipients and external hosts, each under an id
/// this report generates, then the recipient inventory. Repository text
/// appears only inside quoted labels.
fn architecture(out: &mut String, run: &Run, evaluated: &Evaluated, catalogue: &Catalogue) {
    out.push_str("## Architecture\n\n");
    let mut with_declarations = run.clone();
    with_declarations
        .claims
        .extend(evaluated.official.declarations.iter().cloned());
    let inventory = recipients(&with_declarations, catalogue);
    let groups = [
        ("services", "Services", "service"),
        ("datastores", "Datastores", "datastore"),
        ("recipients", "Recipients", "third_party"),
        ("hosts", "External hosts", "external_host"),
    ];
    let mut diagram = String::from("flowchart LR\n");
    let mut nodes = 0;
    for (id, title, kind) in groups {
        // Recipients are the inventory's third parties: the run's and the
        // declarations'.
        let keys: Vec<&String> = match kind {
            "third_party" => inventory
                .items
                .iter()
                .filter(|item| item.organisation.is_some())
                .map(|item| &item.key)
                .collect(),
            _ => run
                .entities
                .iter()
                .filter(|(_, k)| k.as_str() == kind)
                .map(|(key, _)| key)
                .collect(),
        };
        if keys.is_empty() {
            continue;
        }
        let _ = writeln!(diagram, "  subgraph {id}[\"{title}\"]");
        for key in keys {
            nodes += 1;
            let name = match inventory.items.iter().find(|item| item.key == *key) {
                Some(item) if kind == "third_party" => item.name().to_owned(),
                _ => entity_name(key, kind, &run.snapshot.repository),
            };
            let _ = writeln!(diagram, "    n{nodes}[\"{}\"]", label(&name));
        }
        diagram.push_str("  end\n");
    }
    if nodes == 0 {
        out.push_str("No services, datastores or external hosts were found.\n");
    } else {
        let _ = write!(out, "```mermaid\n{diagram}```\n");
    }
    recipient_inventory(out, &inventory, catalogue);
}

/// The recipients found with their location facts (`gdpr-pack.md` section
/// 4.1), and what was not examined.
fn recipient_inventory(out: &mut String, inventory: &RecipientInventory, catalogue: &Catalogue) {
    out.push_str("\n### Recipients\n\n");
    if inventory.items.is_empty() {
        out.push_str("No recipients were found.\n");
    }
    for item in &inventory.items {
        let found = match (item.in_code, item.declared) {
            (true, true) => "in code and declared",
            (true, false) => "in code",
            _ => "declared",
        };
        let _ = write!(out, "- {} ({found})", text(item.name()));
        let list = |what: &str, set: &BTreeSet<String>| {
            if set.is_empty() {
                String::new()
            } else {
                let names: Vec<String> = set.iter().map(|name| text(name)).collect();
                format!("; {what}: {}", names.join(", "))
            }
        };
        out.push_str(&list("hosts", &item.hosts));
        out.push_str(&list("packages", &item.packages));
        match item.question() {
            Some(question) => {
                let _ = write!(
                    out,
                    "; organisation and location unknown; {}",
                    text(&question)
                );
            }
            None => {
                let _ = write!(out, "; {}", text(&location(item, catalogue).statement));
            }
        }
        out.push('\n');
    }
    for note in &inventory.notes {
        let _ = writeln!(out, "\n{}", text(note));
    }
    if !inventory.not_examined.is_empty() {
        out.push_str("\nNot examined as recipients:\n\n");
        for line in &inventory.not_examined {
            let _ = writeln!(out, "- {}", text(line));
        }
    }
}

/// A natural key without its kind and without the repository's own key.
fn entity_name(key: &str, kind: &str, repository: &str) -> String {
    let name = key
        .strip_prefix(kind)
        .and_then(|rest| rest.strip_prefix(':'))
        .unwrap_or(key);
    name.replace(&format!("{repository}/"), "")
}

fn redact(value: &str) -> String {
    appintel_redact::redactor().redact(value).text
}

/// Prose: redacted, control characters and line breaks removed, HTML's
/// special characters as entities and every other ASCII punctuation
/// character backslash-escaped, so no Markdown construct, raw HTML or link
/// can form.
fn text(value: &str) -> String {
    let mut out = String::new();
    for c in redact(value).chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' | '\r' | '\t' => out.push(' '),
            c if c.is_control() => {}
            c if c.is_ascii_punctuation() => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

/// A Mermaid label: redacted, line breaks and control characters removed,
/// and every character outside a small safe set as Mermaid's `#code;`
/// entity, so quotes, brackets, arrows, `%%` directives and Markdown
/// strings stay label text.
fn label(value: &str) -> String {
    let mut out = String::new();
    for c in redact(value).chars() {
        match c {
            c if c.is_control() => {}
            c if c.is_ascii_alphanumeric() || " _./:@-".contains(c) => out.push(c),
            c => {
                let _ = write!(out, "#{};", c as u32);
            }
        }
    }
    out
}

/// CLI output: terminal control sequences removed (threat model section 7).
pub(crate) fn terminal(value: &str) -> String {
    value.chars().filter(|c| !c.is_control()).collect()
}
