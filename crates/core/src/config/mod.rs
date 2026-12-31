//! Loading and validation of `hardware.toml`, `setup.toml` and the patches.

mod controllers;
mod fields;
mod hardware;
mod node;
mod params;
mod patch;
mod send;
mod setup;
mod write;

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use fields::{Problem, Problems};
pub use hardware::{
    Bank, ControlMessage, Expander, ExpanderPin, Hardware, Input, Output, Pins, Reads, Relative,
    SpiBus, UsbKeys,
};
pub use node::{
    Adsr, Arpeggio, BankChoice, CurveType, Degrees, Memory, MessageType, Node, Operand, Operation,
    Order, Oscillation, Outside, Selection, Setting, Shape, Slot,
};
pub(crate) use node::{Recall, last_position};
use patch::{Patch, SYSTEM};
pub use send::Send;
pub use setup::{
    Clock, Control, Flow, Live, Selector, Setter, Setup, TempoControl, Trigger, Variable,
};
pub use write::{Draft, merge};

/// A complete, valid configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub hardware: Hardware,
    pub setup: Setup,
    /// Probable mistakes, which do not prevent running.
    pub warnings: Vec<ConfigError>,
}

/// One problem in a configuration file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError {
    pub file: PathBuf,
    /// Starts at 1. Absent when the file itself cannot be read.
    pub line: Option<usize>,
    pub reason: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.file.display())?;
        if let Some(line) = self.line {
            write!(f, ":{line}")?;
        }
        write!(f, ": {}", self.reason)
    }
}

impl std::error::Error for ConfigError {}

/// Reads and validates the configuration in `dir`.
///
/// # Errors
/// Returns every error found, by file and line. Warnings are only given with a
/// valid configuration.
pub fn load(dir: &Path) -> Result<Config, Vec<ConfigError>> {
    let mut report = Report::default();

    let names = read(&dir.join("hardware.toml"), &mut report, hardware::parse);
    let mut library = Library::new(dir);
    let setup = read(&dir.join("setup.toml"), &mut report, |text, problems| {
        setup::parse(text, names.as_ref(), &mut library, problems)
    });
    report.append(library.report);
    let Report {
        errors,
        mut warnings,
    } = report;
    if let (Some(names), Some(setup)) = (&names, &setup) {
        for (name, line) in &names.pickups {
            if !setup.with_messages().any(|flow| flow.picks_up(name)) {
                warnings.push(ConfigError {
                    file: dir.join("hardware.toml"),
                    line: Some(*line),
                    reason: format!(
                        "input `{name}`: `pickup` has no effect: no route turns this control alone into a CC"
                    ),
                });
            }
        }
    }

    match (names.and_then(hardware::Names::complete), setup) {
        (Some(hardware), Some(setup)) if errors.is_empty() => Ok(Config {
            hardware,
            setup,
            warnings,
        }),
        _ => Err(errors),
    }
}

/// Reads and validates `hardware.toml` alone: the setup is empty.
///
/// # Errors
/// Returns every error found in this file.
pub fn load_hardware(dir: &Path) -> Result<Config, Vec<ConfigError>> {
    let mut report = Report::default();
    let names = read(&dir.join("hardware.toml"), &mut report, hardware::parse);
    let Report { errors, warnings } = report;
    match names.and_then(hardware::Names::complete) {
        Some(hardware) if errors.is_empty() => Ok(Config {
            hardware,
            setup: Setup::default(),
            warnings,
        }),
        _ => Err(errors),
    }
}

/// The scene named by the text of `state.toml`, which the engine writes when
/// `resume` is on.
///
/// # Errors
/// Says what is wrong in the text.
pub fn saved_scene(text: &str) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    struct State {
        scene: String,
    }
    let state: Result<State, _> = toml::from_str(text);
    state
        .map(|state| state.scene)
        .map_err(|error| error.message().to_owned())
}

#[derive(Default)]
struct Report {
    errors: Vec<ConfigError>,
    warnings: Vec<ConfigError>,
}

impl Report {
    fn append(&mut self, mut other: Self) {
        self.errors.append(&mut other.errors);
        self.warnings.append(&mut other.warnings);
    }
}

/// The patches used by the routes, each read once.
struct Library {
    dir: PathBuf,
    /// `None` for a patch with problems, which are in `report`.
    patches: BTreeMap<String, Option<Patch>>,
    report: Report,
}

impl Library {
    fn new(dir: &Path) -> Self {
        let mut library = Self {
            dir: dir.join("patches"),
            patches: BTreeMap::new(),
            report: Report::default(),
        };
        for (name, text) in SYSTEM {
            let file = library.file(name);
            if file.exists() {
                library.report.errors.push(ConfigError {
                    file: file.clone(),
                    line: None,
                    reason: format!("`{name}` is the name of a system patch: rename this file"),
                });
            }
            let patch = check(&file, text, &mut library.report, patch::parse);
            library.patches.insert(name.into(), patch);
        }
        library
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.toml"))
    }

    /// `None` if the patch has problems, or why there is no such patch.
    fn get(&mut self, name: &str) -> Result<Option<&Patch>, String> {
        if !self.patches.contains_key(name) {
            let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
            if name.is_empty() || !name.chars().all(allowed) {
                return Err(format!(
                    "wrong patch name `{name}`: use letters, digits, `-` and `_`"
                ));
            }
            let file = self.file(name);
            let patch = match fs::read_to_string(&file) {
                Ok(text) => check(&file, &text, &mut self.report, patch::parse),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    return Err(format!(
                        "unknown patch `{name}`: there is no patches/{name}.toml"
                    ));
                }
                Err(error) => {
                    self.report.errors.push(unreadable(&file, &error));
                    None
                }
            };
            self.patches.insert(name.into(), patch);
        }
        Ok(self.patches.get(name).and_then(Option::as_ref))
    }
}

fn unreadable(path: &Path, error: &io::Error) -> ConfigError {
    ConfigError {
        file: path.to_owned(),
        line: None,
        reason: format!("cannot read the file: {error}"),
    }
}

fn read<T>(
    path: &Path,
    report: &mut Report,
    parse: impl FnOnce(&str, &mut Problems) -> Option<T>,
) -> Option<T> {
    match fs::read_to_string(path) {
        Ok(text) => check(path, &text, report, parse),
        Err(error) => {
            report.errors.push(unreadable(path, &error));
            None
        }
    }
}

/// Parses `text`, the content of `path`, and gives each problem its line.
fn check<T>(
    path: &Path,
    text: &str,
    report: &mut Report,
    parse: impl FnOnce(&str, &mut Problems) -> Option<T>,
) -> Option<T> {
    let mut problems = Problems::default();
    let result = parse(text, &mut problems);
    let located = |mut problems: Vec<Problem>| {
        problems.sort_by_key(|problem| problem.span.as_ref().map(|span| span.start));
        problems.into_iter().map(|problem| ConfigError {
            file: path.to_owned(),
            line: problem.span.map(|span| line_of(text, span.start)),
            reason: problem.reason,
        })
    };
    report.errors.extend(located(problems.errors));
    report.warnings.extend(located(problems.warnings));
    result
}

fn line_of(text: &str, offset: usize) -> usize {
    let before = &text.as_bytes()[..offset.min(text.len())];
    before.split(|byte| *byte == b'\n').count()
}

fn deserialize<T: DeserializeOwned>(text: &str, problems: &mut Problems) -> Option<T> {
    toml::from_str(text)
        .map_err(|error| {
            problems.errors.push(Problem {
                span: error.span(),
                reason: error.message().to_owned(),
            });
        })
        .ok()
}
