//! Signals: the named places of a patch where flows arrive and from which
//! others leave.

use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::{PortId, Router};
use proptest::prelude::*;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
desk = { type = "midi", device = "b" }
one = { type = "cc", source = "desk", channel = 1, cc = 1 }
two = { type = "cc", source = "desk", channel = 1, cc = 2 }
go = { type = "cc", source = "desk", channel = 1, cc = 3, as = "on_off" }
first = { type = "cc", source = "desk", channel = 1, cc = 4, as = "on_off" }
second = { type = "cc", source = "desk", channel = 1, cc = 5, as = "on_off" }
wheel = { type = "cc", source = "desk", channel = 1, cc = 6, as = "selector" }
pan = { type = "cc", source = "desk", channel = 1, cc = 7, as = "bipolar" }
button = { type = "switch", pin = "GPIO5" }
[outputs]
synth = { type = "midi", device = "c" }
"#;
const TO_CC: &str = r#"{ node = "to_cc", cc = 74, channel = 1 }"#;
const ROUTE: &str = "use = \"test\"\nto = \"synth\"\n";
/// What the inputs of the patch are connected to.
const ALL: &str = "inputs = { keys = \"keys\", one = \"one\", two = \"two\", go = \"go\", wheel = \"wheel\", pan = \"pan\" }\n";
const INPUTS: &str = r#"
[inputs]
keys = { type = "midi", optional = true }
one = { type = "unipolar", optional = true }
two = { type = "unipolar", optional = true }
go = { type = "on_off", optional = true }
wheel = { type = "selector", positions = 3, optional = true }
pan = { type = "bipolar", optional = true }
[outputs]
out = "midi"
"#;

fn route() -> String {
    format!("[[routes]]\n{ROUTE}{ALL}")
}

fn flow(from: &str, through: &str, to: &str) -> String {
    let from = match from {
        "" => String::new(),
        from => format!("from = \"{from}\"\n"),
    };
    format!("[[flows]]\n{from}through = [{through}]\nto = \"{to}\"\n")
}

/// A patch with these signals and flows.
fn patch(signals: &str, flows: &[String]) -> String {
    format!("{INPUTS}[signals]\n{signals}\n{}", flows.concat())
}

/// `name` must be unique, because tests run in parallel. The warnings of the
/// inputs that the patch does not use are left out.
fn load(name: &str, setup: &str, patch: &str) -> Result<(Config, Vec<String>), Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("signals_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    let text = |problems: &[config::ConfigError]| -> Vec<String> {
        let texts = problems
            .iter()
            .map(|p| p.to_string().replace(&format!("{}/", dir.display()), ""));
        texts.filter(|text| !text.contains(": input `")).collect()
    };
    match config::load(&dir) {
        Ok(config) => {
            let warnings = text(&config.warnings);
            Ok((config, warnings))
        }
        Err(errors) => Err(text(&errors)),
    }
}

/// A router with a simulated clock, and what it has sent, with the time in ms.
struct Rig {
    router: Router,
    now: u64,
    sent: Vec<(u64, Message)>,
}

impl Rig {
    fn new(name: &str, setup: &str, patch: &str) -> Self {
        let (config, warnings) = load(name, setup, patch).unwrap();
        assert_eq!(warnings, [""; 0]);
        Self {
            router: Router::new(&config),
            now: 0,
            sent: Vec::new(),
        }
    }

    /// Wakes the router exactly when it asks for it.
    fn at(&mut self, ms: u64) -> &mut Self {
        while let Some(next) = self.router.next_deadline()
            && next <= Duration::from_millis(ms)
        {
            self.wake(next);
        }
        self.wake(Duration::from_millis(ms));
        self
    }

    fn wake(&mut self, time: Duration) {
        self.now = self.now.max(time.as_millis().try_into().unwrap());
        self.run(|router, send| router.poll(time, send));
    }

    fn run(&mut self, action: impl FnOnce(&mut Router, &mut dyn FnMut(PortId, &Message))) {
        let (now, sent) = (self.now, &mut self.sent);
        action(&mut self.router, &mut |_, message| {
            sent.push((now, message.clone()));
        });
    }

    fn message(&mut self, input: &str, message: &Message) -> &mut Self {
        let input = self.router.input(input).unwrap();
        self.run(|router, send| router.handle(input, message, send));
        self
    }

    fn cc(&mut self, number: u8, value: u8) -> &mut Self {
        self.message("desk", &cc(number, value))
    }

    fn press(&mut self, note: u8) -> &mut Self {
        self.message("keys", &on(note))
    }

    fn release(&mut self, note: u8) -> &mut Self {
        self.message("keys", &off(note))
    }

    fn unplug(&mut self, input: &str) -> &mut Self {
        let input = self.router.input(input).unwrap();
        self.run(|router, send| router.unplug(input, send));
        self
    }

    fn sent(&mut self) -> Vec<Message> {
        self.sent.drain(..).map(|(_, message)| message).collect()
    }

    /// The values of CC 74 since the last call.
    fn values(&mut self) -> Vec<u8> {
        self.timed().into_iter().map(|(_, value)| value).collect()
    }

    fn timed(&mut self) -> Vec<(u64, u8)> {
        let sent = self.sent.drain(..);
        sent.filter_map(|(at, message)| match message {
            Message::ControlChange {
                number: 74, value, ..
            } => Some((at, value)),
            _ => None,
        })
        .collect()
    }
}

fn cc(number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel: 1,
        number,
        value,
    }
}

fn on(note: u8) -> Message {
    Message::NoteOn {
        channel: 1,
        note,
        velocity: 100,
    }
}

fn off(note: u8) -> Message {
    Message::NoteOff {
        channel: 1,
        note,
        velocity: 0,
    }
}

#[test]
fn a_signal_goes_from_a_flow_to_others() {
    let half = r#"{ node = "range", out = [0, 0.5] }"#;
    let flows = [
        // The order of the flows does not matter.
        flow("middle", TO_CC, "out"),
        flow("one", half, "middle"),
    ];
    let mut rig = Rig::new("simple", &route(), &patch("middle = \"unipolar\"", &flows));
    assert_eq!(rig.cc(1, 127).values(), [64]);
    // Nothing new.
    assert_eq!(rig.cc(1, 127).values(), []);
    assert_eq!(rig.cc(1, 0).values(), [0]);
}

#[test]
fn a_calculation_reads_signals_and_inputs() {
    let flows = [
        flow("one", r#"{ node = "range", out = [0, 0.5] }"#, "a"),
        flow("two", r#"{ node = "range", out = [0, 0.25] }"#, "b"),
        flow(
            "pan",
            &format!(r#"{{ node = "abs" }}, {{ node = "sum", with = ["a", "b"] }}, {TO_CC}"#),
            "out",
        ),
    ];
    let signals = "a = \"unipolar\"\nb = \"unipolar\"";
    let mut rig = Rig::new("sum", &route(), &patch(signals, &flows));
    // What is not known yet is left out.
    assert_eq!(rig.cc(1, 127).values(), [64]);
    assert_eq!(rig.cc(2, 127).values(), [95]);
    assert_eq!(rig.cc(7, 0).values(), [127]);
    assert_eq!(rig.cc(7, 64).values(), [95]);
    assert_eq!(rig.cc(1, 0).values(), [32]);
}

/// One control that moves several signals gives one message.
#[test]
fn a_control_that_goes_two_ways_sends_once() {
    let flows = [
        flow(
            "one",
            &format!(r#"{{ node = "sum", with = ["a", "b"] }}, {TO_CC}"#),
            "out",
        ),
        flow("a", r#"{ node = "range", out = [0, 0.5] }"#, "b"),
        flow("one", r#"{ node = "range", out = [0, 0.5] }"#, "a"),
    ];
    let signals = "a = \"unipolar\"\nb = \"unipolar\"";
    let mut rig = Rig::new("once", &route(), &patch(signals, &flows));
    // x + x / 2 + x / 4, with x = 32 / 127.
    assert_eq!(rig.cc(1, 32).values(), [56]);
    assert_eq!(rig.cc(1, 0).values(), [0]);
}

#[test]
fn only_midi_limits_a_signal() {
    let flows = [
        flow("one", r#"{ node = "range", out = [0, 3] }"#, "big"),
        flow(
            "big",
            &format!(r#"{{ node = "range", out = [0, 0.25] }}, {TO_CC}"#),
            "out",
        ),
    ];
    let mut rig = Rig::new("limits", &route(), &patch("big = \"unipolar\"", &flows));
    // 3 × 0.25. The range is a straight line that goes on after 1.
    assert_eq!(rig.cc(1, 127).values(), [95]);
}

#[test]
fn the_last_flow_that_moves_a_signal_wins() {
    let flows = [
        flow("one", "", "level"),
        flow("two", "", "level"),
        flow("level", TO_CC, "out"),
    ];
    let mut rig = Rig::new("last", &route(), &patch("level = \"unipolar\"", &flows));
    assert_eq!(rig.cc(1, 10).cc(2, 20).cc(1, 30).values(), [10, 20, 30]);

    // The same with several controls on one input.
    let flows = [flow("one", "", "level"), flow("level", TO_CC, "out")];
    let setup = format!("[[routes]]\n{ROUTE}inputs = {{ one = [\"one\", \"two\"] }}\n");
    let mut rig = Rig::new("list", &setup, &patch("level = \"unipolar\"", &flows));
    assert_eq!(rig.cc(1, 10).cc(2, 20).cc(1, 30).values(), [10, 20, 30]);
}

#[test]
fn each_type_goes_through_a_signal() {
    let program = r#"{ node = "to_program", channel = 1 }"#;
    let flows = [
        flow("go", "", "gate"),
        flow(
            "gate",
            r#"{ node = "to_note", note = 60, channel = 1 }"#,
            "out",
        ),
        flow("wheel", "", "sound"),
        flow("sound", program, "out"),
        flow("pan", "", "bend"),
        flow("bend", r#"{ node = "to_pitchbend", channel = 1 }"#, "out"),
        // A number reads a switch as 0 or 1.
        flow("go", "", "level"),
        flow("level", TO_CC, "out"),
    ];
    let signals = "gate = \"on_off\"\nsound = { type = \"selector\", positions = 3 }\n\
                   bend = \"bipolar\"\nlevel = \"unipolar\"";
    let mut rig = Rig::new("types", &route(), &patch(signals, &flows));
    rig.cc(3, 127);
    assert_eq!(
        rig.sent(),
        [
            Message::NoteOn {
                channel: 1,
                note: 60,
                velocity: 100
            },
            cc(74, 127)
        ]
    );
    // A button that stays down gives nothing new.
    assert_eq!(rig.cc(3, 127).sent(), []);
    rig.cc(3, 0);
    assert!(matches!(
        rig.sent()[..],
        [
            Message::NoteOff { note: 60, .. },
            Message::ControlChange { value: 0, .. }
        ]
    ));
    let program = |number| Message::ProgramChange { channel: 1, number };
    assert_eq!(rig.cc(6, 127).cc(6, 0).sent(), [program(2), program(0)]);
    let bend = |value| Message::PitchBend { channel: 1, value };
    assert_eq!(rig.cc(7, 0).cc(7, 64).sent(), [bend(-8192), bend(0)]);
}

#[test]
fn a_signal_can_choose_a_bank() {
    let program =
        r#"{ node = "to_program", channel = 1, bank = { from = "sound", options = [0, 1, 130] } }"#;
    let flows = [flow("wheel", "", "sound"), flow("wheel", program, "out")];
    let signals = "sound = { type = \"selector\", positions = 3 }";
    let mut rig = Rig::new("bank", &route(), &patch(signals, &flows));
    let program = Message::ProgramChange {
        channel: 1,
        number: 2,
    };
    // Bank 130 is 1 × 128 + 2.
    assert_eq!(rig.cc(6, 127).sent(), [cc(0, 1), cc(32, 2), program]);
}

/// A knob, an envelope and an LFO.
fn filter() -> String {
    patch(
        "sweep = \"unipolar\"\nwobble = \"unipolar\"",
        &[
            flow(
                "keys",
                r#"{ node = "envelope", decay = "20ms", sustain = 0 }, { node = "range", out = [0, 0.4] }"#,
                "sweep",
            ),
            flow(
                "",
                r#"{ node = "lfo", period = "20ms", shape = "square" }, { node = "range", out = [-0.1, 0.1] }"#,
                "wobble",
            ),
            flow(
                "one",
                &format!(r#"{{ node = "sum", with = ["sweep", "wobble"] }}, {TO_CC}"#),
                "out",
            ),
        ],
    )
}

/// What moves at the same instant gives one message.
#[test]
fn motions_move_together() {
    let mut rig = Rig::new("motions", &route(), &filter());
    rig.at(0).sent.clear();
    // The square is up for 10 ms, down for 10 ms, and so on.
    rig.cc(1, 64).at(20);
    assert_eq!(rig.timed(), [(0, 77), (10, 51), (20, 77)]);
    // 64 + 0.4 × 127 at the top, with ±12.7.
    rig.press(60).at(50);
    let values = rig.timed();
    let times: Vec<u64> = values.iter().map(|(at, _)| *at).collect();
    assert_eq!(times, [20, 25, 30, 35, 40, 50], "{values:?}");
    assert_eq!(values[0], (20, 127));
    assert_eq!(
        values[2],
        (30, 77),
        "half of the decay, and the square is down"
    );
    assert_eq!(
        values[4],
        (40, 77),
        "the end of the decay, and the square is up"
    );
}

/// The value at rest of an envelope counts from the start.
#[test]
fn a_motion_at_rest_is_known() {
    let flows = [
        flow(
            "keys",
            r#"{ node = "envelope", attack = "10ms" }, { node = "range", out = [0.5, 1] }"#,
            "sweep",
        ),
        flow("sweep", r#"{ node = "range", out = [0, 0.5] }"#, "lower"),
        flow(
            "one",
            &format!(r#"{{ node = "sum", with = "lower" }}, {TO_CC}"#),
            "out",
        ),
    ];
    let signals = "sweep = \"unipolar\"\nlower = \"unipolar\"";
    let mut rig = Rig::new("rest", &route(), &patch(signals, &flows));
    assert_eq!(rig.at(100).sent(), []);
    assert_eq!(rig.cc(1, 0).values(), [32]);
    assert_eq!(rig.press(60).at(110).values(), [48, 64]);
}

/// A signal can also start an envelope, or set a parameter.
#[test]
fn a_signal_goes_everywhere_an_input_does() {
    let flows = [
        flow("go", "", "gate"),
        flow(
            "gate",
            &format!(r#"{{ node = "envelope", attack = "5ms" }}, {TO_CC}"#),
            "out",
        ),
        flow("gate", r#"{ node = "envelope", attack = "5ms" }"#, "sweep"),
        flow("sweep", r#"{ node = "range", out = [0, 0.5] }"#, "$level"),
        flow(
            "keys",
            r#"{ node = "velocity", out = ["$level", "$level"] }"#,
            "out",
        ),
    ];
    let text = patch("gate = \"on_off\"\nsweep = \"unipolar\"", &flows)
        + "[params]\nlevel = { type = \"unipolar\", default = 1 }\n";
    let velocity = |rig: &mut Rig| {
        rig.press(60).release(60);
        let sent = rig.sent();
        let Message::NoteOn { velocity, .. } = sent[0] else {
            panic!("{sent:?}");
        };
        velocity
    };
    let mut rig = Rig::new("everywhere", &route(), &text);
    // A parameter starts from its own value.
    assert_eq!(velocity(&mut rig), 127);
    assert_eq!(rig.cc(3, 127).at(20).values(), [127]);
    assert_eq!(velocity(&mut rig), 64);
    rig.cc(3, 0).at(40);
    assert_eq!(rig.values(), [0]);
}

/// Like a flow that sends, one that goes to a signal takes its new settings with
/// the next value.
#[test]
fn a_setting_moves_no_signal() {
    let flows = [
        flow("one", r#"{ node = "range", out = [0, "$depth"] }"#, "level"),
        flow("level", TO_CC, "out"),
    ];
    let text = patch("level = \"unipolar\"", &flows)
        + "[params]\ndepth = { type = \"unipolar\", default = 0.5 }\n";
    let setup = route() + "params = { depth = \"two\" }\n";
    let mut rig = Rig::new("setting", &setup, &text);
    assert_eq!(rig.cc(2, 127).cc(1, 127).values(), [127]);
    assert_eq!(rig.cc(2, 0).values(), []);
    assert_eq!(rig.cc(1, 126).values(), [0]);
}

#[test]
fn a_flow_without_source_is_ignored() {
    let flows = [
        flow("one", "", "a"),
        flow("a", "", "b"),
        flow("b", TO_CC, "out"),
        flow(
            "two",
            r#"{ node = "sum", with = "b" }, { node = "to_cc", cc = 75, channel = 1 }"#,
            "out",
        ),
    ];
    let text = patch("a = \"unipolar\"\nb = \"unipolar\"", &flows);
    let setup = format!("[[routes]]\n{ROUTE}inputs = {{ two = \"two\" }}\n");
    let mut rig = Rig::new("ignored", &setup, &text);
    assert_eq!(rig.cc(1, 10).cc(2, 20).sent(), [cc(75, 20)]);

    // Nothing is left.
    let text = patch("a = \"unipolar\"\nb = \"unipolar\"", &flows[..3]);
    let setup = format!("[[routes]]\n{ROUTE}");
    let errors = load("nothing", &setup, &text).unwrap_err();
    assert_eq!(
        errors,
        ["setup.toml:1: no flow of patch `test` is connected at both ends"]
    );
}

#[test]
fn a_switch_at_startup_gives_its_state() {
    let flows = [
        flow("go", r#"{ node = "range", out = [0, 0.5] }"#, "extra"),
        flow(
            "one",
            &format!(r#"{{ node = "sum", with = "extra" }}, {TO_CC}"#),
            "out",
        ),
    ];
    let setup = format!("[[routes]]\n{ROUTE}inputs = {{ go = \"button\", one = \"one\" }}\n");
    let mut rig = Rig::new("startup", &setup, &patch("extra = \"unipolar\"", &flows));
    let button = rig.router.input("button").unwrap();
    rig.router.init_switch(button, true);
    assert_eq!(rig.cc(1, 0).values(), [64]);
}

/// Two scenes with the same patch.
fn scenes() -> String {
    format!(
        "start = \"a\"\n[controls]\nscene = {{ a = \"first\", b = \"second\" }}\n\
         [[scenes.a.routes]]\n{ROUTE}{ALL}[[scenes.b.routes]]\n{ROUTE}{ALL}"
    )
}

#[test]
fn a_scene_keeps_its_signals_up_to_date() {
    let half = r#"{ node = "range", out = [0, 0.5] }"#;
    let flows = [
        flow("one", half, "a"),
        flow(
            "two",
            &format!(r#"{{ node = "sum", with = "a" }}, {TO_CC}"#),
            "out",
        ),
    ];
    let mut rig = Rig::new("scenes", &scenes(), &patch("a = \"unipolar\"", &flows));
    assert_eq!(rig.cc(1, 127).values(), [64]);
    // Nothing is sent when the scene changes.
    assert_eq!(rig.cc(5, 127).values(), []);
    assert_eq!(rig.cc(2, 32).values(), [96]);
}

#[test]
fn motions_stop_with_their_scene() {
    let mut rig = Rig::new("stop", &scenes(), &filter());
    rig.cc(1, 64).press(60).at(5);
    rig.sent.clear();
    // The envelope and the LFO of the first scene go to rest together, then the
    // LFO of the second one begins.
    rig.cc(5, 127).at(12);
    assert_eq!(rig.timed(), [(5, 51), (5, 77)]);
    // A panic does the same.
    rig.press(60).at(17);
    rig.sent.clear();
    rig.run(|router, send| router.panic(send));
    assert_eq!(rig.timed(), [(17, 51)]);
    // The LFO then begins again, unless MidiWeaver stops.
    assert_eq!(rig.at(18).timed(), [(17, 77)]);
    rig.press(60).at(19);
    rig.sent.clear();
    rig.run(|router, send| router.stop(send));
    assert_eq!(rig.at(100).timed(), [(19, 51)]);
}

/// What a button holds through a signal is released with it.
#[test]
fn unplugging_releases_through_signals() {
    let flows = [
        flow("go", "", "gate"),
        flow("gate", "", "copy"),
        flow(
            "copy",
            r#"{ node = "to_note", note = 60, channel = 1 }"#,
            "out",
        ),
        flow("pan", "", "bend"),
        flow("bend", r#"{ node = "to_pitchbend", channel = 1 }"#, "out"),
    ];
    let signals = "gate = \"on_off\"\ncopy = \"on_off\"\nbend = \"bipolar\"";
    let mut rig = Rig::new("unplug", &route(), &patch(signals, &flows));
    rig.cc(3, 127).cc(7, 0);
    rig.sent.clear();
    let sent = rig.unplug("desk").sent();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(
        sent.iter()
            .any(|m| matches!(m, Message::NoteOff { note: 60, .. }))
    );
    assert!(
        sent.iter()
            .any(|m| matches!(m, Message::PitchBend { value: 0, .. }))
    );
    assert_eq!(rig.unplug("desk").sent(), []);
    // Both come back.
    assert_eq!(rig.cc(3, 127).cc(7, 0).sent().len(), 2);
}

#[test]
fn mistakes() {
    let to_out = flow("a", TO_CC, "out");
    let to_a = flow("one", "", "a");
    let unipolar = "a = \"unipolar\"";
    let cases = [
        (
            unipolar,
            vec![to_out.clone()],
            "patches/test.toml:12: no flow goes to signal `a`",
        ),
        (
            "a = \"unipolar\"\nb = \"unipolar\"",
            vec![flow("b", "", "a"), flow("a", "", "b"), to_out.clone()],
            "patches/test.toml:17: signal `a` depends on itself",
        ),
        (
            unipolar,
            vec![
                flow("one", r#"{ node = "sum", with = "a" }"#, "a"),
                to_out.clone(),
            ],
            "patches/test.toml:16: signal `a` depends on itself",
        ),
        (
            "one = \"unipolar\"",
            vec![flow("two", "", "one"), flow("one", TO_CC, "out")],
            "patches/test.toml:12: signal `one`: an input already has this name",
        ),
        (
            "out = \"unipolar\"",
            vec![flow("two", "", "out")],
            "patches/test.toml:12: signal `out`: an output already has this name",
        ),
        (
            "a = \"midi\"",
            vec![to_a.clone(), flow("a", "", "out")],
            "patches/test.toml:16: signal `a` expects MIDI but receives unipolar 0..1: add a node such as `to_cc` or `to_note`",
        ),
        (
            "a = \"midi\"",
            vec![
                flow("keys", "", "a"),
                flow(
                    "one",
                    &format!(r#"{{ node = "sum", with = "a" }}, {TO_CC}"#),
                    "out",
                ),
            ],
            "patches/test.toml:19: node `sum`: `with`: signal `a` is midi (expected unipolar, bipolar or on_off)",
        ),
        (
            "a = \"midi\"\nb = \"midi\"",
            vec![
                flow("keys", "", "a"),
                flow("a", "", "b"),
                flow("b", "", "a"),
                flow("a", "", "out"),
            ],
            "patches/test.toml:17: signal `a` depends on itself",
        ),
        (
            "a = { type = \"unipolar\", optional = true }",
            vec![to_a.clone(), to_out.clone()],
            "patches/test.toml:12: signal `a`: unknown key `optional`",
        ),
        (
            "a = \"selector\"",
            vec![flow("wheel", "", "a"), to_out.clone()],
            "patches/test.toml:12: signal `a`: missing key `positions`",
        ),
        (
            "a = { type = \"selector\", positions = 4 }",
            vec![
                flow("wheel", "", "a"),
                flow("a", r#"{ node = "to_program", channel = 1 }"#, "out"),
            ],
            "patches/test.toml:16: signal `a` has 4 positions, but input `wheel` has 3 positions",
        ),
        (
            unipolar,
            vec![flow("pan", "", "a"), to_out.clone()],
            "patches/test.toml:16: signal `a` expects on/off or unipolar 0..1 but receives bipolar -1..1",
        ),
        (
            unipolar,
            vec![flow("one", "", "b"), to_a.clone(), to_out.clone()],
            "patches/test.toml:16: unknown output or signal `b`",
        ),
        (
            unipolar,
            vec![to_a.clone(), to_out.clone(), flow("b", TO_CC, "out")],
            "patches/test.toml:22: unknown input or signal `b`",
        ),
        (
            unipolar,
            vec![
                flow("one", r#"{ node = "delay", time = "1ms" }"#, "a"),
                to_out,
            ],
            "patches/test.toml:15: node `delay` cannot be used in a flow that goes to a signal, unless this is `midi`",
        ),
    ];
    for (i, (signals, flows, expected)) in cases.into_iter().enumerate() {
        let errors = load(&format!("mistake_{i}"), &route(), &patch(signals, &flows));
        assert_eq!(errors.expect_err(expected), [expected]);
    }
}

/// A parameter and a signal can also depend on each other.
#[test]
fn a_loop_can_go_through_a_parameter() {
    let flows = [
        flow("one", r#"{ node = "range", out = [0, "$depth"] }"#, "a"),
        flow("a", "", "$depth"),
        flow("a", TO_CC, "out"),
    ];
    let text = patch("a = \"unipolar\"", &flows)
        + "[params]\ndepth = { type = \"unipolar\", default = 1 }\n";
    let errors = load("loop", &route(), &text).unwrap_err();
    assert_eq!(
        errors,
        ["patches/test.toml:16: signal `a` depends on itself"]
    );
}

#[test]
fn a_signal_that_nothing_reads_is_reported() {
    let flows = [flow("one", "", "a"), flow("one", TO_CC, "out")];
    let (_, warnings) = load("unread", &route(), &patch("a = \"unipolar\"", &flows)).unwrap();
    assert_eq!(
        warnings,
        ["patches/test.toml:12: signal `a` is not read by any flow"]
    );
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Turn(u8, u8),
    Unplug,
    Panic,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        6 => (1..=2u8, 0..=127u8).prop_map(|(number, value)| Op::Turn(number, value)),
        8 => (3..=5u8, proptest::sample::select(&[0, 127][..]))
            .prop_map(|(number, value)| Op::Turn(number, value)),
        1 => Just(Op::Unplug),
        1 => Just(Op::Panic),
    ]
}

/// The same calculation, a held note and a pedal, directly or through signals.
fn both_ways() -> [String; 2] {
    let note = r#"{ node = "to_note", note = 60, channel = 1 }"#;
    let pedal = r#"{ node = "to_cc", cc = 64, channel = 1 }"#;
    let sum = |with: &str| {
        format!(
            r#"{{ node = "range", out = [0, 0.5] }}, {{ node = "sum", with = "{with}" }}, {TO_CC}"#
        )
    };
    let direct = [
        flow("one", &sum("two"), "out"),
        flow("go", note, "out"),
        flow("go", pedal, "out"),
    ];
    let through = [
        flow("a", &sum("b"), "out"),
        flow("d", note, "out"),
        flow("c", pedal, "out"),
        flow("c", "", "d"),
        flow("two", "", "b"),
        flow("one", "", "a"),
        flow("go", "", "c"),
    ];
    let signals = "a = \"unipolar\"\nb = \"unipolar\"\nc = \"on_off\"\nd = \"on_off\"";
    [
        format!("{INPUTS}{}", direct.concat()),
        patch(signals, &through),
    ]
}

/// Reads a patch once for each test.
fn config(name: &str, patch: &str) -> Config {
    load(name, &scenes(), patch).unwrap().0
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, ..ProptestConfig::default() })]

    /// A signal changes nothing to what a patch sends, with two scenes.
    #[test]
    fn signals_are_transparent(ops in proptest::collection::vec(op(), 0..60)) {
        static CONFIGS: std::sync::OnceLock<[Config; 2]> = std::sync::OnceLock::new();
        let configs = CONFIGS.get_or_init(|| {
            let [direct, through] = both_ways();
            [config("direct", &direct), config("through", &through)]
        });
        let mut rigs = configs.each_ref().map(|config| Rig {
            router: Router::new(config),
            now: 0,
            sent: Vec::new(),
        });
        for op in ops {
            let [direct, through] = rigs.each_mut().map(|rig| {
                match op {
                    Op::Turn(number, value) => _ = rig.cc(number, value),
                    Op::Unplug => _ = rig.unplug("desk"),
                    Op::Panic => rig.run(|router, send| router.panic(send)),
                }
                let mut sent = rig.sent();
                // The releases of an unplugged device have no order.
                sent.sort_by_key(|message| format!("{message:?}"));
                sent
            });
            prop_assert_eq!(direct, through, "after {:?}", op);
        }
    }
}
