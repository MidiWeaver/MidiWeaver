use std::path::Path;
use std::process::{Command, Output};

fn midiweaver(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_midiweaver"))
        .args(args)
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .output()
        .expect("the binary should start")
}

#[test]
fn check_accepts_an_example() {
    let output = midiweaver(&["check", "examples/01-merge"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
}

#[test]
fn check_reports_errors() {
    let output = midiweaver(&["check", "examples"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("examples/hardware.toml: cannot read the file"));
}

#[test]
fn wrong_arguments_show_the_usage() {
    for args in [&[][..], &["check"], &["play", "examples/01-merge"]] {
        let output = midiweaver(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).starts_with("usage:"));
    }
}

/// The test machine may have no ALSA sequencer: both outcomes must be clean.
#[test]
fn ports_lists_or_explains() {
    let output = midiweaver(&["ports"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    match output.status.code() {
        Some(0) => assert!(stdout.starts_with("Inputs:\n") && stdout.contains("Outputs:\n")),
        Some(1) => assert!(stderr.contains("cannot access MIDI"), "{stderr}"),
        code => panic!("unexpected status {code:?}: {stderr}"),
    }
}

#[test]
fn run_refuses_what_it_cannot_do_yet() {
    let output = midiweaver(&["run", "examples/02-gpio"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("switches are not supported yet"),
        "{stderr}"
    );
}

#[test]
fn run_reports_an_invalid_configuration() {
    let output = midiweaver(&["run", "examples", "--log-events"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot read the file"));
}
