//! The `midiweaver` binary.

mod bench;
mod contacts;
mod control;
mod devices;
mod engine;
mod explorer;
mod latency;
mod listen;
mod mcp;
mod monitor;
mod pins;
mod pots;
mod record;
mod rig;
mod run;
mod send;
mod state;
mod store;
#[cfg(test)]
mod test_support;
mod tools;
mod web;

use std::env;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use midiweaver_core::config::{self, Config, ConfigError};
use midiweaver_io::midi::{Alsa, Backend};

use crate::run::Options;

const USAGE: &str = "\
usage: midiweaver check <dir>
       midiweaver ports
       midiweaver monitor [<dir>] [--for <seconds>]
       midiweaver send <to> <message> <numbers>
       midiweaver run <dir> [--log-events] [--for <seconds>] [--wait]
       midiweaver status
       midiweaver scene <name>
       midiweaver panic
       midiweaver reload
       midiweaver latency <send to> <receive from>
       midiweaver bench [<dir>...]
       midiweaver web <dir> [--port <number>] [--page <folder>]
       midiweaver web-code [--new]
       midiweaver mcp <dir>";

fn main() -> ExitCode {
    let mut args: Vec<OsString> = env::args_os().skip(1).collect();
    let options = match args.first() {
        Some(command) if command == "run" || command == "monitor" => take_options(&mut args),
        _ => Some(Options::default()),
    };
    let Some(options) = options else {
        return usage();
    };
    let only_limit = options
        == Options {
            limit: options.limit,
            ..Options::default()
        };
    match args.as_slice() {
        [command, dir] if command == "check" => check(Path::new(dir)),
        [command] if command == "ports" => ports(),
        [command, dir] if command == "run" => run::run(Path::new(dir), options),
        [command] if command == "monitor" && only_limit => monitor::everything(options.limit),
        [command, dir] if command == "monitor" && only_limit => {
            monitor::folder(Path::new(dir), options.limit)
        }
        [command, to, message @ ..] if command == "send" => {
            let text = |word: &OsString| word.to_string_lossy().into_owned();
            send::send(&text(to), &message.iter().map(text).collect::<Vec<_>>())
        }
        [command] if command == "status" => exit(control::status()),
        [command, name] if command == "scene" => exit(control::scene(&name.to_string_lossy())),
        [command] if command == "panic" => exit(control::panic()),
        [command] if command == "reload" => exit(control::reload()),
        [command, to, from] if command == "latency" => {
            latency::latency(&to.to_string_lossy(), &from.to_string_lossy())
        }
        [command, dirs @ ..] if command == "bench" => {
            bench::bench(&dirs.iter().map(Path::new).collect::<Vec<_>>())
        }
        [command, dir] if command == "mcp" => mcp::mcp(Path::new(dir)),
        [command, dir, options @ ..] if command == "web" => match web_options(options) {
            Some(options) => exit(web::web(Path::new(dir), &options)),
            None => usage(),
        },
        [command] if command == "web-code" => exit(web::code(false)),
        [command, option] if command == "web-code" && option == "--new" => exit(web::code(true)),
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

/// Takes the options of `run` and `monitor` out of `args`. `None` if they are
/// wrong.
fn take_options(args: &mut Vec<OsString>) -> Option<Options> {
    let mut options = Options::default();
    let mut others = Vec::new();
    let mut words = args.drain(..);
    while let Some(word) = words.next() {
        match word.to_str() {
            Some("--log-events") => options.log_events = true,
            Some("--wait") => options.wait = true,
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

/// `None` if they are wrong.
fn web_options(words: &[OsString]) -> Option<web::Options> {
    let mut options = web::Options::default();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let value = words.next()?;
        match word.to_str()? {
            "--port" => options.port = value.to_str()?.parse().ok()?,
            "--page" => options.page = value.into(),
            _ => return None,
        }
    }
    Some(options)
}

fn check(dir: &Path) -> ExitCode {
    if load(dir).is_none() {
        return ExitCode::FAILURE;
    }
    println!("{}: configuration is valid", dir.display());
    ExitCode::SUCCESS
}

/// Reading the old files is still better than nothing.
fn recover(dir: &Path) {
    if let Err(error) = store::recover(dir) {
        eprintln!("{error}");
    }
}

fn load(dir: &Path) -> Option<Config> {
    recover(dir);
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
            let options = take_options(&mut args)?;
            Some((args.join(" ".as_ref()), options))
        };
        let options = |log_events, seconds: Option<u64>| Options {
            log_events,
            limit: seconds.map(Duration::from_secs),
            wait: false,
        };
        assert_eq!(take("run a"), Some(("run a".into(), options(false, None))));
        for text in ["run a --log-events --for 5", "run --for 5 --log-events a"] {
            assert_eq!(take(text), Some(("run a".into(), options(true, Some(5)))));
        }
        let waiting = Options {
            wait: true,
            ..Options::default()
        };
        assert_eq!(take("run --wait a"), Some(("run a".into(), waiting)));
        for text in [
            "run a --for",
            "run a --for x",
            "run a --for -1",
            "run a --x",
        ] {
            assert_eq!(take(text), None, "{text}");
        }
    }

    #[test]
    fn the_web_page_has_options() {
        let take = |text: &str| {
            let words: Vec<OsString> = text.split_whitespace().map(OsString::from).collect();
            web_options(&words)
        };
        assert_eq!(take(""), Some(web::Options::default()));
        let options = web::Options {
            port: 80,
            page: "a".into(),
        };
        assert_eq!(take("--port 80 --page a"), Some(options));
        for text in ["--port", "--port x", "--port 70000", "a", "a b", "--x 1"] {
            assert_eq!(take(text), None, "{text}");
        }
    }
}
