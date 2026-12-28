//! The `midiweaver` binary.

use std::env;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use midiweaver_core::config;
use midiweaver_io::midi;

const USAGE: &str = "usage: midiweaver check <dir>\n       midiweaver ports";

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [command, dir] if command == "check" => check(Path::new(dir)),
        [command] if command == "ports" => ports(),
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

fn ports() -> ExitCode {
    match midi::ports() {
        Ok(ports) => {
            for (title, names) in [("Inputs", ports.inputs), ("Outputs", ports.outputs)] {
                println!("{title}:");
                if names.is_empty() {
                    println!("  (none)");
                }
                for name in names {
                    println!("  {name}");
                }
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
