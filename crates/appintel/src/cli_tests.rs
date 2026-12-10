use super::*;

fn assert_unimplemented(args: &[&str]) {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let command = Cli::parse_from(std::iter::once("appintel").chain(args.iter().copied())).command;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let status = dispatch(command, &folder, &mut stdout, &mut stderr);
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
    dispatch(command, &folder, &mut Vec::new(), &mut stderr);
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

#[test]
fn init_succeeds_with_a_private_marked_folder() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let command = Cli::parse_from(["appintel", "init"]).command;
    let mut stdout = Vec::new();
    let status = dispatch(command, &folder, &mut stdout, &mut Vec::new());
    assert_eq!(status, ExitCode::SUCCESS);
    assert_eq!(stdout, b"AppIntel data folder ready.\n");
    assert!(platform.path().join("appintel/.appintel-data").is_file());
}
