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

#[test]
fn each_position_has_its_value() {
    let selector = r#"{ type = "selector", positions = 4 }"#;
    let map = r#"{ node = "map", in = [0, 1, 3], out = [0, 0.3, 1], as = "unipolar" }"#;
    let mut rig = Rig::new("map_values", "choice", selector, &[map, TO_CC]);
    assert_eq!(rig.cc(5, 127), [cc(80, 127)]);
    // Position 2 gives nothing.
    assert_eq!(rig.cc(5, 80), []);
    assert_eq!(rig.cc(5, 40), [cc(80, 38)]);
    assert_eq!(rig.cc(5, 0), [cc(80, 0)]);

    let map = r#"{ node = "map", in = [3, 0], out = [5, 9] }"#;
    let mut rig = Rig::new("map_positions", "choice", selector, &[map, TO_PROGRAM]);
    assert_eq!(rig.cc(5, 0), [program(9)]);
    assert_eq!(rig.cc(5, 127), [program(5)]);
}

#[test]
fn some_positions_hold_a_note() {
    let selector = r#"{ type = "selector", positions = 4 }"#;
    let map = r#"{ node = "map", in = [0, 1, 2, 3], out = [false, true, false, true] }"#;
    let mut rig = Rig::new("map_note", "choice", selector, &[map, TO_NOTE]);
    assert_eq!(rig.cc(5, 40), [note_on(60)]);
    assert_eq!(rig.cc(5, 80), [note_off(60)]);
    assert_eq!(rig.cc(5, 127), [note_on(60)]);
    assert_eq!(rig.unplug(), [note_off(60)]);
}

/// Its release gives nothing.
#[test]
fn a_button_chooses_a_program() {
    let map = r#"{ node = "map", in = [true], out = [12] }"#;
    let mut rig = Rig::new("map_button", "button", r#""on_off""#, &[map, TO_PROGRAM]);
    assert_eq!(rig.cc(3, 127), [program(12)]);
    assert_eq!(rig.cc(3, 0), []);
    assert_eq!(rig.cc(3, 127), [program(12)]);
}

/// Another control moves the result: the value of the last position counts, even
/// where the present one gives nothing.
#[test]
fn a_calculation_keeps_the_last_value() {
    let patch = patch(
        "{ type = \"selector\", positions = 4 }\nother = \"unipolar\"",
        &[
            r#"{ node = "map", in = [0, 3], out = [0, 0.6], as = "unipolar" }"#,
            r#"{ node = "sum", with = "other" }"#,
            TO_CC,
        ],
    );
    let setup = "[[routes]]\nuse = \"test\"\ninputs = { in = \"choice\", other = \"other\" }\nto = \"synth\"\n";
    let mut rig = Rig::with("map_sum", setup, &patch);
    assert_eq!(rig.cc(5, 127), [cc(80, 76)]);
    assert_eq!(rig.cc(2, 20), [cc(80, 96)]);
    assert_eq!(rig.cc(5, 40), []);
    assert_eq!(rig.cc(2, 30), [cc(80, 106)]);
}

/// An inverted map counts from the highest position that it gives.
#[test]
fn invert_after_map() {
    let selector = r#"{ type = "selector", positions = 2 }"#;
    let map = r#"{ node = "map", in = [0, 1], out = [0, 5] }"#;
    let mut rig = Rig::new("map_invert", "choice", selector, &[map, INVERT, TO_PROGRAM]);
    assert_eq!(rig.cc(5, 0), [program(5)]);
    assert_eq!(rig.cc(5, 127), [program(0)]);
}

/// The errors of a patch that has only this node before the output.
fn errors(name: &str, kind: &str, through: &[&str]) -> Vec<String> {
    let errors = load(name, &route("choice"), &patch(kind, through)).unwrap_err();
    let patch = errors.into_iter().filter_map(|error| {
        let (_, reason) = error.split_once("patches/test.toml:")?;
        Some(reason.split_once(": ")?.1.to_owned())
    });
    patch.collect()
}

#[test]
fn wrong_maps() {
    let selector = r#"{ type = "selector", positions = 4 }"#;
    let cases = [
        (
            r#"{ node = "map", out = [0] }"#,
            "node `map`: missing key `in`",
        ),
        (
            r#"{ node = "map", in = [0, 1], out = [0] }"#,
            "node `map`: `out` must have as many values as `in`: 2, not 1",
        ),
        (
            r#"{ node = "map", in = [0, 0], out = [0, 1] }"#,
            "node `map`: `in` contains the same value twice",
        ),
        (
            r#"{ node = "map", in = [0, true], out = [0, 1] }"#,
            "node `map`: `in` must be a list of positions, from 0 to 127, or of true and false",
        ),
        (
            r#"{ node = "map", in = [0, 1], out = [0, 0.5] }"#,
            "node `map`: `out` must be a list of positions, from 0 to 127, or of true and false: for other numbers, add `as`, which must be unipolar or bipolar",
        ),
        (
            r#"{ node = "map", in = [0], out = [true], as = "unipolar" }"#,
            "node `map`: `out` must be a list of numbers",
        ),
        (
            r#"{ node = "map", in = [0], out = [true], as = "on_off" }"#,
            "node `map`: `as` must be unipolar or bipolar",
        ),
        (
            r#"{ node = "map", in = [0, 4], out = [0, 1] }"#,
            "node `map`: `in` has the position 4, but it receives a selector with 4 positions, from 0 to 3",
        ),
        (
            r#"{ node = "map", in = [true], out = [0] }"#,
            "node `map` expects on/off but receives selector",
        ),
    ];
    for (i, (node, expected)) in cases.into_iter().enumerate() {
        let errors = errors(&format!("map_{i}"), selector, &[node, TO_PROGRAM]);
        assert_eq!(errors, [expected]);
    }
}

#[test]
fn map_takes_no_parameter() {
    let node = r#"{ node = "map", in = [0], out = ["$x"], as = "unipolar" }"#;
    let patch = "[params]\nx = { type = \"unipolar\", default = 0 }\n".to_owned()
        + &patch(r#"{ type = "selector", positions = 4 }"#, &[node, TO_CC]);
    let errors = load("map_param", &route("choice"), &patch).unwrap_err();
    assert!(
        errors[0].ends_with("node `map`: `out` cannot take a parameter"),
        "{errors:?}"
    );
}

/// The parameter must have all the positions that the node gives, not as many.
#[test]
fn map_goes_to_a_selector() {
    let patch = |out: &str| {
        format!(
            r#"
[inputs]
in = "on_off"
keys = "midi"
[outputs]
out = "midi"
[params.shift]
type = "selector"
options = [0, 12, 24]
default = 0
[[flows]]
from = "in"
through = [{{ node = "map", in = [false, true], out = {out} }}]
to = "$shift"
[[flows]]
from = "keys"
through = [
  {{ node = "filter", type = "note" }},
  {{ node = "transpose", semitones = "$shift" }},
]
to = "out"
"#
        )
    };
    let setup = "[[routes]]\nuse = \"test\"\ninputs = { in = \"button\", keys = \"desk\" }\nto = \"synth\"\n";
    let mut rig = Rig::with("map_shift", setup, &patch("[0, 1]"));
    assert_eq!(rig.message(&note_on(60)), [note_on(60)]);
    rig.cc(3, 127);
    assert_eq!(rig.message(&note_on(61)), [note_on(73)]);
    rig.cc(3, 0);
    assert_eq!(rig.message(&note_on(62)), [note_on(62)]);

    let errors = load("map_shift_wrong", setup, &patch("[0, 3]")).unwrap_err();
    assert!(
        errors[0].ends_with(
            "parameter `shift` has 3 options, from 0 to 2, but it receives the position 3"
        ),
        "{errors:?}"
    );
}

const THRESHOLD: &str = r#"{ node = "zones", at = [0.4], out = [false, true] }"#;

impl Rig {
    fn pot(&mut self, raw: u16) -> Vec<Message> {
        let input = self.0.input("pot").unwrap();
        let mut sent = Vec::new();
        self.0
            .adc(input, raw, |_, message| sent.push(message.clone()));
        sent
    }
}

#[test]
fn a_pedal_has_a_threshold() {
    let kind = r#""unipolar""#;
    let mut rig = Rig::new("zones_note", "knob", kind, &[THRESHOLD, TO_NOTE]);
    // There is no note to release yet.
    assert_eq!(rig.cc(1, 20), []);
    assert_eq!(rig.cc(1, 60), [note_on(60)]);
    // Still down: this is not another press.
    assert_eq!(rig.cc(1, 100), []);
    assert_eq!(rig.cc(1, 70), []);
    assert_eq!(rig.cc(1, 10), [note_off(60)]);
    assert_eq!(rig.cc(1, 0), []);
    assert_eq!(rig.cc(1, 127), [note_on(60)]);
    // Forgotten when the device leaves: the same zone is new.
    assert_eq!(rig.unplug(), [note_off(60)]);
    assert_eq!(rig.cc(1, 127), [note_on(60)]);
}

#[test]
fn zones_choose() {
    let zones = r#"{ node = "zones", at = [0.1, 0.7], out = [1, 2, 9] }"#;
    let mut rig = Rig::new(
        "zones_program",
        "knob",
        r#""unipolar""#,
        &[zones, TO_PROGRAM],
    );
    assert_eq!(rig.cc(1, 127), [program(9)]);
    // Straight to the zone where it arrives.
    assert_eq!(rig.cc(1, 0), [program(1)]);
    assert_eq!(rig.cc(1, 12), []);
    assert_eq!(rig.cc(1, 13), [program(2)]);
    assert_eq!(rig.cc(1, 88), []);
    assert_eq!(rig.cc(1, 89), [program(9)]);

    let zones = r#"{ node = "zones", at = [-0.5, 0.5], out = [-1, 0, 1], as = "bipolar" }"#;
    let bend = r#"{ node = "to_pitchbend", channel = 1 }"#;
    let mut rig = Rig::new("zones_bend", "wheel", r#""bipolar""#, &[zones, bend]);
    let bend = |value| Message::PitchBend { channel: 1, value };
    assert_eq!(rig.message(&bend(100)), [bend(0)]);
    assert_eq!(rig.message(&bend(-7000)), [bend(-8192)]);
    assert_eq!(rig.message(&bend(6000)), [bend(8191)]);
}

/// Two zones with the same result are one.
#[test]
fn only_a_new_result_is_given() {
    let zones = r#"{ node = "zones", at = [0.3, 0.6], out = [0, 1, 1] }"#;
    let mut rig = Rig::new("zones_same", "knob", r#""unipolar""#, &[zones, TO_PROGRAM]);
    assert_eq!(rig.cc(1, 50), [program(1)]);
    assert_eq!(rig.cc(1, 100), []);
    assert_eq!(rig.cc(1, 50), []);
    assert_eq!(rig.cc(1, 0), [program(0)]);
}

#[test]
fn a_margin_holds_the_zone() {
    let zones = r#"{ node = "zones", at = [0.4], out = [false, true], margin = 0.05 }"#;
    let mut rig = Rig::new("margin", "knob", r#""unipolar""#, &[zones, TO_NOTE]);
    // The first value has no margin: 51 is 0.402.
    assert_eq!(rig.cc(1, 51), [note_on(60)]);
    assert_eq!(rig.cc(1, 45), []);
    assert_eq!(rig.cc(1, 44), [note_off(60)]);
    assert_eq!(rig.cc(1, 57), []);
    assert_eq!(rig.cc(1, 58), [note_on(60)]);

    // Both ends are always within reach.
    let zones = r#"{ node = "zones", at = [0.05, 0.95], out = [0, 1, 2], margin = 0.2 }"#;
    let mut rig = Rig::new("margin_ends", "knob", r#""unipolar""#, &[zones, TO_PROGRAM]);
    assert_eq!(rig.cc(1, 64), [program(1)]);
    assert_eq!(rig.cc(1, 1), []);
    assert_eq!(rig.cc(1, 0), [program(0)]);
    assert_eq!(rig.cc(1, 127), [program(2)]);
}

/// A potentiometer on a border: its noise must not make it hesitate.
#[test]
fn the_noise_of_a_pot_changes_nothing() {
    let zones = r#"{ node = "zones", at = [0.5], out = [0, 1] }"#;
    let mut rig = Rig::new("noise", "pot", r#""unipolar""#, &[zones, TO_PROGRAM]);
    assert_eq!(rig.pot(513), [program(1)]);
    for raw in [511, 512, 510, 513, 511] {
        assert_eq!(rig.pot(raw), []);
    }
    assert_eq!(rig.pot(508), [program(0)]);
}

/// Above the threshold at startup, a potentiometer has not been pressed.
#[test]
fn a_pot_is_not_pressed_at_startup() {
    let kind = r#""unipolar""#;
    let mut rig = Rig::new("pot_note", "pot", kind, &[THRESHOLD, TO_NOTE]);
    assert_eq!(rig.pot(900), []);
    assert_eq!(rig.pot(1000), []);
    rig.pot(0);
    assert_eq!(rig.pot(900), [note_on(60)]);

    // Its value goes out all the same.
    let mut rig = Rig::new("pot_cc", "pot", kind, &[THRESHOLD, TO_CC]);
    assert_eq!(rig.pot(900), [cc(80, 127)]);
}

/// The bank comes with its program each time.
#[test]
fn a_bank_is_sent_whole() {
    let program_in_bank = r#"{ node = "to_program", channel = 1, bank = 0 }"#;
    let zones = r#"{ node = "zones", at = [0.5], out = [0, 1] }"#;
    let mut rig = Rig::new("bank", "pot", r#""unipolar""#, &[zones, program_in_bank]);
    for (raw, number) in [(0, 0), (1023, 1), (0, 0)] {
        assert_eq!(rig.pot(raw), [cc(0, 0), cc(32, 0), program(number)]);
    }
}

/// The result moves with the other input, even if the zone is the same.
#[test]
fn zones_in_a_calculation() {
    let inputs = "\"unipolar\"\nother = \"unipolar\"";
    let setup = "[[routes]]\nuse = \"test\"\ninputs = { in = \"knob\", other = \"other\" }\nto = \"synth\"\n";
    let before = [
        r#"{ node = "zones", at = [0.5], out = [0, 0.6], as = "unipolar" }"#,
        r#"{ node = "sum", with = "other" }"#,
        TO_CC,
    ];
    let mut rig = Rig::with("zones_sum", setup, &patch(inputs, &before));
    assert_eq!(rig.cc(1, 127), [cc(80, 76)]);
    assert_eq!(rig.cc(2, 20), [cc(80, 96)]);
    assert_eq!(rig.cc(1, 100), []);
    assert_eq!(rig.cc(2, 30), [cc(80, 106)]);
    assert_eq!(rig.cc(1, 0), [cc(80, 30)]);

    let after = [
        r#"{ node = "sum", with = "other" }"#,
        r#"{ node = "zones", at = [0.5], out = [false, true] }"#,
        TO_NOTE,
    ];
    let mut rig = Rig::with("sum_zones", setup, &patch(inputs, &after));
    assert_eq!(rig.cc(1, 40), []);
    assert_eq!(rig.cc(2, 40), [note_on(60)]);
    assert_eq!(rig.cc(1, 50), []);
    assert_eq!(rig.cc(2, 0), [note_off(60)]);
}

/// The way back: the release waits as long as the note.
#[test]
fn a_calculated_note_after_a_delay() {
    let through = [
        r#"{ node = "sum", with = "other" }"#,
        r#"{ node = "zones", at = [0.5], out = [false, true] }"#,
        TO_NOTE,
        r#"{ node = "delay", time = "10ms" }"#,
    ];
    let setup = format!(
        "start = \"a\"\n[controls]\nscene = {{ a = \"verse\", b = \"chorus\" }}\n[[scenes.a.routes]]\nuse = \"test\"\ninputs = {{ in = \"knob\", other = \"other\" }}\nto = \"synth\"\n{}",
        "[[scenes.b.routes]]\nuse = \"to_cc\"\nfrom = \"wheel_cc\"\nto = \"synth\"\nparams = { cc = 81, channel = 1 }\n"
            .replace("wheel_cc", "endless")
    );
    let inputs = "\"unipolar\"\nother = \"unipolar\"";
    let mut rig = Rig::with("sum_delay", &setup, &patch(inputs, &through));
    assert_eq!(rig.cc(1, 100), []);
    assert_eq!(rig.poll(10), [note_on(60)]);
    assert_eq!(rig.cc(1, 0), []);
    assert_eq!(rig.poll(20), [note_off(60)]);

    // The scene changes while the note waits: it still ends.
    assert_eq!(rig.cc(1, 100), []);
    assert_eq!(rig.cc(31, 127), []);
    assert_eq!(rig.cc(1, 0), []);
    let mut playing = 0_i32;
    for time in 20..60 {
        for message in rig.poll(time) {
            match message {
                Message::NoteOn { .. } => playing += 1,
                Message::NoteOff { .. } => playing = 0,
                _ => {}
            }
        }
    }
    assert_eq!(playing, 0);
}

/// An LFO opens and closes a note.
#[test]
fn an_lfo_plays_a_note() {
    let patch = r#"
[outputs]
out = "midi"
[[flows]]
through = [
  { node = "lfo", period = "100ms", shape = "square" },
  { node = "zones", at = [0.5], out = [false, true] },
  { node = "to_note", note = 60, channel = 1 },
]
to = "out"
"#;
    let mut rig = Rig::with("lfo", "[[routes]]\nuse = \"test\"\nto = \"synth\"\n", patch);
    let mut notes = Vec::new();
    for time in 0..200 {
        let sent = rig.poll(time);
        notes.extend(sent.into_iter().map(|message| (time, message)));
    }
    let expected = [
        (0, note_on(60)),
        (50, note_off(60)),
        (100, note_on(60)),
        (150, note_off(60)),
    ];
    assert_eq!(notes, expected);
}

/// A pedal starts an envelope with a threshold.
#[test]
fn zones_move_an_envelope() {
    let through = [
        THRESHOLD,
        r#"{ node = "envelope", attack = "0ms", release = "0ms" }"#,
        TO_CC,
    ];
    let mut rig = Rig::new("envelope", "knob", r#""unipolar""#, &through);
    let mut play = |value, time| {
        let mut sent = rig.cc(1, value);
        sent.extend(rig.poll(time));
        sent
    };
    assert_eq!(play(100, 10), [cc(80, 127)]);
    assert_eq!(play(120, 20), []);
    assert_eq!(play(0, 30), [cc(80, 0)]);
}

#[test]
fn an_encoder_starts_in_the_zone_in_use() {
    let zones = r#"{ node = "zones", at = [0.25, 0.5, 0.75], out = [0, 1, 2, 3] }"#;
    let setup = route("endless") + "[[routes]]\nfrom = \"desk\"\nto = \"synth\"\n";
    let patch = patch(r#""unipolar""#, &[zones, TO_PROGRAM]);
    let mut rig = Rig::with("zones_encoder", &setup, &patch);
    assert_eq!(rig.message(&program(2)), [program(2)]);
    // The nearest position of zone 2, seen from 0, is just above the border.
    assert_eq!(rig.cc(7, 127)[0], program(1));
    assert_eq!(rig.message(&program(3)), [program(3)]);
    assert_eq!(rig.cc(7, 127)[0], program(2));
}

#[test]
fn wrong_zones() {
    let kind = r#""unipolar""#;
    let cases = [
        (
            r#"{ node = "zones", out = [0] }"#,
            "node `zones`: missing key `at`",
        ),
        (
            r#"{ node = "zones", at = [], out = [0] }"#,
            "node `zones`: `at` must be a list of 1 to 127 numbers",
        ),
        (
            r#"{ node = "zones", at = [0.5, 0.5], out = [0, 1, 2] }"#,
            "node `zones`: `at` must be in increasing order",
        ),
        (
            r#"{ node = "zones", at = [0.5], out = [0] }"#,
            "node `zones`: `out` must have one value more than `at`: 2, not 1",
        ),
        (
            r#"{ node = "zones", at = [0.5], out = [0, 1], margin = -1 }"#,
            "node `zones`: `margin` must be a number from 0 to 1",
        ),
    ];
    for (i, (node, expected)) in cases.into_iter().enumerate() {
        let errors = errors(&format!("zones_{i}"), kind, &[node, TO_PROGRAM]);
        assert_eq!(errors, [expected]);
    }
    let selector = r#"{ type = "selector", positions = 4 }"#;
    let zones = r#"{ node = "zones", at = [0.5], out = [0, 1] }"#;
    assert_eq!(
        errors("zones_selector", selector, &[zones, TO_PROGRAM]),
        ["node `zones` expects unipolar 0..1 or bipolar -1..1 but receives selector"]
    );
}

/// What needs keys cannot follow a calculation.
#[test]
fn keys_do_not_come_from_a_calculation() {
    let expected = "cannot come after a movement or a calculation with other inputs: put the result in a signal, from which another flow begins";
    let arpeggiator = r#"{ node = "arpeggiator", step = "10ms" }"#;
    let sum = r#"{ node = "sum", with = "other" }"#;
    let envelope = r#"{ node = "envelope" }"#;
    let cases = [
        ("arpeggiator", vec![sum, THRESHOLD, TO_NOTE, arpeggiator]),
        ("envelope", vec![sum, THRESHOLD, envelope, TO_CC]),
        (
            "envelope",
            vec![THRESHOLD, envelope, THRESHOLD, envelope, TO_CC],
        ),
    ];
    let inputs = "\"unipolar\"\nother = { type = \"unipolar\", optional = true }";
    for (i, (node, through)) in cases.into_iter().enumerate() {
        let errors = errors(&format!("keys_{i}"), inputs, &through);
        assert_eq!(errors[0], format!("node `{node}` {expected}"));
    }
}
