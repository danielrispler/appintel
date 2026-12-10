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

fn assert_unimplemented(args: &[&str]) {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let command = Cli::parse_from(std::iter::once("appintel").chain(args.iter().copied())).command;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let status = dispatch(command, &folder, &OFFLINE, &mut stdout, &mut stderr);
    assert_eq!(status, ExitCode::FAILURE);
    assert!(stdout.is_empty());
    let error = String::from_utf8(stderr).unwrap();
    assert!(
        error.contains(args[0]) && error.contains("not implemented"),
        "{error}"
    );
}

#[test]
fn deterministic_analysis_reports_its_stub() {
    assert_unimplemented(&["analyze", "--deterministic-only"]);
}

#[test]
fn export_reports_its_stub() {
    assert_unimplemented(&["export"]);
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
