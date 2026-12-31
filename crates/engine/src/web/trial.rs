//! The patch that a page tries, alone: no device receives anything.

use std::time::{Duration, Instant};

use midiweaver_core::config::{self, Draft};
use midiweaver_core::trial::Trial;
use serde_json::{Value, json};

/// The page does not need the values more often.
const SHOWN: Duration = Duration::from_millis(50);

pub struct Tries {
    trial: Option<Trial>,
    begun: Instant,
    last: Option<Instant>,
    /// What the page knows.
    shown: String,
    /// Not sent yet.
    errors: Option<Value>,
}

impl Tries {
    pub fn new() -> Self {
        Self {
            trial: None,
            begun: Instant::now(),
            last: None,
            shown: String::new(),
            errors: None,
        }
    }

    /// Returns whether `request` was about this.
    pub fn call(&mut self, request: &Value) -> bool {
        let text = |key: &str| request[key].as_str().unwrap_or_default();
        match text("call") {
            "try" => self.begin(&request["patch"], text("tempo")),
            "play" => {
                let small = |key: &str| request[key].as_u64().and_then(|n| u8::try_from(n).ok());
                if let (Some(trial), Some(note)) = (self.ready(), small("note")) {
                    trial.play(text("input"), note, small("velocity"));
                }
            }
            "turn" => {
                if let (Some(trial), Some(value)) = (self.ready(), request["value"].as_f64()) {
                    trial.turn(text("name"), value);
                }
            }
            _ => return false,
        }
        true
    }

    /// Without a patch, there is nothing more to try.
    fn begin(&mut self, patch: &Value, tempo: &str) {
        *self = Self::new();
        if patch.is_null() {
            return;
        }
        let draft: Result<Draft, _> = serde_json::from_value(patch.clone());
        let text = draft.map_err(|error| error.to_string());
        let text = text.and_then(|draft| config::merge("", &draft));
        let trial = text.map_err(|error| vec![error]);
        match trial.and_then(|text| Trial::new(&text, tempo)) {
            Ok(trial) => self.trial = Some(trial),
            Err(errors) => self.errors = Some(json!({ "trial": { "errors": errors } })),
        }
    }

    /// It is played as far as now.
    fn ready(&mut self) -> Option<&mut Trial> {
        let trial = self.trial.as_mut()?;
        trial.advance(self.begun.elapsed());
        Some(trial)
    }

    /// What has changed for the page, to be asked often.
    pub fn news(&mut self) -> Option<String> {
        if let Some(errors) = self.errors.take() {
            return Some(errors.to_string());
        }
        self.ready()?;
        if self.last.is_some_and(|last| last.elapsed() < SHOWN) {
            return None;
        }
        self.last = Some(Instant::now());
        let text = json!({ "trial": self.trial.as_mut()?.view() }).to_string();
        if text == self.shown {
            return None;
        }
        self.shown.clone_from(&text);
        Some(text)
    }
}
