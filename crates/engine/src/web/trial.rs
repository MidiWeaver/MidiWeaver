//! The patch that a page tries, alone: no device receives anything.

use std::time::{Duration, Instant};

use midiweaver_core::config::{self, Draft};
use midiweaver_core::trial::Trial;
use serde_json::{Value, json};

/// The page does not need the values more often.
const SHOWN: Duration = Duration::from_millis(50);
/// What happens within this time is heard together, to let the Pi rest.
const REST: Duration = Duration::from_millis(5);

pub struct Tries {
    trial: Option<Trial>,
    /// How the page tells it from the one before.
    id: Value,
    begun: Instant,
    last: Option<Instant>,
    /// What the page knows.
    shown: String,
    /// Not sent yet.
    errors: Option<Value>,
    /// The page plays what it gives.
    is_heard: bool,
}

impl Tries {
    pub fn new() -> Self {
        Self {
            trial: None,
            id: Value::Null,
            begun: Instant::now(),
            last: None,
            shown: String::new(),
            errors: None,
            is_heard: false,
        }
    }

    /// Returns whether `request` was about this.
    pub fn call(&mut self, request: &Value) -> bool {
        let text = |key: &str| request[key].as_str().unwrap_or_default();
        match text("call") {
            "try" => {
                self.begin(&request["patch"], text("tempo"));
                self.id = request["id"].clone();
                self.is_heard = request["sound"] == true;
                if let (Some(trial), true) = (&mut self.trial, self.is_heard) {
                    trial.record();
                }
            }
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
            Err(errors) => self.errors = Some(json!({ "errors": errors })),
        }
    }

    /// It is played as far as now.
    fn ready(&mut self) -> Option<&mut Trial> {
        let trial = self.trial.as_mut()?;
        trial.advance(self.begun.elapsed());
        Some(trial)
    }

    /// How long nothing has to be asked, at most `rest`.
    pub fn rest(&self, rest: Duration) -> Duration {
        let next = self.trial.as_ref().filter(|_| self.is_heard);
        let next = next.and_then(Trial::next);
        next.map_or(rest, |next| {
            next.saturating_sub(self.begun.elapsed()).clamp(REST, rest)
        })
    }

    /// What has to be heard since the last call: the time in seconds, the output
    /// or `null` for a key, and the bytes of the message.
    pub fn sound(&mut self) -> Option<String> {
        if !self.is_heard {
            return None;
        }
        let trial = self.ready()?;
        let played = trial.take_played();
        if played.is_empty() {
            return None;
        }
        let played = played.iter().map(|played| {
            let output = played.output.map(|output| trial.output_name(output));
            let mut bytes = Vec::new();
            played.message.write(&mut bytes);
            json!([played.at.as_secs_f64(), output, bytes])
        });
        let played: Vec<Value> = played.collect();
        Some(json!({ "sound": { "id": self.id, "played": played } }).to_string())
    }

    /// What has changed for the page, to be asked often.
    pub fn news(&mut self) -> Option<String> {
        if let Some(errors) = self.errors.take() {
            return Some(self.answer(errors));
        }
        self.ready()?;
        if self.last.is_some_and(|last| last.elapsed() < SHOWN) {
            return None;
        }
        self.last = Some(Instant::now());
        let view = serde_json::to_value(self.trial.as_mut()?.view()).ok()?;
        let text = self.answer(view);
        if text == self.shown {
            return None;
        }
        self.shown.clone_from(&text);
        Some(text)
    }

    fn answer(&self, mut trial: Value) -> String {
        trial["id"] = self.id.clone();
        json!({ "trial": trial }).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ECHO: &str = r#"{
        "inputs": { "keys": "midi" },
        "outputs": { "out": "midi" },
        "flows": [{ "from": "keys", "through": [{ "node": "delay", "time": "30ms" }], "to": "out" }]
    }"#;

    fn begin(sound: bool) -> Tries {
        let mut tries = Tries::new();
        let patch: Value = serde_json::from_str(ECHO).unwrap();
        let request =
            json!({ "call": "try", "id": 7, "patch": patch, "tempo": "120bpm", "sound": sound });
        assert!(tries.call(&request));
        let key = json!({ "call": "play", "input": "keys", "note": 60, "velocity": 100 });
        assert!(tries.call(&key));
        tries
    }

    #[test]
    fn what_is_played_is_heard_with_its_time() {
        let mut tries = begin(true);
        let sound = |tries: &mut Tries| {
            let text = tries.sound()?;
            let news: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(news["sound"]["id"], 7);
            Some(news["sound"]["played"].as_array().unwrap().clone())
        };
        let key = sound(&mut tries).unwrap();
        assert_eq!(key.len(), 1);
        assert_eq!(key[0][1], Value::Null);
        assert_eq!(key[0][2], json!([0x90, 60, 100]));
        assert!(tries.rest(Duration::from_millis(50)) <= Duration::from_millis(30));

        // However late it is asked, the time is the right one.
        std::thread::sleep(Duration::from_millis(80));
        let note = sound(&mut tries).unwrap();
        assert_eq!(
            (&note[0][1], &note[0][2]),
            (&json!("out"), &json!([0x90, 60, 100]))
        );
        let after = note[0][0].as_f64().unwrap() - key[0][0].as_f64().unwrap();
        assert!((after - 0.03).abs() < 1e-6, "{after}");
        assert_eq!(sound(&mut tries), None);
    }

    #[test]
    fn nothing_more_is_done_for_a_page_that_does_not_listen() {
        let mut tries = begin(false);
        assert_eq!(tries.sound(), None);
        let rest = Duration::from_millis(50);
        assert_eq!(tries.rest(rest), rest);
        assert!(tries.news().is_some());
    }
}
