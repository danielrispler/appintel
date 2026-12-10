use super::*;

// SHA-256 of the fake release, computed independently with `shasum -a 256`.
const FAKE: Pin = Pin {
    name: "opengrep",
    version: "2.1.0",
    url: "http://127.0.0.1:9/unreachable",
    sha256: "745894b02effc59e56e01feb188f18578f350012d7305ac6b54027ae5a865dff",
};
// Commands other than init never download.
const OFFLINE: Pin = FAKE;

fn run(folder: &DataFolder, args: &[&str]) -> (ExitCode, String, String) {
    let command = Cli::parse_from(std::iter::once("appintel").chain(args.iter().copied())).command;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let status = dispatch(command, folder, &OFFLINE, &mut stdout, &mut stderr);
    (
        status,
        String::from_utf8(stdout).unwrap(),
        String::from_utf8(stderr).unwrap(),
    )
}

#[test]
fn analysis_then_export_writes_the_recorded_run_as_json() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::application(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (status, stdout, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    assert!(
        stdout.starts_with("Run run-") && stdout.contains("3 unknown; engine not_started."),
        "{stdout}"
    );
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    assert_eq!(document.format, appintel_export::FORMAT);
    assert!(stdout.contains(&document.run.id));
    assert_eq!(document.run.questions.len(), 3);
}

#[test]
fn analysis_without_the_deterministic_flag_is_refused() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (status, stdout, stderr) = run(&folder, &["analyze"]);
    assert_eq!(status, ExitCode::FAILURE);
    assert!(stdout.is_empty());
    assert!(stderr.contains("use --deterministic-only"), "{stderr}");
}

#[test]
fn export_before_any_analysis_fails_without_output() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (status, stdout, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::FAILURE);
    assert!(stdout.is_empty());
    assert!(
        stderr.contains("error: export: no analysis recorded"),
        "{stderr}"
    );
}

/// Security test 5, the M1 subset: planted secrets, a key file, a `.env`, a
/// personal-data dump and a request body in code never reach the store or an
/// export, and the masked files appear in coverage without being read.
#[test]
fn security_5_canaries_never_reach_the_store_or_an_export() {
    const CANARIES: [&str; 6] = [
        "CANARY-ENV-7f3a9c",
        "CANARY-PEM-51be02",
        "CANARY-URL-TOKEN-0d4e",
        "canary-person@example.test",
        "CANARY-DUMP-PHONE-555",
        "CANARY-LITERAL-SECRET-9a1",
    ];
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    crate::analysis::tests::application(root);
    let write = |path: &str, text: &str| crate::analysis::tests::source(root, path, text);
    write(".env", "NEWSLETTER_KEY=CANARY-ENV-7f3a9c\n");
    write(
        "src/.env.local.ts",
        "export const k = \"CANARY-ENV-7f3a9c\";\n",
    );
    write(
        "certs/server.pem",
        "-----BEGIN PRIVATE KEY-----\nCANARY-PEM-51be02\n-----END PRIVATE KEY-----\n",
    );
    write(
        "data/users.json",
        r#"[{"email":"canary-person@example.test","phone":"CANARY-DUMP-PHONE-555"}]"#,
    );
    write(
        "app/api/signup/route.ts",
        r#"const API_SECRET = "CANARY-LITERAL-SECRET-9a1";
export async function POST(req: Request) {
  const body = await req.json();
  await fetch("https://api.example.test/v1/users?token=CANARY-URL-TOKEN-0d4e", {
    method: "POST",
    headers: { authorization: API_SECRET },
    body: JSON.stringify({ email: "canary-person@example.test", name: body.name }),
  });
  return Response.json({});
}
"#,
    );
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    let (status, json, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");

    let mut store = Vec::new();
    for entry in std::fs::read_dir(folder.path().unwrap()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            store.extend(std::fs::read(path).unwrap());
        }
    }
    let store = String::from_utf8_lossy(&store);
    // Positive control: the store and the export describe the planted route.
    for persisted in [&*store, &json] {
        assert!(persisted.contains("app/api/signup/route.ts"));
    }
    let persisted = format!("{store}{json}");
    for canary in CANARIES {
        assert!(!persisted.contains(canary), "{canary} persisted");
    }
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    let masked = &document.run.coverage["snapshot"].units["masked"];
    for path in [".env", "src/.env.local.ts", "certs/server.pem"] {
        assert!(masked.contains(path), "{path}: {masked:?}");
    }
    assert!(document.run.coverage["opengrep"].units["not_scanned"].contains("src/.env.local.ts"));
}

#[test]
fn analysis_reports_each_ignored_repository_grant_without_echoing_its_value() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    std::fs::write(
        repository.path().join(".appintel.toml"),
        r#"
egress_provider = "private-canary"
allow_unsandboxed_engine = true
approved_context_hash = "private-canary"
approved_decision_hashes = ["private-canary"]
"#,
    )
    .unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let command = Cli::parse_from(["appintel", "analyze", "--deterministic-only"]).command;
    let mut stderr = Vec::new();
    dispatch(command, &folder, &OFFLINE, &mut Vec::new(), &mut stderr);
    let stderr = String::from_utf8(stderr).unwrap();
    for key in [
        "egress_provider",
        "allow_unsandboxed_engine",
        "approved_context_hash",
        "approved_decision_hashes",
    ] {
        assert!(
            stderr.contains(&format!("ignored repository setting {key}")),
            "{stderr}"
        );
    }
    assert!(!stderr.contains("private-canary"));
}

#[test]
fn init_from_a_subdirectory_refuses_a_store_anywhere_in_its_repository() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".git")).unwrap();
    let nested = home.path().join("src");
    std::fs::create_dir(&nested).unwrap();
    let repository = repository_root(&nested).unwrap();
    let platform = home.path().join("Library/Application Support");
    let error = DataFolder::open_in(&platform, &repository).unwrap_err();
    assert!(error.to_string().contains("inside analysed repository"));
    assert!(!home.path().join("Library").exists());
}

/// Serve one fake release on a local port; tests never reach the real network.
fn serve(body: &'static [u8]) -> String {
    use std::io::Read;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/opengrep", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
            request.push(byte[0]);
        }
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
    });
    url
}

#[test]
fn init_installs_pinned_opengrep_and_reports_its_verified_version() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let url = serve(b"#!/bin/sh\necho fake opengrep\n");
    let pin = Pin { url: &url, ..FAKE };
    let command = Cli::parse_from(["appintel", "init"]).command;
    let mut stdout = Vec::new();
    let status = dispatch(command, &folder, &pin, &mut stdout, &mut Vec::new());
    assert_eq!(status, ExitCode::SUCCESS);
    assert_eq!(
        String::from_utf8(stdout).unwrap(),
        "AppIntel data folder ready.\n\
         opengrep 2.1.0 verified (sha256 745894b02effc59e56e01feb188f18578f350012d7305ac6b54027ae5a865dff)\n"
    );
    assert!(platform.path().join("appintel/.appintel-data").is_file());
    assert!(folder.path().unwrap().join("knowledge.sqlite3").is_file());
    assert!(folder.verified_tool(&OFFLINE).is_ok());
}

#[test]
fn init_fails_when_the_download_does_not_match_its_pin() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let url = serve(b"#!/bin/sh\necho evil opengrep\n");
    let pin = Pin { url: &url, ..FAKE };
    let command = Cli::parse_from(["appintel", "init"]).command;
    let mut stderr = Vec::new();
    let status = dispatch(command, &folder, &pin, &mut Vec::new(), &mut stderr);
    assert_eq!(status, ExitCode::FAILURE);
    let stderr = String::from_utf8(stderr).unwrap();
    assert!(
        stderr.contains("error: init: opengrep 2.1.0 checksum mismatch"),
        "{stderr}"
    );
}
