//! Nodes that turn a control the other way round or give it other values.

use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;

const HARDWARE: &str = r#"
[inputs]
desk = { type = "midi", device = "a" }
knob = { type = "cc", source = "desk", channel = 1, cc = 1 }
other = { type = "cc", source = "desk", channel = 1, cc = 2 }
wheel = { type = "pitchbend", source = "desk", channel = 1 }
button = { type = "cc", source = "desk", channel = 1, cc = 3, as = "on_off" }
latch = { type = "cc", source = "desk", channel = 1, cc = 4, as = "on_off", toggle = true }
choice = { type = "cc", source = "desk", channel = 1, cc = 5, as = "selector" }
dial = { type = "cc", source = "desk", channel = 1, cc = 6, as = "selector", right = 1, left = 127 }
endless = { type = "cc", source = "desk", channel = 1, cc = 7, right = 1, left = 127, steps = 127 }
verse = { type = "cc", source = "desk", channel = 1, cc = 30, as = "on_off" }
chorus = { type = "cc", source = "desk", channel = 1, cc = 31, as = "on_off" }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0 }
[outputs]
synth = { type = "midi", device = "b" }
"#;

const TO_CC: &str = r#"{ node = "to_cc", cc = 80, channel = 1 }"#;
const TO_NOTE: &str = r#"{ node = "to_note", note = 60, channel = 1 }"#;
const TO_PROGRAM: &str = r#"{ node = "to_program", channel = 1 }"#;

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("remake_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

/// A patch with a single flow, from an input of type `kind`.
fn patch(kind: &str, through: &[&str]) -> String {
    let through = through.join(", ");
    format!(
        "[inputs]\nin = {kind}\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{through}]\nto = \"out\"\n"
    )
}

fn route(from: &str) -> String {
    format!("[[routes]]\nuse = \"test\"\nfrom = \"{from}\"\nto = \"synth\"\n")
}

struct Rig(Router);

impl Rig {
    /// The control `from` goes through these nodes.
    fn new(name: &str, from: &str, kind: &str, through: &[&str]) -> Self {
        Self::with(name, &route(from), &patch(kind, through))
    }

    fn with(name: &str, setup: &str, patch: &str) -> Self {
        Self(Router::new(&load(name, setup, patch).unwrap()))
    }

    fn message(&mut self, message: &Message) -> Vec<Message> {
        let input = self.0.input("desk").unwrap();
        let mut sent = Vec::new();
        self.0
            .handle(input, message, |_, message| sent.push(message.clone()));
        sent
    }

    fn cc(&mut self, number: u8, value: u8) -> Vec<Message> {
        self.message(&cc(number, value))
    }

    fn poll(&mut self, ms: u64) -> Vec<Message> {
        let mut sent = Vec::new();
        self.0.poll(Duration::from_millis(ms), |_, message| {
            sent.push(message.clone());
        });
        sent
    }

    fn unplug(&mut self) -> Vec<Message> {
        let input = self.0.input("desk").unwrap();
        let mut sent = Vec::new();
        self.0
            .unplug(input, |_, message| sent.push(message.clone()));
        sent
    }
}

const fn cc(number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel: 1,
        number,
        value,
    }
}

const fn note_on(note: u8) -> Message {
    Message::NoteOn {
        channel: 1,
        note,
        velocity: 100,
    }
}

const fn note_off(note: u8) -> Message {
    Message::NoteOff {
        channel: 1,
        note,
        velocity: 0,
    }
}

const fn program(number: u8) -> Message {
    Message::ProgramChange { channel: 1, number }
}

const INVERT: &str = r#"{ node = "invert" }"#;

#[test]
fn a_knob_turns_the_other_way() {
    let mut rig = Rig::new("knob", "knob", r#""unipolar""#, &[INVERT, TO_CC]);
    for value in [0, 1, 64, 100, 127] {
        assert_eq!(rig.cc(1, value), [cc(80, 127 - value)]);
    }
}

#[test]
fn a_wheel_bends_the_other_way() {
    let through = [INVERT, r#"{ node = "to_pitchbend", channel = 1 }"#];
    let mut rig = Rig::new("wheel", "wheel", r#""bipolar""#, &through);
    let bend = |value| Message::PitchBend { channel: 1, value };
    for (received, sent) in [(8191, -8192), (-8192, 8191), (0, 0)] {
        assert_eq!(rig.message(&bend(received)), [bend(sent)]);
    }
}

#[test]
fn a_selector_counts_from_the_end() {
    let kind = r#"{ type = "selector", positions = 4 }"#;
    let mut rig = Rig::new("choice", "choice", kind, &[INVERT, TO_PROGRAM]);
    for (value, number) in [(0, 3), (40, 2), (80, 1), (127, 0)] {
        assert_eq!(rig.cc(5, value), [program(number)]);
    }
}

/// The note begins when the button is released.
#[test]
fn a_button_plays_when_it_is_released() {
    let mut rig = Rig::new("button", "button", r#""on_off""#, &[INVERT, TO_NOTE]);
    assert_eq!(rig.cc(3, 0), [note_on(60)]);
    assert_eq!(rig.cc(3, 127), [note_off(60)]);
    assert_eq!(rig.cc(3, 0), [note_on(60)]);
    assert_eq!(rig.unplug(), [note_off(60)]);
}

/// The pedal is down while the button is up.
#[test]
fn a_pedal_of_the_other_polarity() {
    let sustain = r#"{ node = "to_cc", cc = 64, channel = 1 }"#;
    let mut rig = Rig::new("pedal", "button", r#""on_off""#, &[INVERT, sustain]);
    assert_eq!(rig.cc(3, 127), [cc(64, 0)]);
    assert_eq!(rig.cc(3, 0), [cc(64, 127)]);
    assert_eq!(rig.cc(3, 127), [cc(64, 0)]);
}

#[test]
fn an_inverted_button_after_a_delay() {
    let delay = r#"{ node = "delay", time = "10ms" }"#;
    for (i, through) in [[INVERT, delay, TO_NOTE], [delay, INVERT, TO_NOTE]]
        .iter()
        .enumerate()
    {
        let mut rig = Rig::new(&format!("delay_{i}"), "button", r#""on_off""#, through);
        assert_eq!(rig.cc(3, 0), []);
        assert_eq!(rig.poll(10), [note_on(60)]);
        assert_eq!(rig.cc(3, 127), []);
        assert_eq!(rig.poll(20), [note_off(60)]);
        assert_eq!(rig.cc(3, 0), []);
        assert_eq!(rig.poll(30), [note_on(60)]);
        assert_eq!(rig.cc(3, 127), []);
        assert_eq!(rig.poll(40), [note_off(60)]);
    }
}

/// The note to release is the one that was played, not that of the setting.
#[test]
fn a_setting_that_changes_leaves_no_note() {
    let note = r#"{ node = "to_note", note = "$note", channel = 1 }"#;
    let delay = r#"{ node = "delay", time = "0ms" }"#;
    let params = "[params.note]\ntype = \"selector\"\noptions = [60, 72]\ndefault = 0\n";
    let setup = route("button") + "params = { note = \"choice\" }\n";
    for (i, through) in [vec![INVERT, note], vec![delay, INVERT, note]]
        .iter()
        .enumerate()
    {
        let patch = params.to_owned() + &patch(r#""on_off""#, through);
        let mut rig = Rig::with(&format!("live_{i}"), &setup, &patch);
        assert_eq!(rig.cc(3, 0), [note_on(60)]);
        assert_eq!(rig.cc(5, 127), []);
        assert_eq!(rig.cc(3, 127), [note_off(60)]);
        assert_eq!(rig.cc(3, 0), [note_on(72)]);
    }
}

/// A key held in a scene is released there, even once it is over.
#[test]
fn a_note_ends_after_its_scene() {
    let setup = format!(
        "start = \"a\"\n[controls]\nscene = {{ a = \"verse\", b = \"chorus\" }}\n{}[[scenes.b.routes]]\nuse = \"to_cc\"\nfrom = \"knob\"\nto = \"synth\"\nparams = {{ cc = 81, channel = 1 }}\n",
        route("button").replace("[[routes]]", "[[scenes.a.routes]]")
    );
    let mut rig = Rig::with("scene", &setup, &patch(r#""on_off""#, &[INVERT, TO_NOTE]));
    assert_eq!(rig.cc(3, 0), [note_on(60)]);
    assert_eq!(rig.cc(31, 127), []);
    assert_eq!(rig.cc(3, 127), [note_off(60)]);
    assert_eq!(rig.cc(3, 0), []);
}

#[test]
fn an_encoder_starts_from_what_is_in_use() {
    let kind = r#"{ type = "selector", positions = 8 }"#;
    let setup = route("dial") + "[[routes]]\nfrom = \"desk\"\nto = \"synth\"\n";
    let mut rig = Rig::with("dial", &setup, &patch(kind, &[INVERT, TO_PROGRAM]));
    assert_eq!(rig.message(&program(5)), [program(5)]);
    let sent = rig.cc(6, 1);
    assert_eq!(sent[0], program(4));
    let sent = rig.cc(6, 127);
    assert_eq!(sent[0], program(5));

    let setup = route("endless") + "[[routes]]\nfrom = \"desk\"\nto = \"synth\"\n";
    let patch = patch(r#""unipolar""#, &[INVERT, TO_CC]);
    let mut rig = Rig::with("endless", &setup, &patch);
    assert_eq!(rig.cc(80, 50), [cc(80, 50)]);
    assert_eq!(rig.cc(7, 1)[0], cc(80, 49));
    assert_eq!(rig.cc(7, 127)[0], cc(80, 50));
}

/// Each press changes the parameter, whatever is between.
#[test]
fn a_toggle_starts_from_the_parameter() {
    let patch = r#"
[inputs]
latch = "on_off"
keys = "midi"
[outputs]
out = "midi"
[params]
hold = { type = "on_off", default = false }
[[flows]]
from = "latch"
through = [{ node = "invert" }]
to = "$hold"
[[flows]]
from = "keys"
through = [
  { node = "filter", type = "note" },
  { node = "arpeggiator", step = "10ms", hold = "$hold" },
]
to = "out"
"#;
    let setup = "[[routes]]\nuse = \"test\"\ninputs = { latch = \"latch\", keys = \"desk\" }\nto = \"synth\"\n";
    let mut rig = Rig::with("toggle", setup, patch);
    // Held at the first press, no more at the second one.
    for (time, held) in [(0, true), (100, false), (200, true)] {
        rig.cc(4, 127);
        rig.cc(4, 0);
        rig.message(&note_on(60));
        rig.message(&note_off(60));
        rig.poll(time + 50);
        assert_eq!(rig.poll(time + 90).contains(&note_on(60)), held, "{time}");
    }
}

#[test]
fn invert_needs_a_control() {
    let errors = load("midi", &route("desk"), &patch(r#""midi""#, &[INVERT])).unwrap_err();
    assert!(
        errors[0].contains("node `invert` expects on/off or selector or unipolar 0..1 or bipolar -1..1 but receives note or other MIDI"),
        "{errors:?}"
    );
}
