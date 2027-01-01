//! Loading and validation of `hardware.toml`, `setup.toml` and the patches.

mod controllers;
mod fields;
mod hardware;
mod node;
mod overview;
mod params;
mod patch;
mod send;
mod sent;
mod setup;
mod tap;
mod trial;
mod write;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use fields::{Problem, Problems};
pub use hardware::{
    Bank, ControlMessage, Expander, ExpanderPin, Hardware, Input, Output, Pins, Reads, Relative,
    SERIAL_PORT, SpiBus, UsbKeys,
};
#[cfg(test)]
pub(crate) use node::names as node_names;
pub use node::{
    Adsr, Arpeggio, BankChoice, CurveType, Degrees, Memory, MessageType, Node, Operand, Operation,
    Order, Oscillation, Outside, Selection, Setting, Shape, Slot,
};
pub(crate) use node::{Recall, last_position};
pub use overview::{Notice, Overview, overview, overview_changed};
use patch::{Patch, SYSTEM};
pub use send::Send;
pub use sent::Sent;
pub use setup::{
    Clock, Control, Flow, Live, Route, Selector, Setter, Setup, TempoControl, Trigger, Variable,
};
pub use tap::Tap;
pub(crate) use tap::{Seen, Traffic};
pub(crate) use trial::{Handle, Reads as TrialReads, Stage, stage};
pub use write::{Draft, Edit, merge};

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
    load_changed(dir, &Changes::new())
}

/// The new text of some files, or `None` for those to remove. Their names are
/// relative to the folder, such as `patches/bass.toml`.
pub type Changes = BTreeMap<String, Option<String>>;

/// Reads and validates the configuration in `dir` as it would be after these
/// changes. Changed patches are checked even if nothing uses them.
///
/// # Errors
/// Like [`load`].
pub fn load_changed(dir: &Path, changes: &Changes) -> Result<Config, Vec<ConfigError>> {
    load_all(Files::new(dir, changes)).0
}

/// Also gives the patches that were read, by name.
fn load_all(files: Files) -> (Result<Config, Vec<ConfigError>>, Patches) {
    let mut report = Report::default();
    let Files { dir, changes, .. } = files;

    let names = read(&files, "hardware.toml", &mut report, hardware::parse);
    let mut library = Library::new(files);
    let setup = read(&files, "setup.toml", &mut report, |text, problems| {
        setup::parse(text, names.as_ref(), &mut library, problems)
    });
    for (file, text) in changes {
        let patch = file.strip_prefix("patches/");
        if let Some(name) = patch.and_then(|name| name.strip_suffix(".toml"))
            && text.is_some()
            && let Err(reason) = library.get(name)
        {
            let file = dir.join(file);
            let line = None;
            report.errors.push(ConfigError { file, line, reason });
        }
    }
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

    let config = match (names.and_then(hardware::Names::complete), setup) {
        (Some(hardware), Some(setup)) if errors.is_empty() => Ok(Config {
            hardware,
            setup,
            warnings,
        }),
        _ => Err(errors),
    };
    (config, library.patches)
}

/// Reads and validates `hardware.toml` alone: the setup is empty.
///
/// # Errors
/// Returns every error found in this file.
pub fn load_hardware(dir: &Path) -> Result<Config, Vec<ConfigError>> {
    let mut report = Report::default();
    let changes = &Changes::new();
    let files = Files::new(dir, changes);
    let names = read(&files, "hardware.toml", &mut report, hardware::parse);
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

/// The files of a configuration. Their names are relative to `dir`.
#[derive(Clone, Copy)]
struct Files<'a> {
    dir: &'a Path,
    /// Used in place of the files themselves.
    changes: &'a Changes,
    /// What the others said when they were read, for those that are read twice.
    seen: Option<&'a BTreeMap<String, String>>,
    /// What to put between the nodes of the changed patches: for each flow, one
    /// more than its nodes.
    taps: Option<&'a [Vec<Tap>]>,
}

impl<'a> Files<'a> {
    const fn new(dir: &'a Path, changes: &'a Changes) -> Self {
        Self {
            dir,
            changes,
            seen: None,
            taps: None,
        }
    }

    fn path(&self, file: &str) -> PathBuf {
        self.dir.join(file)
    }

    fn exists(&self, file: &str) -> bool {
        let changed = self.changes.get(file).map(Option::is_some);
        changed.unwrap_or_else(|| self.path(file).exists())
    }

    /// The names of the patches, used or not. A folder that cannot be read has
    /// none.
    fn patches(&self) -> BTreeSet<String> {
        let name = |file: &str| Some(file.strip_suffix(".toml")?.to_owned());
        let folder = fs::read_dir(self.path("patches")).into_iter().flatten();
        let files = folder.filter_map(|entry| name(entry.ok()?.file_name().to_str()?));
        let changed = self.changes.keys();
        let changed = changed.filter_map(|file| name(file.strip_prefix("patches/")?));
        let mut all: BTreeSet<_> = files.chain(changed).collect();
        all.retain(|name| self.exists(&Library::file(name)));
        all
    }

    fn read(&self, file: &str) -> io::Result<String> {
        match self.changes.get(file) {
            Some(text) => text.clone().ok_or_else(|| io::ErrorKind::NotFound.into()),
            None => match self.seen.and_then(|seen| seen.get(file)) {
                Some(text) => Ok(text.clone()),
                None => fs::read_to_string(self.path(file)),
            },
        }
    }
}

/// By name. `None` for a patch with problems.
type Patches = BTreeMap<String, Option<Patch>>;

/// The patches used by the routes, each read once.
struct Library<'a> {
    files: Files<'a>,
    /// The problems of the patches are in `report`.
    patches: Patches,
    report: Report,
}

impl<'a> Library<'a> {
    fn new(files: Files<'a>) -> Self {
        let mut library = Self {
            files,
            patches: BTreeMap::new(),
            report: Report::default(),
        };
        for (name, text) in SYSTEM {
            let file = Self::file(name);
            let exists = files.exists(&file);
            let file = files.path(&file);
            if exists {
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

    fn file(name: &str) -> String {
        format!("patches/{name}.toml")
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
            let file = Self::file(name);
            let path = self.files.path(&file);
            let patch = match self.files.read(&file) {
                Ok(text) => check(&path, &text, &mut self.report, patch::parse),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    return Err(format!("unknown patch `{name}`: there is no {file}"));
                }
                Err(error) => {
                    self.report.errors.push(unreadable(&path, &error));
                    None
                }
            };
            let taps = self
                .files
                .taps
                .filter(|_| self.files.changes.contains_key(&file));
            let patch = patch.map(|patch| patch.with_taps(taps.unwrap_or_default()));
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
    files: &Files,
    file: &str,
    report: &mut Report,
    parse: impl FnOnce(&str, &mut Problems) -> Option<T>,
) -> Option<T> {
    let path = files.path(file);
    match files.read(file) {
        Ok(text) => check(&path, &text, report, parse),
        Err(error) => {
            report.errors.push(unreadable(&path, &error));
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
