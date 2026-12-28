//! The `midiweaver` binary.

mod devices;
mod engine;
mod latency;
mod pots;
mod run;
mod switches;
#[cfg(test)]
mod test_support;

use std::env;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use midiweaver_core::config::{self, Config};
use midiweaver_io::midi::{Alsa, Backend};

const USAGE: &str = "usage: midiweaver check <dir>\n       midiweaver ports\n       midiweaver run <dir> [--log-events]\n       midiweaver latency <send to> <receive from>";

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [command, dir] if command == "check" => check(Path::new(dir)),
        [command] if command == "ports" => ports(),
        [command, dir] if command == "run" => run::run(Path::new(dir), false),
        [command, dir, flag] if command == "run" && flag == "--log-events" => {
            run::run(Path::new(dir), true)
        }
        [command, to, from] if command == "latency" => {
            latency::latency(&to.to_string_lossy(), &from.to_string_lossy())
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn check(dir: &Path) -> ExitCode {
    if load(dir).is_none() {
        return ExitCode::FAILURE;
    }
    println!("{}: configuration is valid", dir.display());
    ExitCode::SUCCESS
}

/// Prints the warnings or the errors.
fn load(dir: &Path) -> Option<Config> {
    match config::load(dir) {
        Ok(config) => {
            for warning in &config.warnings {
                eprintln!("warning: {warning}");
            }
            Some(config)
        }
        Err(errors) => {
            for error in errors {
                eprintln!("{error}");
            }
            None
        }
    }
}

fn ports() -> ExitCode {
    let mut alsa = match Alsa::new() {
        Ok(alsa) => alsa,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    for (title, ports) in [("Inputs", alsa.inputs()), ("Outputs", alsa.outputs())] {
        println!("{title}:");
        if ports.is_empty() {
            println!("  (none)");
        }
        for port in ports {
            println!("  {}", port.name);
            // Lines to copy into `hardware.toml` if the name is not enough.
            if let Some(usb) = port.usb {
                println!("      usb_id = {:?}", usb.id);
                if let Some(serial) = usb.serial {
                    println!("      usb_serial = {serial:?}");
                }
                println!("      usb_path = {:?}", usb.path);
            }
        }
    }
    ExitCode::SUCCESS
}
