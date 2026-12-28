//! Loading and validation of `hardware.toml` and `patch.toml`.

mod fields;
mod hardware;
mod patch;

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use fields::{Problem, Problems};
pub use hardware::{Bank, Hardware, Input, Output, SpiBus, SwitchChip, SwitchPin, UsbKeys};
pub use patch::{MessageType, Node, Patch, Route};

/// A complete, valid configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub hardware: Hardware,
    pub patch: Patch,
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
/// Returns every problem found, by file and line.
pub fn load(dir: &Path) -> Result<Config, Vec<ConfigError>> {
    let mut errors = Vec::new();

    let names = read(&dir.join("hardware.toml"), &mut errors, hardware::parse);
    let patch = read(&dir.join("patch.toml"), &mut errors, |text, problems| {
        patch::parse(text, names.as_ref(), problems)
    });

    match (names.and_then(hardware::Names::complete), patch) {
        (Some(hardware), Some(patch)) if errors.is_empty() => Ok(Config { hardware, patch }),
        _ => Err(errors),
    }
}

fn read<T>(
    path: &Path,
    errors: &mut Vec<ConfigError>,
    parse: impl FnOnce(&str, &mut Problems) -> Option<T>,
) -> Option<T> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            errors.push(ConfigError {
                file: path.to_owned(),
                line: None,
                reason: format!("cannot read the file: {error}"),
            });
            return None;
        }
    };
    let mut problems = Problems::default();
    let result = parse(&text, &mut problems);
    problems
        .0
        .sort_by_key(|problem| problem.span.as_ref().map(|span| span.start));
    errors.extend(problems.0.into_iter().map(|problem| ConfigError {
        file: path.to_owned(),
        line: problem.span.map(|span| line_of(&text, span.start)),
        reason: problem.reason,
    }));
    result
}

fn line_of(text: &str, offset: usize) -> usize {
    let before = &text.as_bytes()[..offset.min(text.len())];
    before.split(|byte| *byte == b'\n').count()
}

fn deserialize<T: DeserializeOwned>(text: &str, problems: &mut Problems) -> Option<T> {
    toml::from_str(text)
        .map_err(|error| {
            problems.0.push(Problem {
                span: error.span(),
                reason: error.message().to_owned(),
            });
        })
        .ok()
}
