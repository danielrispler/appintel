use std::process::Command;

#[test]
fn help_lists_the_m1_commands() {
    let output = Command::new(env!("CARGO_BIN_EXE_appintel"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    for command in ["init", "analyze", "export"] {
        assert!(
            help.lines()
                .any(|line| line.split_whitespace().next() == Some(command)),
            "missing {command} in help: {help}"
        );
    }
}

#[test]
fn changing_home_cannot_redirect_the_store_or_trusted_configuration() {
    let alternate_home = tempfile::tempdir().unwrap();
    let account = nix::unistd::User::from_uid(nix::unistd::Uid::effective())
        .unwrap()
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_appintel"))
        .arg("init")
        .env("HOME", alternate_home.path())
        .current_dir(account.dir)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("inside analysed repository"));
    assert!(!alternate_home.path().join("Library").exists());
}
