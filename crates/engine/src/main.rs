//! The `midiweaver` binary.

use std::process::ExitCode;

fn main() -> ExitCode {
    eprintln!(
        "midiweaver {}: no command is implemented yet",
        env!("CARGO_PKG_VERSION")
    );
    ExitCode::FAILURE
}
