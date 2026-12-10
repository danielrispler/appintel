use std::process::{Command, Output};

fn appintel(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_appintel"))
        .args(args)
        .output()
        .expect("run appintel")
}

#[test]
fn help_lists_the_m1_commands() {
    let output = appintel(&["--help"]);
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
fn init_succeeds_and_identifies_itself_as_a_stub() {
    let output = appintel(&["init"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("init stub"));
}

fn assert_unimplemented(args: &[&str]) {
    let output = appintel(args);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let error = String::from_utf8(output.stderr).unwrap();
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
