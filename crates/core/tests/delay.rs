//! `delay` and `to_duration`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::Router;
use proptest::prelude::*;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
desk = { type = "midi", device = "b" }
knob = { type = "cc", source = "desk", channel = 1, cc = 1 }
other = { type = "cc", source = "desk", channel = 1, cc = 2 }
go = { type = "cc", source = "desk", channel = 1, cc = 3, as = "on_off" }
back = { type = "cc", source = "desk", channel = 1, cc = 4, as = "on_off" }
enc = { type = "cc", source = "desk", channel = 1, cc = 20, right = 1, left = 127 }
button = { type = "switch", pin = "GPIO5", debounce_ms = 5 }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0 }
[outputs]
synth = { type = "midi", device = "c" }
"#;

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("delay_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

/// A patch with one input, `in`, and one flow. `$time` is 100 ms.
fn patch(kind: &str, through: &str) -> String {
    format!(
        r#"
[inputs]
in = "{kind}"
time = {{ type = "unipolar", optional = true }}
[outputs]
out = "midi"
[params]
time = {{ type = "duration", default = "100ms" }}
[[flows]]
from = "time"
through = [{{ node = "to_duration", out = ["1s", "10ms"] }}]
to = "$time"
[[flows]]
from = "in"
through = [{through}]
to = "out"
"#
    )
}

const DELAY: &str = r#"{ node = "delay", time = "$time" }"#;

fn route(scene: &str, inputs: &str) -> String {
    let header = if scene.is_empty() {
        "routes".into()
    } else {
        format!("scenes.{scene}.routes")
    };
    format!("[[{header}]]\nuse = \"test\"\ninputs = {{ {inputs} }}\nto = \"synth\"\n")
}

/// A router with a simulated clock, and what it has sent, with the time in ms.
struct Rig {
    router: Router,
    now: Duration,
    sent: Vec<(u128, Message)>,
}

impl Rig {
    fn new(name: &str, setup: &str, patch: &str) -> Self {
        Self {
            router: Router::new(&load(name, setup, patch).unwrap()),
            now: Duration::ZERO,
            sent: Vec::new(),
        }
    }

    fn at(&mut self, ms: u64) -> &mut Self {
        let end = Duration::from_millis(ms);
        while let Some(now) = self.router.next_deadline().filter(|now| *now <= end) {
            let sent = &mut self.sent;
            self.router.poll(now, |_, message| {
                sent.push((now.as_millis(), message.clone()))
            });
        }
        self.now = end;
        self.router
            .poll(end, |_, message| panic!("{message:?} is late"));
        self
    }

    fn message(&mut self, from: &str, message: &Message) -> &mut Self {
        let input = self.router.input(from).unwrap();
        let (now, sent) = (self.now.as_millis(), &mut self.sent);
        self.router.handle(input, message, |_, message| {
            sent.push((now, message.clone()))
        });
        self
    }

    fn on(&mut self, note: u8) -> &mut Self {
        self.message("keys", &on(note))
    }

    fn off(&mut self, note: u8) -> &mut Self {
        self.message("keys", &off(note))
    }

    fn turn(&mut self, number: u8, value: u8) -> &mut Self {
        self.message("desk", &cc(number, value))
    }

    /// What was sent since the last call, once nothing waits any more.
    fn take(&mut self) -> Vec<(u128, Message)> {
        while let Some(now) = self.router.next_deadline() {
            let sent = &mut self.sent;
            self.router.poll(now, |_, message| {
                sent.push((now.as_millis(), message.clone()))
            });
            self.now = now;
        }
        std::mem::take(&mut self.sent)
    }
}

const fn on(note: u8) -> Message {
    Message::NoteOn {
        channel: 1,
        note,
        velocity: 100,
    }
}

const fn off(note: u8) -> Message {
    Message::NoteOff {
        channel: 1,
        note,
        velocity: 0,
    }
}

const fn cc(number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel: 1,
        number,
        value,
    }
}

const fn bend(value: i16) -> Message {
    Message::PitchBend { channel: 1, value }
}

const KEYS: &str = "in = \"keys\"";
const LIVE: &str = "in = \"keys\", time = \"knob\"";

#[test]
fn everything_is_late_except_the_clock() {
    let mut rig = Rig::new("all", &route("", KEYS), &patch("midi", DELAY));
    rig.on(60).message("keys", &cc(7, 1));
    rig.message("keys", &Message::RealTime(RealTime::Clock));
    rig.at(50).off(60).message("keys", &bend(3));
    assert_eq!(
        rig.take(),
        [
            (0, Message::RealTime(RealTime::Clock)),
            (100, on(60)),
            (100, cc(7, 1)),
            (150, off(60)),
            (150, bend(3))
        ]
    );
}

#[test]
fn a_note_keeps_its_length_when_the_time_changes() {
    let mut rig = Rig::new("length", &route("", LIVE), &patch("midi", DELAY));
    // The knob gives 1 s at the bottom and 10 ms at the top.
    rig.on(60).at(20).turn(1, 0).at(30).off(60);
    assert_eq!(rig.take(), [(100, on(60)), (130, off(60))]);

    rig.at(1000).on(60).at(1010).turn(1, 127).at(1020).off(60);
    // The same key again, which comes out first.
    rig.at(1100).on(60).at(1900).off(60);
    assert_eq!(
        rig.take(),
        [
            (1110, on(60)),
            (1910, off(60)),
            (2000, on(60)),
            (2020, off(60))
        ]
    );

    // It is still held when the first one stops.
    rig.at(3000).turn(1, 0).on(60).at(3010).turn(1, 127);
    rig.at(3020).off(60).at(3100).on(60).at(5000).off(60);
    assert_eq!(
        rig.take(),
        [
            (3110, on(60)),
            (4000, on(60)),
            // One for each note on.
            (5010, off(60)),
            (5010, off(60))
        ]
    );
}

/// An old value must not come last.
#[test]
fn values_keep_their_order_when_the_time_gets_shorter() {
    let mut rig = Rig::new("order", &route("", LIVE), &patch("midi", DELAY));
    rig.turn(1, 0).message("keys", &cc(64, 127));
    rig.at(10).turn(1, 127).at(20).message("keys", &cc(64, 0));
    assert_eq!(rig.take(), [(1000, cc(64, 127)), (1000, cc(64, 0))]);
    rig.at(2000).message("keys", &cc(64, 127));
    assert_eq!(rig.take(), [(2010, cc(64, 127))]);
}

/// The nodes after `delay` run when the event comes out.
#[test]
fn nodes_take_the_settings_of_the_moment() {
    let through = |node: &str| {
        patch("midi", node).replace(
            "[params]\n",
            "[params]\nshift = { type = \"selector\", options = [0, 12], default = 0 }\n",
        ) + "[[flows]]\nfrom = \"in\"\nthrough = [{ node = \"filter\", type = \"sysex\" }]\nto = \"out\"\n"
    };
    let shift = r#"{ node = "transpose", semitones = "$shift" }"#;
    let setup = route("", KEYS) + "params = { shift = \"kind\" }\n";
    let hardware =
        "kind = { type = \"cc\", source = \"desk\", channel = 1, cc = 9, as = \"selector\" }\n";
    for (name, nodes, note) in [
        ("before", format!("{shift}, {DELAY}"), 60),
        ("after", format!("{DELAY}, {shift}"), 72),
    ] {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("delay_{name}"));
        fs::create_dir_all(dir.join("patches")).unwrap();
        let hardware = HARDWARE.replace("[outputs]", &format!("{hardware}[outputs]"));
        fs::write(dir.join("hardware.toml"), hardware).unwrap();
        fs::write(dir.join("setup.toml"), &setup).unwrap();
        fs::write(dir.join("patches/test.toml"), through(&nodes)).unwrap();
        let mut rig = Rig {
            router: Router::new(&config::load(&dir).unwrap()),
            now: Duration::ZERO,
            sent: Vec::new(),
        };
        rig.on(60).at(10).turn(9, 127).at(20).off(60);
        // The release follows the note, whatever the setting is by then.
        rig.at(110).turn(9, 0);
        assert_eq!(rig.take(), [(100, on(note)), (120, off(note))], "{name}");
    }
}

#[test]
fn several_delays_add_up() {
    let twice = format!(r#"{DELAY}, {{ node = "chord", intervals = [0, 7] }}, {DELAY}"#);
    let mut rig = Rig::new("twice", &route("", KEYS), &patch("midi", &twice));
    rig.on(60).at(30).off(60);
    rig.at(110).message("keys", &cc(1, 2));
    assert_eq!(
        rig.take(),
        [
            (200, on(60)),
            (200, on(67)),
            (230, off(60)),
            (230, off(67)),
            (310, cc(1, 2))
        ]
    );
}

#[test]
fn a_delay_of_zero_holds_nothing() {
    let through = r#"{ node = "delay", time = "0ms" }, { node = "delay", time = "0s" }"#;
    let mut rig = Rig::new("zero", &route("", KEYS), &patch("midi", through));
    rig.at(5).on(60).off(60);
    assert_eq!(rig.sent, [(5, on(60)), (5, off(60))]);
}

#[test]
fn a_switch_is_late_before_or_after_it_becomes_midi() {
    let to_note = r#"{ node = "to_note", note = 36, channel = 1, velocity = 0.79 }"#;
    let to_cc = r#"{ node = "to_cc", cc = 64, channel = 1 }"#;
    let notes = [(100, on(36)), (130, off(36))];
    let pedal = [(100, cc(64, 127)), (130, cc(64, 0))];
    for (name, through, expected) in [
        ("note_before", format!("{DELAY}, {to_note}"), &notes),
        ("note_after", format!("{to_note}, {DELAY}"), &notes),
        ("pedal_before", format!("{DELAY}, {to_cc}"), &pedal),
        ("pedal_after", format!("{to_cc}, {DELAY}"), &pedal),
    ] {
        let setup = route("", "in = \"button\"");
        let mut rig = Rig::new(name, &setup, &patch("on_off", &through));
        let button = rig.router.input("button").unwrap();
        rig.router
            .switch(button, true, Duration::ZERO, |_, m| panic!("{m:?}"));
        let ms30 = Duration::from_millis(30);
        rig.at(30)
            .router
            .switch(button, false, ms30, |_, m| panic!("{m:?}"));
        assert_eq!(rig.take(), expected, "{name}");
    }
}

#[test]
fn controls_do_not_send_the_same_value_twice() {
    let to_cc = r#"{ node = "to_cc", cc = 74, channel = 1 }"#;
    for (name, through) in [
        ("pot_before", format!("{DELAY}, {to_cc}")),
        ("pot_after", format!("{to_cc}, {DELAY}")),
    ] {
        let setup = route("", "in = \"pot\"");
        let mut rig = Rig::new(name, &setup, &patch("unipolar", &through));
        let pot = rig.router.input("pot").unwrap();
        for (ms, raw) in [(0, 512), (1, 513), (2, 511), (3, 516), (4, 1023)] {
            rig.at(ms).router.adc(pot, raw, |_, m| panic!("{m:?}"));
        }
        assert_eq!(rig.take(), [(100, cc(74, 64)), (104, cc(74, 127))]);
    }
}

/// What it sent has not come out when it turns again.
#[test]
fn an_encoder_goes_on_from_its_own_value() {
    let through = format!(r#"{DELAY}, {{ node = "to_cc", cc = 74, channel = 1 }}"#);
    let setup = route("", "in = \"enc\"");
    let mut rig = Rig::new("encoder", &setup, &patch("unipolar", &through));
    for ms in 0..4 {
        rig.at(ms).turn(20, 1);
    }
    let values = rig.take().into_iter().map(|(_, message)| message);
    assert_eq!(
        values.collect::<Vec<_>>(),
        [cc(74, 2), cc(74, 4), cc(74, 6), cc(74, 8)]
    );
}

#[test]
fn a_calculation_can_be_late() {
    let through = format!(
        r#"{{ node = "mul", with = "b" }}, {DELAY}, {{ node = "to_cc", cc = 7, channel = 1 }}"#
    );
    let patch = patch("unipolar", &through).replace("[outputs]", "b = \"unipolar\"\n[outputs]");
    let setup = route("", "in = \"knob\", b = \"other\"");
    let mut rig = Rig::new("mul", &setup, &patch);
    rig.turn(1, 127).at(10).turn(2, 64).at(20).turn(2, 64);
    assert_eq!(rig.take(), [(100, cc(7, 127)), (110, cc(7, 64))]);
}

fn scenes(patch: &str, name: &str) -> Rig {
    let setup = format!(
        "start = \"one\"\n[controls]\nscene = {{ one = \"back\", two = \"go\" }}\n{}{}",
        route("one", KEYS),
        "[[scenes.two.routes]]\nfrom = \"keys\"\nto = \"synth\"\n"
    );
    Rig::new(name, &setup, patch)
}

#[test]
fn the_notes_of_a_scene_end_after_it() {
    let mut rig = scenes(&patch("midi", DELAY), "tail");
    rig.on(60).at(10).off(60).at(20).on(62);
    rig.at(30).turn(3, 127);
    // Released in the first scene, where it was pressed.
    rig.at(200).off(62);
    assert_eq!(
        rig.take(),
        [(100, on(60)), (110, off(60)), (120, on(62)), (300, off(62))]
    );
}

#[test]
fn a_scene_leaves_no_old_value() {
    let mut rig = scenes(&patch("midi", DELAY), "values");
    rig.message("keys", &cc(7, 10)).message("keys", &bend(500));
    // Too late: it would undo a setting of the new scene.
    rig.at(90).message("keys", &cc(7, 20));
    rig.at(110).turn(3, 127);
    // The wheel comes back in the other scene.
    rig.at(120).message("keys", &bend(0));
    assert_eq!(
        rig.take(),
        [
            (100, cc(7, 10)),
            (100, bend(500)),
            // Through the new scene, so there is nothing left to undo later.
            (120, bend(0))
        ]
    );
}

/// Coming back at once does not bring them back.
#[test]
fn old_values_stay_out_when_the_scene_comes_back() {
    let mut rig = scenes(&patch("midi", DELAY), "back");
    rig.message("keys", &cc(7, 10))
        .message("keys", &cc(64, 127));
    rig.at(10).turn(3, 127).turn(4, 127);
    rig.at(20).message("keys", &cc(7, 30));
    assert_eq!(rig.take(), [(120, cc(7, 30))]);
}

/// The new scene does not read the wheel: the old one brings it back.
#[test]
fn a_pitch_bend_comes_back_after_the_scene() {
    let setup = format!(
        "start = \"one\"\n[controls]\nscene = {{ one = \"back\", two = \"go\" }}\n{}{}",
        route("one", KEYS),
        "[[scenes.two.routes]]\nfrom = \"desk\"\nto = \"synth\"\n"
    );
    let mut rig = Rig::new("wheel", &setup, &patch("midi", DELAY));
    rig.message("keys", &bend(500)).at(150).turn(3, 127);
    rig.sent.retain(|(_, message)| *message != cc(3, 127));
    rig.at(160).message("keys", &bend(0));
    assert_eq!(rig.take(), [(100, bend(500)), (260, bend(0))]);
}

#[test]
fn a_pedal_is_released_after_the_scene() {
    let mut rig = scenes(&patch("midi", DELAY), "pedal");
    rig.message("keys", &cc(64, 127)).at(150).turn(3, 127);
    rig.at(160).message("keys", &cc(64, 0));
    assert_eq!(rig.take(), [(100, cc(64, 127)), (260, cc(64, 0))]);
}

#[test]
fn unplugging_drops_what_waits() {
    let mut rig = Rig::new("unplug", &route("", KEYS), &patch("midi", DELAY));
    rig.on(60).at(50).on(62).at(110);
    let keys = rig.router.input("keys").unwrap();
    let mut sent = Vec::new();
    rig.router
        .unplug(keys, |_, message| sent.push(message.clone()));
    assert_eq!(sent, [off(60)]);
    assert_eq!(rig.take(), [(100, on(60))]);
}

#[test]
fn panic_drops_what_waits() {
    let mut rig = Rig::new("panic", &route("", KEYS), &patch("midi", DELAY));
    rig.on(60).at(50).on(62).at(110);
    let mut sent = Vec::new();
    rig.router.panic(|_, message| sent.push(message.clone()));
    assert_eq!(sent, [off(60), cc(64, 0), cc(123, 0)]);
    assert_eq!(rig.take(), [(100, on(60))]);
}

#[test]
fn when_too_many_events_wait_no_note_stays() {
    let mut rig = Rig::new("full", &route("", KEYS), &patch("midi", DELAY));
    rig.message("keys", &cc(64, 127));
    // One place for each note, and one for its release.
    for i in 0..2000 {
        let note = (i % 100) as u8;
        rig.on(note).off(note);
    }
    assert!(rig.router.take_full());
    assert!(!rig.router.take_full());
    for value in 0..128 {
        rig.message("keys", &cc(7, value));
    }
    rig.message("keys", &cc(64, 0));
    let sent = rig.take();
    let count = |wanted: fn(&Message) -> bool| sent.iter().filter(|(_, m)| wanted(m)).count();
    let started = count(|m| matches!(m, Message::NoteOn { .. }));
    assert_eq!(started, 511);
    // That of the first note ignored took the last place. It stops nothing.
    let stopped = count(|m| matches!(m, Message::NoteOff { .. }));
    assert_eq!(stopped, started + 1);
    // A new value took the place of the one of the same control, and nothing
    // was lost for the pedal, which is up.
    let of = |wanted: u8| {
        let values = sent.iter().filter_map(move |(_, message)| match message {
            Message::ControlChange { number, value, .. } if *number == wanted => Some(*value),
            _ => None,
        });
        values.collect::<Vec<_>>()
    };
    assert_eq!(of(7), [127]);
    assert_eq!(of(64), [0]);
    // There is room again.
    rig.at(500).on(60).off(60);
    assert_eq!(rig.take().len(), 2);
    assert!(!rig.router.take_full());
}

/// Equal movements multiply the time by the same amount.
#[test]
fn to_duration_follows_the_ratio() {
    let patch = |out: &str| patch("midi", DELAY).replace(r#"["1s", "10ms"]"#, out);
    for (name, out, value, expected) in [
        ("start", r#"["10ms", "1s"]"#, 0, 10),
        ("end", r#"["10ms", "1s"]"#, 127, 1000),
        // 64 / 127 of the way: 10 * 100^0.504
        ("middle", r#"["10ms", "1s"]"#, 64, 101),
        ("reversed", r#"["1s", "10ms"]"#, 127, 10),
        ("frequency", r#"["0.5Hz", "20Hz"]"#, 0, 2000),
        ("high", r#"["0.5Hz", "20Hz"]"#, 127, 50),
    ] {
        let mut rig = Rig::new(name, &route("", LIVE), &patch(out));
        rig.turn(1, value).on(60);
        assert_eq!(rig.take(), [(expected, on(60))], "{name}");
    }
}

#[test]
fn a_route_can_give_a_duration() {
    let setup = route("", KEYS) + "params = { time = \"1.5s\" }\n";
    let mut rig = Rig::new("route", &setup, &patch("midi", DELAY));
    rig.on(60);
    assert_eq!(rig.take(), [(1500, on(60))]);
}

#[test]
fn a_selector_can_choose_among_durations() {
    let patch = patch("midi", DELAY)
        .replace(
            "{ type = \"duration\", default = \"100ms\" }",
            "{ type = \"selector\", options = [\"50ms\", \"4Hz\"], default = 0 }",
        )
        .replace(
            "time = { type = \"unipolar\"",
            "time = { type = \"selector\", positions = 2",
        )
        .replace(r#"{ node = "to_duration", out = ["1s", "10ms"] }"#, "");
    let mut rig = Rig::new("choice", &route("", KEYS), &patch);
    rig.on(60);
    assert_eq!(rig.take(), [(50, on(60))]);
    let setup = route("", KEYS) + "params = { time = 1 }\n";
    let mut rig = Rig::new("choice_1", &setup, &patch);
    rig.on(60);
    assert_eq!(rig.take(), [(250, on(60))]);
}

#[test]
fn mistakes() {
    let duration = "a duration from 0 to 60 s, such as \"250ms\", \"1.5s\", \"2Hz\" or \"1/8\"";
    let delay = |time: &str| patch("midi", &format!("{{ node = \"delay\", time = {time} }}"));
    let mut cases = Vec::new();
    for time in [
        "0.5",
        "\"\"",
        "\"250\"",
        "\"ms\"",
        "\"-5ms\"",
        "\"1/7\"",
        "\"61s\"",
        "\"0Hz\"",
        "\"1e3ms\"",
        "\"infs\"",
        "\"5 ms\"",
        "\"0.01Hz\"",
        "\"..s\"",
    ] {
        cases.push((
            delay(time),
            format!("15: node `delay`: `time` must be {duration}"),
        ));
    }
    let out = |out: &str| patch("midi", DELAY).replace(r#"["1s", "10ms"]"#, out);
    cases.extend([
        (
            out("[\"0ms\", \"1s\"]"),
            "11: node `to_duration`: `out` must not contain 0: the progression follows the ratio of both ends".into(),
        ),
        (
            out("\"1s\""),
            "11: node `to_duration`: `out` must be two durations, such as [\"10ms\", \"2s\"]".into(),
        ),
        (
            out("[0, 1]"),
            format!("11: node `to_duration`: `out` must be {duration}"),
        ),
        (
            patch("midi", DELAY).replace("\"100ms\"", "100"),
            format!("8: parameter `time`: `default` must be {duration}"),
        ),
        (
            patch("unipolar", r#"{ node = "to_duration", out = ["1s", "2s"] }"#),
            "16: output `out` expects MIDI but receives duration: add a node such as `to_cc` or `to_note`"
                .into(),
        ),
        (
            patch("midi", DELAY).replace("to_duration\", out = [\"1s\", \"10ms\"]", "range\", out = [0, 1]"),
            "12: parameter `time` expects duration but receives unipolar 0..1".into(),
        ),
        (
            patch("midi", DELAY).replace("through = [{ node = \"to", "through = [{ node = \"delay\", time = \"1s\" }, { node = \"to"),
            "11: node `delay` cannot be used in a flow that sets a parameter".into(),
        ),
        (
            patch(
                "unipolar",
                &format!(r#"{DELAY}, {{ node = "sum", with = "time" }}, {{ node = "to_cc", cc = 1, channel = 1 }}"#),
            ),
            "15: node `sum` must come before `delay`, because it reads other inputs".into(),
        ),
        (
            patch("midi", r#"{ node = "transpose", semitones = "$time" }"#),
            "15: node `transpose`: `semitones` expects semitones, which `$time` (duration) does not give"
                .into(),
        ),
    ]);
    for (i, (patch, expected)) in cases.into_iter().enumerate() {
        let errors = load(&format!("error_{i}"), &route("", KEYS), &patch).unwrap_err();
        assert!(
            errors[0].ends_with(&format!("test.toml:{expected}")),
            "{errors:?}, not {expected}"
        );
    }

    for (name, value, reason) in [
        ("control", "\"knob\"", ": it cannot follow a control"),
        ("wrong", "\"soon\"", ""),
    ] {
        let setup = route("", KEYS) + &format!("params = {{ time = {value} }}\n");
        let errors = load(name, &setup, &patch("midi", DELAY)).unwrap_err();
        let expected = format!("parameter `time` of patch `test` must be {duration}{reason}");
        assert!(errors[0].ends_with(&expected), "{errors:?}");
    }
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Press(u8),
    Release(u8),
    Time(u8),
    Wait(u64),
    Scene(u8),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        6 => (60..64u8).prop_map(Op::Press),
        6 => (60..64u8).prop_map(Op::Release),
        2 => (0..=127u8).prop_map(Op::Time),
        6 => (0..400u64).prop_map(Op::Wait),
        1 => (3..=4u8).prop_map(Op::Scene),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, failure_persistence: None, ..ProptestConfig::default() })]

    /// Whatever the time does, the notes sound as long as they were held, and
    /// none stays.
    #[test]
    fn notes_keep_their_length(ops in prop::collection::vec(op(), 0..60)) {
        let scene = |name| route(name, LIVE);
        let setup = format!(
            "start = \"one\"\n[controls]\nscene = {{ one = \"back\", two = \"go\" }}\n{}{}",
            scene("one"), scene("two")
        );
        let mut rig = Rig::new("random", &setup, &patch("midi", DELAY));
        let mut ms = 0;
        let mut time = 100;
        // For each key that is down: when it was pressed, and its delay.
        let mut down: BTreeMap<u8, (u64, u64)> = BTreeMap::new();
        let mut expected = Vec::new();
        for op in ops.into_iter().chain((60..64).map(Op::Release)) {
            match op {
                // A key goes up before it goes down again.
                Op::Press(note) => {
                    if let std::collections::btree_map::Entry::Vacant(key) = down.entry(note) {
                        key.insert((ms, time));
                        rig.on(note);
                    }
                }
                Op::Release(note) => {
                    if let Some((start, delay)) = down.remove(&note) {
                        rig.off(note);
                        expected.push((note, start + delay, ms + delay));
                    }
                }
                // Whole milliseconds, to compare.
                Op::Time(value) => {
                    let value = if value < 64 { 0 } else { 127 };
                    time = if value == 0 { 1000 } else { 10 };
                    rig.turn(1, value);
                }
                Op::Wait(more) => {
                    ms += more;
                    rig.at(ms);
                }
                Op::Scene(number) => _ = rig.turn(number, 127).turn(number, 0),
            }
        }
        // How many notes are held at each time, from what was sent.
        let sent = rig.take();
        for note in 60..64 {
            let mine = expected.iter().filter(|(n, ..)| *n == note);
            let mut starts: Vec<u128> = mine.clone().map(|(_, start, _)| (*start).into()).collect();
            starts.sort_unstable();
            let ons = sent.iter().filter(|(_, m)| *m == on(note)).map(|(at, _)| *at);
            prop_assert_eq!(ons.collect::<Vec<_>>(), starts.clone());
            // It stops each time nothing holds it any more.
            for (at, message) in &sent {
                if *message == off(note) {
                    let ends = mine.clone().any(|(_, _, end)| u128::from(*end) == *at);
                    prop_assert!(ends, "note {note} stops at {at}, not in {expected:?}");
                    let held = mine.clone().find(|(_, start, end)| {
                        u128::from(*start) < *at && *at < u128::from(*end)
                    });
                    prop_assert!(held.is_none(), "note {note} is cut at {at}: {held:?}");
                }
            }
            let offs = sent.iter().filter(|(_, m)| *m == off(note)).count();
            prop_assert_eq!(offs, starts.len(), "note {}", note);
        }
        prop_assert_eq!(rig.router.next_deadline(), None);
    }
}
