//! The `midiweaver` binary.

use std::env;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use midiweaver_core::config;

const USAGE: &str = "usage: midiweaver check <dir>";

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [command, dir] if command == "check" => check(Path::new(dir)),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn check(dir: &Path) -> ExitCode {
    match config::load(dir) {
        Ok(_) => {
            println!("{}: configuration is valid", dir.display());
            ExitCode::SUCCESS
        }
        Err(errors) => {
            for error in errors {
                eprintln!("{error}");
            }
            ExitCode::FAILURE
        }
    }
}
