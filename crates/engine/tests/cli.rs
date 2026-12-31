use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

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
    for args in [
        &[][..],
        &["check"],
        &["play", "examples/01-merge"],
        &["scene"],
    ] {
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

/// With a status of its own.
#[test]
fn run_reports_an_invalid_configuration() {
    let output = midiweaver(&["run", "examples", "--log-events"]);
    assert_eq!(output.status.code(), Some(78));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot read the file"));

    let packaging = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging");
    let service = std::fs::read_to_string(packaging.join("midiweaver@.service")).unwrap();
    assert!(service.contains(" run midiweaver --wait\n"));
    // Where `status` and the others look for it.
    assert!(service.contains("\nRuntimeDirectory=midiweaver-%i\n"));
}

#[test]
fn run_can_wait_for_a_valid_configuration() {
    let folder = std::env::temp_dir().join(format!("midiweaver-{}-cli", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let command = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_midiweaver"));
        command.args(args).env("XDG_RUNTIME_DIR", &folder);
        command
    };
    let mut engine = command(&["run", folder.to_str().unwrap(), "--wait"])
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let expected = format!("{} has errors, waiting for", folder.display());
    let start = Instant::now();
    loop {
        let output = command(&["status"]).output().unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        if text.contains(&expected) {
            assert!(text.contains("hardware.toml: cannot read the file"));
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "{text}");
        thread::sleep(Duration::from_millis(20));
    }
    let output = command(&["reload"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!output.stderr.is_empty());
    assert_eq!(engine.try_wait().unwrap(), None);
    // As the system does.
    let process = engine.id().to_string();
    let killed = Command::new("kill").args(["-TERM", &process]).status();
    assert!(killed.unwrap().success());
    assert_eq!(engine.wait().unwrap().code(), Some(0));
    std::fs::remove_dir_all(folder).unwrap();
}

/// The computer of a developer may run MidiWeaver: nothing is changed there.
#[test]
fn status_and_scene_answer_without_an_engine() {
    let output = midiweaver(&["status"]);
    assert_eq!(output.status.code(), Some(0));
    let output = midiweaver(&["scene", "no such scene"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!output.stderr.is_empty());
}
