//! `to_on_off`, `to_selector` and `steps`: nodes that divide a travel, or count
//! the presses.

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
pan = { type = "cc", source = "desk", channel = 1, cc = 2, as = "bipolar" }
button = { type = "cc", source = "desk", channel = 1, cc = 3, as = "on_off" }
choice = { type = "cc", source = "desk", channel = 1, cc = 4, as = "selector" }
limit = { type = "cc", source = "desk", channel = 1, cc = 5 }
scene = { type = "program", source = "desk", channel = 1 }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0, deadband = 4 }
switch = { type = "switch", pin = "GPIO5", debounce_ms = 0 }
[outputs]
synth = { type = "midi", device = "b" }
"#;
const TO_CC: &str = r#"{ node = "to_cc", cc = 80, channel = 1 }"#;
const TO_PROGRAM: &str = r#"{ node = "to_program", channel = 1 }"#;
const NEXT: &str = r#"{ node = "to_selector", positions = 3, mode = "next" }"#;

fn route(from: &str) -> String {
    format!("[[routes]]\nuse = \"test\"\nfrom = \"{from}\"\nto = \"synth\"\n")
}

/// A patch with one flow.
fn patch(kind: &str, through: &[&str]) -> String {
    let through = through.join(", ");
    format!(
        "[inputs]\nin = \"{kind}\"\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{through}]\nto = \"out\"\n"
    )
}

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, hardware: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("choices_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).map_err(|errors| errors.into_iter().map(|error| error.reason).collect())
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

    /// What a press of the button sends. The release must send nothing.
    fn press(&mut self) -> Vec<Message> {
        let sent = self.cc(3, 127);
        assert_eq!(self.cc(3, 0), []);
        sent
    }

    fn pot(&mut self, raw: u16) -> Vec<Message> {
        let input = self.0.input("pot").unwrap();
        let mut sent = Vec::new();
        self.0
            .adc(input, raw, |_, message| sent.push(message.clone()));
        sent
    }

    fn switch(&mut self, closed: bool) -> Vec<Message> {
        let input = self.0.input("switch").unwrap();
        let mut sent = Vec::new();
        self.0.switch(input, closed, Duration::ZERO, |_, message| {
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

const fn program(number: u8) -> Message {
    Message::ProgramChange { channel: 1, number }
}

#[test]
fn a_threshold_has_a_margin() {
    let through = [r#"{ node = "to_on_off" }"#, TO_CC];
    let mut rig = Rig::new("margin", &route("knob"), &patch("unipolar", &through));
    assert_eq!(rig.cc(1, 50), [cc(80, 0)]);
    // 0.504: not far enough.
    assert_eq!(rig.cc(1, 64), []);
    assert_eq!(rig.cc(1, 67), [cc(80, 127)]);
    assert_eq!(rig.cc(1, 62), []);
    assert_eq!(rig.cc(1, 60), [cc(80, 0)]);
    // Both ends stay within reach.
    let wide = [
        r#"{ node = "to_on_off", threshold = 1, margin = 0.2 }"#,
        TO_CC,
    ];
    let mut rig = Rig::new("end", &route("knob"), &patch("unipolar", &wide));
    rig.cc(1, 0);
    assert_eq!(rig.cc(1, 126), []);
    assert_eq!(rig.cc(1, 127), [cc(80, 127)]);
}

#[test]
fn a_threshold_can_be_below_the_centre() {
    let through = [r#"{ node = "to_on_off", threshold = -0.5 }"#, TO_CC];
    let mut rig = Rig::new("below", &route("pan"), &patch("bipolar", &through));
    assert_eq!(rig.cc(2, 0), [cc(80, 0)]);
    assert_eq!(rig.cc(2, 64), [cc(80, 127)]);
}

#[test]
fn a_threshold_makes_and_ends_a_note() {
    let note = r#"{ node = "to_note", note = 60, channel = 1, velocity = 1 }"#;
    let through = [r#"{ node = "to_on_off", threshold = 0.9 }"#, note];
    let mut rig = Rig::new("note", &route("knob"), &patch("unipolar", &through));
    assert_eq!(rig.cc(1, 100), []);
    let [on] = &rig.cc(1, 127)[..] else { panic!() };
    assert!(matches!(on, Message::NoteOn { note: 60, .. }));
    let [off] = &rig.cc(1, 0)[..] else { panic!() };
    assert!(matches!(off, Message::NoteOff { note: 60, .. }));
}

#[test]
fn a_threshold_can_follow_a_knob() {
    let through = [
        r#"{ node = "to_on_off", threshold = "$limit", margin = 0 }"#,
        TO_CC,
    ];
    let patch = format!(
        "{}[params]\nlimit = {{ type = \"unipolar\", default = 0.5 }}\n",
        patch("unipolar", &through)
    );
    let setup = format!("{}params = {{ limit = \"limit\" }}\n", route("knob"));
    let mut rig = Rig::new("limit", &setup, &patch);
    assert_eq!(rig.cc(1, 50), [cc(80, 0)]);
    assert_eq!(rig.cc(5, 10), []);
    assert_eq!(rig.cc(1, 51), [cc(80, 127)]);
}

#[test]
fn the_travel_is_divided_into_positions() {
    let through = [r#"{ node = "to_selector", positions = 4 }"#, TO_PROGRAM];
    let mut rig = Rig::new("positions", &route("knob"), &patch("unipolar", &through));
    for (value, expected) in [
        (0, Some(0)),
        (31, None),
        (32, Some(1)),
        (64, Some(2)),
        (96, Some(3)),
        (127, None),
        (0, Some(0)),
    ] {
        let expected: Vec<Message> = expected.map(program).into_iter().collect();
        assert_eq!(rig.cc(1, value), expected, "{value}");
    }
    let mut rig = Rig::new("bipolar", &route("pan"), &patch("bipolar", &through));
    assert_eq!(rig.cc(2, 0), [program(0)]);
    assert_eq!(rig.cc(2, 64), [program(2)]);
    assert_eq!(rig.cc(2, 127), [program(3)]);
}

#[test]
fn all_the_programs_are_within_reach() {
    let through = [
        r#"{ node = "from_cc", cc = 9 }"#,
        r#"{ node = "to_selector", positions = 128 }"#,
        TO_PROGRAM,
    ];
    let mut rig = Rig::new("all", &route("desk"), &patch("midi", &through));
    for value in 0..128 {
        assert_eq!(rig.cc(9, value), [program(value)]);
    }
}

#[test]
fn each_press_goes_to_the_next_position() {
    let mut rig = Rig::new(
        "next",
        &route("button"),
        &patch("on_off", &[NEXT, TO_PROGRAM]),
    );
    for expected in [0, 1, 2, 0, 1] {
        assert_eq!(rig.press(), [program(expected)]);
    }
}

#[test]
fn the_next_position_follows_the_one_in_use() {
    let text = format!(
        "[inputs]\nin = \"on_off\"\nother = {{ type = \"selector\", positions = 4 }}\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{NEXT}, {TO_PROGRAM}]\nto = \"out\"\n[[flows]]\nfrom = \"other\"\nthrough = [{TO_PROGRAM}]\nto = \"out\"\n"
    );
    let setup = "[[send]]\nto = \"synth\"\nchannel = 1\nprogram = 1\n[[routes]]\nuse = \"test\"\ninputs = { in = \"button\", other = \"choice\" }\nto = \"synth\"\n";
    let mut rig = Rig::new("in_use", setup, &text);
    let synth = rig.0.output("synth").unwrap();
    rig.0.connected(synth, |_, _| ());
    assert_eq!(rig.press(), [program(2)]);
    // Another control chooses a program.
    assert_eq!(rig.cc(4, 0), [program(0)]);
    assert_eq!(rig.press(), [program(1)]);
    // This one is not among the positions: it goes on from its own.
    assert_eq!(rig.cc(4, 127), [program(3)]);
    assert_eq!(rig.press(), [program(2)]);
}

/// A flow that sets a parameter, and another that uses it.
fn octaves(start: u8) -> String {
    format!(
        "[inputs]\nin = \"on_off\"\nkeys = \"midi\"\n[outputs]\nout = \"midi\"\n[params]\nshift = {{ type = \"selector\", options = [0, 12, 24], default = {start} }}\n[[flows]]\nfrom = \"in\"\nthrough = [{NEXT}]\nto = \"$shift\"\n[[flows]]\nfrom = \"keys\"\nthrough = [{{ node = \"filter\", type = \"note\" }}, {{ node = \"transpose\", semitones = \"$shift\" }}]\nto = \"out\"\n"
    )
}

fn octave_route(button: &str) -> String {
    format!(
        "[[routes]]\nuse = \"test\"\ninputs = {{ in = \"{button}\", keys = \"desk\" }}\nto = \"synth\"\n"
    )
}

impl Rig {
    /// How far a note is moved.
    fn shift(&mut self) -> u8 {
        let sent = self.message(&Message::NoteOn {
            channel: 1,
            note: 60,
            velocity: 1,
        });
        self.message(&Message::NoteOff {
            channel: 1,
            note: 60,
            velocity: 0,
        });
        let [Message::NoteOn { note, .. }] = sent[..] else {
            panic!("{sent:?}")
        };
        note - 60
    }
}

#[test]
fn a_parameter_goes_on_from_its_value() {
    let mut rig = Rig::new("param", &octave_route("button"), &octaves(1));
    assert_eq!(rig.shift(), 12);
    rig.press();
    assert_eq!(rig.shift(), 24);
    rig.press();
    assert_eq!(rig.shift(), 0);
}

/// A latching switch that is closed when the box starts.
#[test]
fn a_switch_closed_at_startup_is_not_a_press() {
    let mut rig = Rig::new("closed", &octave_route("switch"), &octaves(1));
    let switch = rig.0.input("switch").unwrap();
    rig.0.init_switch(switch, true);
    assert_eq!(rig.shift(), 12);
    rig.switch(false);
    assert_eq!(rig.shift(), 12);
    rig.switch(true);
    assert_eq!(rig.shift(), 24);

    let mut rig = Rig::new(
        "closed_out",
        &route("switch"),
        &patch("on_off", &[NEXT, TO_PROGRAM]),
    );
    let switch = rig.0.input("switch").unwrap();
    rig.0.init_switch(switch, true);
    assert_eq!(rig.switch(false), []);
    assert_eq!(rig.switch(true), [program(0)]);
}

#[test]
fn a_press_only_counts_in_its_scene() {
    let indent = |text: &str| text.replace("[[routes]]", "[[scenes.a.routes]]");
    let setup = format!(
        "start = \"a\"\n{}[scenes.b]\nroutes = [{{ use = \"to_cc\", from = \"button\", to = \"synth\", params = {{ cc = 90, channel = 1 }} }}]\n[controls.scene]\nfrom = \"scene\"\nscenes = [\"a\", \"b\"]\n",
        indent(&route("button"))
    );
    let mut rig = Rig::new("scene", &setup, &patch("on_off", &[NEXT, TO_PROGRAM]));
    assert_eq!(rig.press(), [program(0)]);
    rig.message(&program(1));
    assert_eq!(rig.cc(3, 127), [cc(90, 127)]);
    assert_eq!(rig.cc(3, 0), [cc(90, 0)]);
    rig.message(&program(0));
    assert_eq!(rig.press(), [program(1)]);
}

/// The bank is another input: the program is sent again when it changes, and the
/// position stays.
#[test]
fn a_bank_can_move_without_a_press() {
    let text = format!(
        "[inputs]\nin = \"on_off\"\nbank = {{ type = \"selector\", positions = 2 }}\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{NEXT}, {{ node = \"to_program\", channel = 1, bank = {{ from = \"bank\", options = [0, 1] }} }}]\nto = \"out\"\n"
    );
    let setup = "[[routes]]\nuse = \"test\"\ninputs = { in = \"button\", bank = \"choice\" }\nto = \"synth\"\n";
    let mut rig = Rig::new("bank", setup, &text);
    assert_eq!(rig.press(), [program(0)]);
    assert_eq!(rig.cc(4, 127), [cc(0, 0), cc(32, 1), program(0)]);
    assert_eq!(rig.press(), [cc(0, 0), cc(32, 1), program(1)]);
    assert_eq!(rig.cc(4, 0), [cc(0, 0), cc(32, 0), program(1)]);
}

#[test]
fn a_key_can_choose_the_next_position() {
    let through = [
        r#"{ node = "from_cc", cc = 3 }"#,
        r#"{ node = "to_on_off" }"#,
        NEXT,
        r#"{ node = "map", in = [0, 1, 2], out = [0.1, 0.5, 1], as = "unipolar" }"#,
        TO_CC,
    ];
    let mut rig = Rig::new("map", &route("desk"), &patch("midi", &through));
    assert_eq!(rig.press(), [cc(80, 13)]);
    assert_eq!(rig.press(), [cc(80, 64)]);
    assert_eq!(rig.press(), [cc(80, 127)]);
}

#[test]
fn a_new_configuration_keeps_the_position() {
    for (name, setup, text) in [
        (
            "program",
            route("button"),
            patch("on_off", &[NEXT, TO_PROGRAM]),
        ),
        ("param", octave_route("button"), octaves(0)),
    ] {
        let config = load(&format!("reload_{name}"), HARDWARE, &setup, &text).unwrap();
        let mut rig = Rig(Router::new(&config));
        rig.press();
        rig.press();
        let mut new = Router::new(&config);
        rig.0.replace(&mut new, |_, _| ());
        let mut rig = Rig(new);
        if name == "param" {
            assert_eq!(rig.shift(), 24);
            rig.press();
            assert_eq!(rig.shift(), 0);
        } else {
            assert_eq!(rig.press(), [program(2)]);
        }
    }
}

#[test]
fn a_value_moves_by_steps() {
    let through = [r#"{ node = "steps", count = 5 }"#, TO_CC];
    let mut rig = Rig::new("steps", &route("knob"), &patch("unipolar", &through));
    for (value, expected) in [
        (0, Some(0)),
        (25, None),
        (26, Some(32)),
        (64, Some(64)),
        (80, Some(95)),
        (127, Some(127)),
    ] {
        let expected: Vec<Message> = expected.map(|value| cc(80, value)).into_iter().collect();
        assert_eq!(rig.cc(1, value), expected, "{value}");
    }
    // An odd count keeps the centre.
    let through = [r#"{ node = "steps", count = 3 }"#, TO_CC];
    let mut rig = Rig::new("steps_pan", &route("pan"), &patch("bipolar", &through));
    assert_eq!(rig.cc(2, 0), [cc(80, 0)]);
    assert_eq!(rig.cc(2, 60), [cc(80, 64)]);
    assert_eq!(rig.cc(2, 127), [cc(80, 127)]);
}

#[test]
fn the_noise_of_a_potentiometer_crosses_no_border() {
    let through = [r#"{ node = "steps", count = 2 }"#, TO_CC];
    let mut rig = Rig::new("noise", &route("pot"), &patch("unipolar", &through));
    assert_eq!(rig.pot(510), [cc(80, 0)]);
    for raw in [512, 510, 513, 511] {
        assert_eq!(rig.pot(raw), []);
    }
    assert_eq!(rig.pot(514), [cc(80, 127)]);
    assert_eq!(rig.pot(511), []);
}

#[test]
fn a_control_can_have_them() {
    for (name, node, kind, last, sent) in [
        (
            "on_off",
            r#"{ node = "to_on_off" }"#,
            "on_off",
            TO_CC,
            cc(80, 127),
        ),
        (
            "steps",
            r#"{ node = "steps", count = 2 }"#,
            "unipolar",
            TO_CC,
            cc(80, 127),
        ),
    ] {
        let line = "cc = 1 }";
        let hardware = HARDWARE.replace(line, &format!("cc = 1, through = [{node}] }}"));
        let config = load(
            &format!("control_{name}"),
            &hardware,
            &route("knob"),
            &patch(kind, &[last]),
        );
        let mut rig = Rig(Router::new(&config.unwrap()));
        rig.cc(1, 0);
        assert_eq!(rig.cc(1, 30), []);
        assert_eq!(rig.cc(1, 127), [sent]);
    }
    let node = r#"{ node = "to_selector", positions = 3 }"#;
    let hardware = HARDWARE.replace("cc = 1 }", &format!("cc = 1, through = [{node}] }}"));
    let text = format!(
        "[inputs]\nin = {{ type = \"selector\", positions = 3 }}\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{TO_PROGRAM}]\nto = \"out\"\n"
    );
    let config = load("control_selector", &hardware, &route("knob"), &text);
    let mut rig = Rig(Router::new(&config.unwrap()));
    assert_eq!(rig.cc(1, 127), [program(2)]);
    assert_eq!(rig.cc(1, 64), [program(1)]);
}

#[test]
fn what_cannot_work_is_refused() {
    let cases = [
        (
            "unipolar",
            "to_on_off\", threshold = 64",
            "node `to_on_off`: `threshold` must be a number from -1 to 1",
        ),
        (
            "unipolar",
            "to_on_off\", margin = -1",
            "node `to_on_off`: `margin` must be a number from 0 to 1",
        ),
        (
            "on_off",
            "to_on_off\"",
            "node `to_on_off` expects unipolar 0..1 or bipolar -1..1 but receives on/off",
        ),
        (
            "unipolar",
            "to_selector\"",
            "node `to_selector`: missing key `positions`",
        ),
        (
            "unipolar",
            "to_selector\", positions = 1",
            "node `to_selector`: `positions` must be an integer from 2 to 128",
        ),
        (
            "unipolar",
            "to_selector\", positions = 2, mode = \"last\"",
            "node `to_selector`: `mode` must be value or next",
        ),
        (
            "unipolar",
            "to_selector\", positions = 2, mode = \"next\"",
            "node `to_selector` expects on/off but receives unipolar 0..1",
        ),
        (
            "on_off",
            "to_selector\", positions = 2",
            "node `to_selector` expects unipolar 0..1 or bipolar -1..1 but receives on/off",
        ),
        (
            "unipolar",
            "steps\", count = 129",
            "node `steps`: `count` must be an integer from 2 to 128",
        ),
    ];
    for (i, (kind, node, expected)) in cases.into_iter().enumerate() {
        let node = format!("{{ node = \"{node} }}");
        let text = patch(kind, &[&node, TO_CC]);
        let errors = load(&format!("error_{i}"), HARDWARE, &route("knob"), &text).unwrap_err();
        assert_eq!(errors[0], expected);
    }
    let hardware = HARDWARE.replace(
        "as = \"on_off\" }",
        &format!("as = \"on_off\", through = [{NEXT}] }}"),
    );
    let errors = load(
        "error_control",
        &hardware,
        &route("knob"),
        &patch("unipolar", &[TO_CC]),
    );
    assert_eq!(
        errors.unwrap_err()[0],
        "input `button`: node `to_selector`: `mode` cannot be next here: put the node in a patch"
    );
    // More positions than the parameter has.
    let text = octaves(0).replace("positions = 3", "positions = 4");
    let errors = load("error_count", HARDWARE, &octave_route("button"), &text).unwrap_err();
    assert_eq!(
        errors[0],
        "parameter `shift` has 3 options, from 0 to 2, but it receives the position 3"
    );
}
