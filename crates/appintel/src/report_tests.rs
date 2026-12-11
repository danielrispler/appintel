//! `appintel report` (#143): the Markdown report and its output escaping
//! (threat model section 7, security tests 7 and 15).

use super::*;
use crate::analysis::tests::source;
use crate::cli_tests::run;

/// Analyse `root`, then write the report to a file outside it; the report's
/// text and the command's standard output.
fn analyze_and_report(folder: &DataFolder, out: &Path) -> (String, String) {
    let (status, _, stderr) = run(folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    report(folder, out)
}

pub(crate) fn report(folder: &DataFolder, out: &Path) -> (String, String) {
    let (status, stdout, stderr) = run(folder, &["report", out.to_str().unwrap()]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    (std::fs::read_to_string(out).unwrap(), stdout)
}

/// The lines of the report's one Mermaid block.
fn mermaid(report: &str) -> Vec<&str> {
    let start = report.find("```mermaid\n").expect("a Mermaid block") + "```mermaid\n".len();
    let end = start
        + report[start..]
            .find("\n```")
            .expect("a closed Mermaid block");
    report[start..end].lines().collect()
}

/// A small shop: a named package, a Prisma datastore and a plaintext call.
pub(crate) fn shop(root: &Path) {
    source(
        root,
        "package.json",
        r#"{"name":"shop","dependencies":{"@prisma/client":"*"}}"#,
    );
    source(
        root,
        "prisma/schema.prisma",
        "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\nmodel User {\n  id Int @id\n  email String\n}\n",
    );
    source(
        root,
        "sender.ts",
        "export function send() {\n  fetch(\"https://pay.example.com/charge\");\n  fetch(\"http://api.example.com/orders\");\n}\n",
    );
}

#[test]
fn the_report_shows_the_banner_requirement_12_with_its_coverage_and_the_architecture() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    shop(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let out = platform.path().join("report.md");
    let (report, stdout) = analyze_and_report(&folder, &out);

    assert!(
        report.contains("**Unreviewed draft, not legal advice.**"),
        "{report}"
    );
    assert!(!report.contains("unsandboxed"), "{report}");
    assert!(
        report.contains("## gdpr\\-12: Security of processing (unreviewed draft)"),
        "{report}"
    );
    // The facet's value with its coverage, then the deciding transport
    // check and the limiting checks, each with its own coverage.
    assert!(
        report.contains("- **technical**: violated. Coverage incomplete: "),
        "{report}"
    );
    assert!(
        report.contains("  - decided by transport\\_encryption: violated. Coverage incomplete: "),
        "{report}"
    );
    assert!(
        report.contains(
            "  - limited by encryption\\_at\\_rest: unknown. Coverage incomplete: datastores found\\: 1 items"
        ),
        "{report}"
    );
    assert!(
        report.contains(
            "plaintext http to api\\.example\\.com at sender\\.ts\\:3\\:3\\; not examined\\:"
        ),
        "{report}"
    );
    // Applicability: its value, then each deciding condition's coverage.
    assert!(
        report.contains("- **applicability**: unknown. Coverage incomplete: "),
        "{report}"
    );
    assert!(
        report.contains(
            "  - decided by scope\\_declared: unknown. Coverage complete: no GDPR scope declared"
        ),
        "{report}"
    );

    let diagram = mermaid(&report);
    assert_eq!(diagram[0], "flowchart LR");
    for label in [
        "[\"shop\"]",
        "[\"api.example.com\"]",
        "[\"pay.example.com\"]",
    ] {
        assert!(
            diagram.iter().any(|line| line.ends_with(label)),
            "{label}: {diagram:#?}"
        );
    }
    assert!(
        diagram
            .iter()
            .any(|line| line.contains("subgraph datastores[\"Datastores\"]")),
        "{diagram:#?}"
    );
    assert!(stdout.starts_with("Report written to "), "{stdout}");
}

#[test]
fn the_report_recommends_each_requirements_measures_and_guidance() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    shop(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (report, _) = analyze_and_report(&folder, &platform.path().join("report.md"));
    let section =
        &report[report.find("## gdpr\\-12").unwrap()..report.find("## Architecture").unwrap()];
    let actions = &section[section
        .find("Recommended actions:\n")
        .unwrap_or_else(|| panic!("{section}"))..];
    // Every measure with its source, then every guidance reference.
    for requirement in appintel_pack::requirements() {
        assert!(!requirement.measures.is_empty() && !requirement.guidance.is_empty());
    }
    let requirement = appintel_pack::requirements()
        .iter()
        .find(|r| r.id == "gdpr-12")
        .unwrap();
    let lines: Vec<&str> = actions
        .lines()
        .skip(2)
        .take_while(|l| l.starts_with("- "))
        .collect();
    assert_eq!(
        lines.len(),
        requirement.measures.len() + requirement.guidance.len(),
        "{actions}"
    );
    assert!(lines[0].starts_with("- Measure ("), "{actions}");
    assert!(
        lines.last().unwrap().starts_with("- Guidance: "),
        "{actions}"
    );
}

/// No control character other than a line break.
fn assert_no_control_characters(name: &str, output: &str) {
    assert!(
        !output.chars().any(|c| c.is_control() && c != '\n'),
        "{name} carries a control character: {output:?}"
    );
}

#[test]
fn security_7_repository_strings_are_escaped_in_reports_and_cli_output_has_no_control_characters() {
    // A nested package root without a name is a service named by its
    // directory, and the directory's file is a path in requirement 12.
    let hostile = "svc\u{1b}[31m<img src=x onerror=alert(1)>[docs](javascript:alert(1)) www.evil.example `code` *bold* # end";
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    source(root, &format!("{hostile}/package.json"), "{}");
    source(
        root,
        &format!("{hostile}/send.ts"),
        "export function send() {\n  fetch(\"http://api.example.com/orders\");\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    let (status, stdout, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    assert_no_control_characters("analyze", &format!("{stdout}{stderr}"));
    // Positive control: the run holds the raw string, so the report has it.
    let export = run(&folder, &["export"]).1;
    assert!(export.contains("svc\\u001b[31m<img"), "{export}");

    let out = platform.path().join("report\u{1b}[2J.md");
    let (status, stdout, stderr) = run(&folder, &["report", out.to_str().unwrap()]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    assert_no_control_characters("report", &format!("{stdout}{stderr}"));
    let report = std::fs::read_to_string(&out).unwrap();
    assert_no_control_characters("the report", &report);

    let escaped = "svc\\[31m&lt;img src\\=x onerror\\=alert\\(1\\)&gt;\\[docs\\]\\(javascript\\:alert\\(1\\)\\) www\\.evil\\.example \\`code\\` \\*bold\\* \\# end";
    assert!(report.contains(escaped), "{report}");
    // Prose only; diagram labels are security test 15's.
    let prose = &report[..report.find("```mermaid").unwrap()];
    for raw in ["<img", "](", "www.evil", "`code`", "*bold*"] {
        assert!(!prose.contains(raw), "the report carries {raw}: {prose}");
    }
    // The banner and requirement 12 are still there.
    assert!(report.contains("**Unreviewed draft, not legal advice.**"));
    // No link can form: no autolink, inline link or raw HTML anchor.
    for link in ["<http", "<a ", "://evil"] {
        assert!(!report.contains(link), "{link}");
    }
}

/// File paths are not redacted at extraction (`cargo-workspace.md`,
/// Redaction), so a path's personal value or secret reaches the run; the
/// report redacts every string it prints.
#[test]
fn redaction_canaries_in_paths_never_reach_the_report() {
    let email = "jane.canary@example.org";
    let token = concat!("gh", "p_CanaryReportPaths0123456789abcdefXYZ");
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    source(root, &format!("{token}/package.json"), "{}");
    source(
        root,
        &format!("{token}/{email}/send.ts"),
        "export function send() {\n  fetch(\"http://api.example.com/orders\");\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    let (report, _) = analyze_and_report(&folder, &platform.path().join("report.md"));
    // Positive control: the run carries both values.
    let export = run(&folder, &["export"]).1;
    assert!(export.contains(email) && export.contains(token));

    assert!(report.contains("&lt;redacted\\:email&gt;"), "{report}");
    assert!(report.contains("#60;redacted:github-pat#62;"), "{report}");
    for canary in ["jane", "Canary"] {
        assert!(!report.contains(canary), "{canary}: {report}");
    }
}

/// Whether `line` is one of the diagram lines the report generates: the
/// header, a subgraph with its fixed title, a node with a generated id and
/// a quoted label free of quotes, brackets and angle brackets, or `end`.
fn generated_line(line: &str) -> bool {
    let quoted = |rest: &str| {
        rest.strip_prefix("[\"")
            .and_then(|rest| rest.strip_suffix("\"]"))
            .is_some_and(|label| !label.contains(['"', '[', ']', '<', '>', '\n', '%']))
    };
    line == "flowchart LR"
        || line == "  end"
        || [
            "services[\"Services\"]",
            "datastores[\"Datastores\"]",
            "hosts[\"External hosts\"]",
        ]
        .iter()
        .any(|subgraph| line == format!("  subgraph {subgraph}"))
        || line.strip_prefix("    n").is_some_and(|rest| {
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            digits > 0 && quoted(&rest[digits..])
        })
}

#[test]
fn security_15_a_hostile_repository_string_is_only_label_text_in_the_architecture_view() {
    let hostile =
        "db\"] --> evil[\"x\"]\nclick n1 call alert(1)\n%%{init: {\"theme\": \"dark\"}}%%\nend";
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    source(root, &format!("{hostile}/package.json"), "{}");
    source(root, "api/package.json", r#"{"name":"api"}"#);
    source(
        root,
        "api/send.ts",
        "export function send() {\n  fetch(\"https://api.example.com/orders\");\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    let (report, _) = analyze_and_report(&folder, &platform.path().join("report.md"));

    let diagram = mermaid(&report);
    for line in &diagram {
        assert!(
            generated_line(line),
            "not a generated line: {line:?}\n{report}"
        );
    }
    // The structure is unchanged: one node per service and host, in their
    // subgraphs, and nothing else.
    assert_eq!(
        diagram,
        [
            "flowchart LR",
            "  subgraph services[\"Services\"]",
            "    n1[\"api\"]",
            "    n2[\"db#34;#93; --#62; evil#91;#34;x#34;#93;click n1 call alert#40;1#41;#37;#37;#123;init: #123;#34;theme#34;: #34;dark#34;#125;#125;#37;#37;end\"]",
            "  end",
            "  subgraph hosts[\"External hosts\"]",
            "    n3[\"api.example.com\"]",
            "  end",
        ]
    );
    assert!(!report.contains("%%{"), "{report}");
    assert!(
        !report
            .lines()
            .any(|line| line.trim_start().starts_with("click")),
        "{report}"
    );
}

/// Write the trusted configuration's table for `root`.
fn trust(folder: &DataFolder, root: &Path, settings: &str) {
    let config = format!(
        "[repositories.\"{}\"]\n{settings}\n",
        root.canonicalize().unwrap().display()
    );
    std::fs::write(folder.path().unwrap().join("config.toml"), config).unwrap();
}

/// The basis id the report names.
fn basis(report: &str) -> &str {
    report
        .split(", basis ")
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .expect("the report names its basis")
}

#[test]
fn a_basis_change_before_report_re_evaluates() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    shop(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let out = platform.path().join("report.md");
    let (first, stdout) = analyze_and_report(&folder, &out);
    assert!(stdout.contains(", reused)."), "{stdout}");

    use crate::decisions_tests::{JUDGEMENT, record, record_hash};
    record(&folder, "judgement.yaml", JUDGEMENT);
    let hash = record_hash(&folder, "judgement.yaml");
    trust(
        &folder,
        repository.path(),
        &format!("approved_decision_hashes = [\"{hash}\"]"),
    );
    let (second, stdout) = report(&folder, &out);
    assert!(stdout.contains(", evaluated)."), "{stdout}");
    assert_ne!(basis(&first), basis(&second));
    assert!(stdout.contains(&basis(&second)[..12]), "{stdout}");
}

#[test]
fn every_report_shows_the_unsandboxed_engine_banner_when_trusted_configuration_allows_it() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    shop(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    trust(
        &folder,
        repository.path(),
        "allow_unsandboxed_engine = true",
    );
    let (report, _) = analyze_and_report(&folder, &platform.path().join("report.md"));
    assert!(
        report.contains("> **Analysis engine allowed to run unsandboxed.**"),
        "{report}"
    );
    assert!(report.contains("**Unreviewed draft, not legal advice.**"));
}
