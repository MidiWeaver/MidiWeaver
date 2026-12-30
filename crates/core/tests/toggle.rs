//! `toggle`: a control that changes its state at each press.

use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::Router;

const HARDWARE: &str = r#"
[inputs]
desk = { type = "midi", device = "a" }
knob = { type = "cc", source = "desk", channel = 1, cc = 9 }
cc = { type = "cc", source = "desk", channel = 1, cc = 1, as = "on_off", toggle = true }
cc_2 = { type = "cc", source = "desk", channel = 1, cc = 2, as = "on_off", toggle = true }
pad = { type = "note", source = "desk", channel = 10, note = 36, toggle = true }
switch = { type = "switch", pin = "GPIO5", debounce_ms = 0, toggle = true }
[outputs]
synth = { type = "midi", device = "b" }
"#;
/// Gives CC 80, 0 or 127.
const TO_CC: &str = "[[routes]]\nfrom = \"BUTTON\"\nuse = \"to_cc\"\nparams = { cc = 80, channel = 1 }\nto = \"synth\"\n";
const TO_NOTE: &str = "[[routes]]\nfrom = \"pad\"\nuse = \"to_note\"\nparams = { note = 60, channel = 1 }\nto = \"synth\"\n";

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, hardware: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("toggle_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    if !patch.is_empty() {
        fs::write(dir.join("patches/test.toml"), patch).unwrap();
    }
    config::load(&dir).map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

struct Rig(Router);

impl Rig {
    fn new(name: &str, setup: &str, patch: &str) -> Self {
        Self(Router::new(&load(name, HARDWARE, setup, patch).unwrap()))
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

    /// What a press sends. The release must send nothing.
    fn press(&mut self, number: u8) -> Vec<Message> {
        let sent = self.cc(number, 127);
        assert_eq!(self.cc(number, 0), []);
        sent
    }

    fn pad(&mut self) -> Vec<Message> {
        let [on, off] = [note_on(10, 36), note_off(10, 36)];
        let sent = self.message(&on);
        assert_eq!(self.message(&off), []);
        sent
    }

    fn switch(&mut self, closed: bool, ms: u64) -> Vec<Message> {
        let input = self.0.input("switch").unwrap();
        let mut sent = Vec::new();
        self.0
            .switch(input, closed, Duration::from_millis(ms), |_, message| {
                sent.push(message.clone());
            });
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

const fn note_on(channel: u8, note: u8) -> Message {
    Message::NoteOn {
        channel,
        note,
        velocity: 100,
    }
}

const fn note_off(channel: u8, note: u8) -> Message {
    Message::NoteOff {
        channel,
        note,
        velocity: 0,
    }
}

#[test]
fn a_cc_changes_at_each_press() {
    let mut rig = Rig::new("cc", &TO_CC.replace("BUTTON", "cc"), "");
    // The first message may be a release.
    assert_eq!(rig.cc(1, 0), []);
    for value in [127, 0, 127] {
        assert_eq!(rig.press(1), [cc(80, value)]);
    }
    // The same press twice.
    assert_eq!(rig.cc(1, 127), [cc(80, 0)]);
    assert_eq!(rig.cc(1, 100), []);
}

#[test]
fn a_pad_holds_a_note() {
    let mut rig = Rig::new("pad", TO_NOTE, "");
    assert_eq!(rig.pad(), [note_on(1, 60)]);
    assert_eq!(rig.pad(), [note_off(1, 60)]);
    assert_eq!(rig.pad(), [note_on(1, 60)]);
}

#[test]
fn a_switch_changes_when_it_closes() {
    let mut rig = Rig::new("switch", &TO_CC.replace("BUTTON", "switch"), "");
    // Closed at startup: this is not a press.
    let input = rig.0.input("switch").unwrap();
    rig.0.init_switch(input, true);
    assert_eq!(rig.switch(false, 1), []);
    assert_eq!(rig.switch(true, 2), [cc(80, 127)]);
    assert_eq!(rig.switch(false, 3), []);
    assert_eq!(rig.switch(true, 4), [cc(80, 0)]);
}

/// Where only the presses count, none is lost.
#[test]
fn buttons_act_at_each_press() {
    let setup = format!(
        "start = \"one\"\n[controls]\nscene = {{ one = \"cc\", two = \"cc_2\" }}\n{}{}",
        TO_NOTE.replace("routes", "scenes.one.routes"),
        TO_NOTE.replace("routes", "scenes.two.routes"),
    );
    let mut rig = Rig::new("scenes", &setup, "");
    for _ in 0..3 {
        rig.press(2);
        assert_eq!(rig.0.scene(), Some(1));
        rig.press(1);
        assert_eq!(rig.0.scene(), Some(0));
    }

    let setup = format!(
        "[selectors]\nchoice = {{ cc = 0, cc_2 = 1 }}\n{}",
        TO_CC
            .replace("BUTTON", "choice")
            .replace("\"to_cc\"", "\"test\"")
            .replace("cc = 80, ", ""),
    );
    let patch = r#"
[inputs]
in = { type = "selector", positions = 2 }
[outputs]
out = "midi"
[params]
channel = { type = "channel" }
[[flows]]
from = "in"
through = [{ node = "to_program", channel = "$channel" }]
to = "out"
"#;
    let mut rig = Rig::new("selectors", &setup, patch);
    for _ in 0..3 {
        for (button, number) in [(2, 1), (1, 0)] {
            let program = Message::ProgramChange { channel: 1, number };
            assert_eq!(rig.press(button), [program]);
        }
    }

    let setup = format!(
        "[clock]\ntempo = \"120bpm\"\nto = [\"synth\"]\nplay = \"cc\"\n{}",
        TO_CC.replace("BUTTON", "cc_2")
    );
    let mut rig = Rig::new("play", &setup, "");
    for message in [RealTime::Start, RealTime::Stop, RealTime::Start] {
        assert_eq!(rig.press(1), [Message::RealTime(message)]);
    }
}

/// Unplugged while it is down, then plugged in again: the next press counts, and
/// for everything that the button controls.
#[test]
fn a_press_is_not_lost_after_unplugging() {
    let patch = r#"
[inputs]
in = "on_off"
[outputs]
out = "midi"
[params]
level = { type = "unipolar", default = 0 }
[[flows]]
from = "in"
through = [{ node = "range", out = ["$level", "$level"] }, { node = "to_cc", cc = 80, channel = 1 }]
to = "out"
"#;
    let setup =
        "[[routes]]\nfrom = \"cc\"\nuse = \"test\"\nparams = { level = \"cc\" }\nto = \"synth\"\n";
    let mut rig = Rig::new("unplug", setup, patch);
    assert_eq!(rig.cc(1, 127), [cc(80, 127)]);
    let input = rig.0.input("desk").unwrap();
    rig.0.unplug(input, |_, _| {});
    assert_eq!(rig.press(1), [cc(80, 0)]);
    assert_eq!(rig.press(1), [cc(80, 127)]);
}

/// A patch whose `hold` an arpeggio shows: it goes on without its key.
const HOLD: &str = r#"
[inputs]
in = "midi"
a = { type = "on_off", optional = true }
b = { type = "on_off", optional = true }
[outputs]
out = "midi"
[params]
hold = { type = "on_off", default = true }
[[flows]]
from = "a"
to = "$hold"
[[flows]]
from = "b"
to = "$hold"
[[flows]]
from = "in"
through = [{ node = "arpeggiator", step = "1s", hold = "$hold" }]
to = "out"
"#;

fn holds(rig: &mut Rig) -> bool {
    rig.0.panic(|_, _| {});
    rig.message(&note_on(1, 60));
    rig.message(&note_off(1, 60));
    // The note that sounds ends first.
    let end = rig.0.next_deadline().unwrap();
    rig.0.poll(end, |_, _| {});
    let holds = rig.0.next_deadline().is_some();
    rig.0.panic(|_, _| {});
    holds
}

/// The first press changes the value that is there.
#[test]
fn it_starts_from_the_value_that_it_changes() {
    let setup = "[[routes]]\ninputs = { in = \"desk\" }\nuse = \"test\"\nparams = { hold = \"cc\" }\nto = \"synth\"\n";
    let mut rig = Rig::new("start", setup, HOLD);
    assert!(holds(&mut rig));
    rig.message(&cc(1, 127));
    assert!(!holds(&mut rig));
    rig.message(&cc(1, 0));
    assert!(!holds(&mut rig));
    rig.message(&cc(1, 127));
    assert!(holds(&mut rig));
}

/// Two buttons for one parameter: each press changes it, whichever the button.
#[test]
fn a_flow_can_set_an_on_off_parameter() {
    let setup = "[[routes]]\ninputs = { in = \"desk\", a = \"cc\", b = \"cc_2\" }\nuse = \"test\"\nto = \"synth\"\n";
    let mut rig = Rig::new("flows", setup, HOLD);
    let mut expected = true;
    assert!(holds(&mut rig));
    for button in [1, 2, 2, 1, 2] {
        rig.message(&cc(button, 127));
        rig.message(&cc(button, 0));
        expected = !expected;
        assert_eq!(holds(&mut rig), expected);
    }
}

#[test]
fn mistakes() {
    let input = |line: &str| format!("{HARDWARE}\n[inputs.bad]\n{line}\n");
    for (i, (line, expected)) in [
        (
            "type = \"cc\"\nsource = \"desk\"\nchannel = 1\ncc = 7\ntoggle = true",
            "`toggle` is for on_off controls, but this one is unipolar",
        ),
        (
            "type = \"note\"\nsource = \"desk\"\nchannel = 1\nnote = 7\nas = \"unipolar\"\ntoggle = true",
            "`toggle` is for on_off controls, but this one is unipolar",
        ),
        (
            "type = \"switch\"\npin = \"GPIO6\"\ntoggle = 1",
            "`toggle` must be true or false",
        ),
        (
            "type = \"pitchbend\"\nsource = \"desk\"\nchannel = 1\ntoggle = true",
            "unknown key `toggle`",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let setup = TO_CC.replace("BUTTON", "cc");
        let errors = load(&format!("mistake_{i}"), &input(line), &setup, "").unwrap_err();
        assert!(errors[0].contains(expected), "{line}: {errors:?}");
    }
    for (i, (value, expected)) in [
        ("1", "must be true or false, or the name of a control"),
        ("\"knob\"", "expects on_off, but `knob` is unipolar"),
    ]
    .into_iter()
    .enumerate()
    {
        let setup = format!(
            "[[routes]]\ninputs = {{ in = \"desk\" }}\nuse = \"test\"\nparams = {{ hold = {value} }}\nto = \"synth\"\n"
        );
        let errors = load(&format!("value_{i}"), HARDWARE, &setup, HOLD).unwrap_err();
        assert!(errors[0].contains(expected), "{value}: {errors:?}");
    }
}
