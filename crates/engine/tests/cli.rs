use std::process::Command;

#[test]
fn reports_that_nothing_is_implemented() {
    let output = Command::new(env!("CARGO_BIN_EXE_midiweaver"))
        .output()
        .expect("the binary should start");

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no command is implemented yet"));
}
