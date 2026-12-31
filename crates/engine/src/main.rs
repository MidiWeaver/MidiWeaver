//! The `midiweaver` binary.

mod contacts;
mod control;
mod devices;
mod engine;
mod latency;
mod mcp;
mod monitor;
mod pots;
mod run;
mod send;
mod state;
#[cfg(test)]
mod test_support;
mod tools;

use std::env;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use midiweaver_core::config::{self, Config, ConfigError};
use midiweaver_io::midi::{Alsa, Backend};

const USAGE: &str = "\
usage: midiweaver check <dir>
       midiweaver ports
       midiweaver monitor [<dir>] [--for <seconds>]
       midiweaver send <to> <message> <numbers>
       midiweaver run <dir> [--log-events] [--for <seconds>]
       midiweaver status
       midiweaver scene <name>
       midiweaver panic
       midiweaver latency <send to> <receive from>
       midiweaver mcp <dir>";

fn main() -> ExitCode {
    let mut args: Vec<OsString> = env::args_os().skip(1).collect();
    let options = match args.first() {
        Some(command) if command == "run" || command == "monitor" => Options::take(&mut args),
        _ => Some(Options::default()),
    };
    let Some(Options { log_events, limit }) = options else {
        return usage();
    };
    match args.as_slice() {
        [command, dir] if command == "check" => check(Path::new(dir)),
        [command] if command == "ports" => ports(),
        [command, dir] if command == "run" => run::run(Path::new(dir), log_events, limit),
        [command] if command == "monitor" && !log_events => monitor::everything(limit),
        [command, dir] if command == "monitor" && !log_events => {
            monitor::folder(Path::new(dir), limit)
        }
        [command, to, message @ ..] if command == "send" => {
            let text = |word: &OsString| word.to_string_lossy().into_owned();
            send::send(&text(to), &message.iter().map(text).collect::<Vec<_>>())
        }
        [command] if command == "status" => exit(control::status()),
        [command, name] if command == "scene" => exit(control::scene(&name.to_string_lossy())),
        [command] if command == "panic" => exit(control::panic()),
        [command, to, from] if command == "latency" => {
            latency::latency(&to.to_string_lossy(), &from.to_string_lossy())
        }
        [command, dir] if command == "mcp" => mcp::mcp(Path::new(dir)),
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

/// What can follow the arguments of `run` and `monitor`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    log_events: bool,
    /// When to stop without waiting for Ctrl-C.
    limit: Option<Duration>,
}

impl Options {
    /// Takes the options out of `args`. `None` if they are wrong.
    fn take(args: &mut Vec<OsString>) -> Option<Self> {
        let mut options = Self::default();
        let mut others = Vec::new();
        let mut words = args.drain(..);
        while let Some(word) = words.next() {
            match word.to_str() {
                Some("--log-events") => options.log_events = true,
                Some("--for") => {
                    let seconds: u32 = words.next()?.to_str()?.parse().ok()?;
                    options.limit = Some(Duration::from_secs(seconds.into()));
                }
                Some(other) if other.starts_with("--") => return None,
                _ => others.push(word),
            }
        }
        drop(words);
        *args = others;
        Some(options)
    }
}

fn check(dir: &Path) -> ExitCode {
    if load(dir).is_none() {
        return ExitCode::FAILURE;
    }
    println!("{}: configuration is valid", dir.display());
    ExitCode::SUCCESS
}

fn load(dir: &Path) -> Option<Config> {
    report(config::load(dir))
}

/// Prints the error of a command.
fn exit(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Prints the warnings or the errors of a configuration.
fn report(loaded: Result<Config, Vec<ConfigError>>) -> Option<Config> {
    match loaded {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_taken_out_of_the_arguments() {
        let take = |text: &str| {
            let mut args = text.split(' ').map(OsString::from).collect();
            let options = Options::take(&mut args)?;
            Some((args.join(" ".as_ref()), options))
        };
        let options = |log_events, seconds: Option<u64>| Options {
            log_events,
            limit: seconds.map(Duration::from_secs),
        };
        assert_eq!(take("run a"), Some(("run a".into(), options(false, None))));
        for text in ["run a --log-events --for 5", "run --for 5 --log-events a"] {
            assert_eq!(take(text), Some(("run a".into(), options(true, Some(5)))));
        }
        for text in [
            "run a --for",
            "run a --for x",
            "run a --for -1",
            "run a --x",
        ] {
            assert_eq!(take(text), None, "{text}");
        }
    }
}
