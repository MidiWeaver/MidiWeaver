//! `envelope`: a value that moves with time while a key is down.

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
pads = { type = "midi", device = "b" }
desk = { type = "midi", device = "c" }
drums = { type = "midi", device = "d" }
knob = { type = "cc", source = "desk", channel = 1, cc = 1 }
button = { type = "cc", source = "desk", channel = 1, cc = 2, as = "on_off" }
go = { type = "cc", source = "desk", channel = 1, cc = 3, as = "on_off" }
back = { type = "cc", source = "desk", channel = 1, cc = 4, as = "on_off" }
latch = { type = "cc", source = "desk", channel = 1, cc = 5, as = "on_off", toggle = true }
switch = { type = "switch", pin = "GPIO5", debounce_ms = 0 }
[outputs]
synth = { type = "midi", device = "e" }
other = { type = "midi", device = "f" }
"#;
const ROUTE: &str = "[[routes]]\nuse = \"test\"\ninputs = { in = \"keys\" }\nto = \"synth\"\n";
/// Up in 20 ms, down to one half in 40 ms, then to 0 in 20 ms.
const SHAPE: &str =
    r#"{ node = "envelope", attack = "20ms", decay = "40ms", sustain = 0.5, release = "20ms" }"#;
const TO_CC: &str = r#"{ node = "to_cc", cc = 74, channel = 1 }"#;

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("envelope_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

/// One flow with these nodes, then a CC.
fn patch(nodes: &str) -> String {
    whole("in = \"midi\"", &format!("{nodes}, {TO_CC}"), "")
}

fn whole(inputs: &str, nodes: &str, params: &str) -> String {
    format!(
        "[inputs]\n{inputs}\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{nodes}]\nto = \"out\"\n{params}"
    )
}

/// A router with a simulated clock, and what it has sent, with the time in ms.
struct Rig {
    router: Router,
    now: u64,
    sent: Vec<(u64, String, Message)>,
}

impl Rig {
    fn new(name: &str, setup: &str, patch: &str) -> Self {
        Self {
            router: Router::new(&load(name, setup, patch).unwrap()),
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
        let mut sent = Vec::new();
        self.router
            .poll(time, |to, message| sent.push((to, message.clone())));
        self.keep(sent);
    }

    fn keep(&mut self, sent: Vec<(midiweaver_core::router::PortId, Message)>) {
        for (to, message) in sent {
            let to = self.router.output_name(to).to_owned();
            self.sent.push((self.now, to, message));
        }
    }

    fn message(&mut self, input: &str, message: &Message) -> &mut Self {
        let input = self.router.input(input).unwrap();
        let mut sent = Vec::new();
        self.router.handle(input, message, |to, message| {
            sent.push((to, message.clone()))
        });
        self.keep(sent);
        self
    }

    fn hit(&mut self, note: u8, velocity: u8) -> &mut Self {
        self.message("keys", &on(note, velocity))
    }

    fn on(&mut self, note: u8) -> &mut Self {
        self.hit(note, 127)
    }

    fn off(&mut self, note: u8) -> &mut Self {
        self.message("keys", &off(note))
    }

    fn cc(&mut self, number: u8, value: u8) -> &mut Self {
        self.message("desk", &cc(number, value))
    }

    fn unplug(&mut self, input: &str) -> &mut Self {
        let input = self.router.input(input).unwrap();
        let mut sent = Vec::new();
        self.router
            .unplug(input, |to, message| sent.push((to, message.clone())));
        self.keep(sent);
        self
    }

    fn panic(&mut self) -> &mut Self {
        let mut sent = Vec::new();
        self.router
            .panic(|to, message| sent.push((to, message.clone())));
        self.keep(sent);
        self
    }

    /// The values of CC 74 since the last call.
    fn values(&mut self) -> Vec<(u64, u8)> {
        let sent = self.sent.drain(..);
        sent.filter_map(|(at, _, message)| match message {
            Message::ControlChange {
                number: 74, value, ..
            } => Some((at, value)),
            _ => None,
        })
        .collect()
    }

    /// The velocities of the notes since the last call.
    fn velocities(&mut self) -> Vec<(u64, u8)> {
        let sent = self.sent.drain(..);
        sent.filter_map(|(at, _, message)| match message {
            Message::NoteOn { velocity, .. } => Some((at, velocity)),
            _ => None,
        })
        .collect()
    }

    /// The velocity of a drum, which follows `$force`.
    fn force(&mut self) -> u8 {
        self.sent.clear();
        self.message("drums", &on(36, 127));
        let force = self.velocities()[0].1;
        self.message("drums", &off(36));
        self.sent.clear();
        force
    }

    /// The last value of CC 74 since the last call.
    fn last(&mut self) -> Option<(u64, u8)> {
        self.values().last().copied()
    }

    fn is_idle(&self) -> bool {
        self.router.next_deadline().is_none()
    }
}

const fn cc(number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel: 1,
        number,
        value,
    }
}

const fn on(note: u8, velocity: u8) -> Message {
    Message::NoteOn {
        channel: 1,
        note,
        velocity,
    }
}

const fn off(note: u8) -> Message {
    Message::NoteOff {
        channel: 1,
        note,
        velocity: 0,
    }
}

const RISE: [(u64, u8); 4] = [(5, 32), (10, 64), (15, 95), (20, 127)];

#[test]
fn it_rises_falls_stays_and_goes_back() {
    let mut rig = Rig::new("shape", ROUTE, &patch(SHAPE));
    rig.at(0).on(60).at(20);
    assert_eq!(rig.values(), RISE);
    rig.at(60);
    let decay = [119, 111, 103, 95, 87, 79, 71, 64];
    let times = (25..).step_by(5);
    assert_eq!(rig.values(), times.zip(decay).collect::<Vec<_>>());
    // Nothing happens while the key stays down.
    assert!(rig.is_idle());
    rig.at(100).off(60).at(1000);
    assert_eq!(rig.values(), [(105, 48), (110, 32), (115, 16), (120, 0)]);
    assert!(rig.is_idle());
    // It starts again in the same way.
    rig.on(60).at(1020);
    assert_eq!(rig.values(), RISE.map(|(at, value)| (at + 1000, value)));
}

#[test]
fn without_settings_it_is_on_or_off() {
    let mut rig = Rig::new("default", ROUTE, &patch(r#"{ node = "envelope" }"#));
    rig.at(10).on(60).at(500).off(60).at(1000);
    assert_eq!(rig.values(), [(10, 127), (500, 0)]);
}

/// The key goes up during the attack: the release starts from there, and lasts as
/// long as from the top.
#[test]
fn it_never_jumps() {
    let mut rig = Rig::new("early", ROUTE, &patch(SHAPE));
    rig.on(60).at(10).off(60).at(100);
    assert_eq!(
        rig.values(),
        [(5, 32), (10, 64), (15, 48), (20, 32), (25, 16), (30, 0)]
    );
    // A new attack starts from the middle of the release, and lasts 20 ms too.
    rig.on(60).at(120).off(60).at(130).on(62).at(150);
    assert_eq!(
        rig.values()[4..],
        [
            (125, 95),
            (130, 64),
            (135, 79),
            (140, 95),
            (145, 111),
            (150, 127)
        ]
    );
}

#[test]
fn several_keys_hold_one_envelope() {
    let mut rig = Rig::new("keys", ROUTE, &patch(SHAPE));
    rig.on(60).at(100);
    assert_eq!(rig.last(), Some((60, 64)));
    // Each key starts the attack again.
    rig.on(64).at(120);
    assert_eq!(rig.values(), [(105, 79), (110, 95), (115, 111), (120, 127)]);
    rig.at(200).off(60).at(300);
    assert_eq!(rig.last(), Some((160, 64)));
    // The last key.
    rig.off(64).at(400);
    assert_eq!(rig.last(), Some((320, 0)));
}

#[test]
fn legato_starts_it_once() {
    let nodes = SHAPE.replace(" }", ", retrigger = false }");
    let mut rig = Rig::new("legato", ROUTE, &patch(&nodes));
    rig.on(60).at(100).values();
    rig.on(64).at(150).off(60).at(200).on(65).off(64).at(300);
    assert!(rig.values().is_empty());
    rig.off(65).at(305);
    assert_eq!(rig.values(), [(305, 48)]);
    // None is down any more: this is a new attack.
    rig.on(60).at(325);
    assert_eq!(rig.last(), Some((325, 127)));
}

#[test]
fn one_shot_goes_to_the_end() {
    let nodes = r#"{ node = "envelope", decay = "20ms", sustain = 0, one_shot = true }"#;
    let mut rig = Rig::new("one_shot", ROUTE, &patch(nodes));
    let fall = |start| {
        [
            (start, 127),
            (start + 5, 95),
            (start + 10, 64),
            (start + 15, 32),
            (start + 20, 0),
        ]
    };
    rig.on(60).at(2).off(60).at(100);
    assert_eq!(rig.values(), fall(0));
    // The same with a key that stays down.
    rig.on(60).at(200);
    assert_eq!(rig.values(), fall(100));
    rig.off(60).at(300);
    assert!(rig.values().is_empty());

    // It does not stay on `sustain`.
    let nodes = SHAPE.replace(" }", ", one_shot = true }");
    let mut rig = Rig::new("one_shot_sustain", ROUTE, &patch(&nodes));
    rig.on(60).at(500);
    assert_eq!(rig.last(), Some((80, 0)));
}

#[test]
fn velocity_lowers_the_whole_movement() {
    for (velocity, peak, sustain) in [("0", 127, 64), ("1", 64, 32), ("0.5", 96, 48)] {
        let nodes = SHAPE.replace(" }", &format!(", velocity = {velocity} }}"));
        let mut rig = Rig::new(&format!("velocity_{velocity}"), ROUTE, &patch(&nodes));
        rig.hit(60, 64).at(20);
        assert_eq!(rig.last(), Some((20, peak)), "{velocity}");
        rig.at(100);
        assert_eq!(rig.last(), Some((60, sustain)), "{velocity}");
    }
}

#[test]
fn a_button_moves_it() {
    for (input, name) in [
        ("button", "button"),
        ("switch", "switch"),
        ("latch", "latch"),
    ] {
        let setup = ROUTE.replace("keys", input);
        let patch = whole("in = \"on_off\"", &format!("{SHAPE}, {TO_CC}"), "");
        let mut rig = Rig::new(name, &setup, &patch);
        let change = |rig: &mut Rig, on: bool, ms: u64| match input {
            "button" => _ = rig.cc(2, if on { 127 } else { 0 }),
            // Each press changes it.
            "latch" => _ = rig.cc(5, 127).cc(5, 0),
            _ => {
                let input = rig.router.input(input).unwrap();
                rig.router
                    .switch(input, on, Duration::from_millis(ms), |_, _| {});
            }
        };
        change(&mut rig, true, 0);
        rig.at(20);
        assert_eq!(rig.values(), RISE, "{name}");
        rig.at(100);
        change(&mut rig, false, 100);
        rig.at(200);
        assert_eq!(rig.last(), Some((120, 0)), "{name}");
    }
}

/// The notes reach the envelope only: they go to the output through another flow.
#[test]
fn nothing_else_goes_through() {
    let mut rig = Rig::new("rest", ROUTE, &patch(SHAPE));
    rig.on(60).message("keys", &cc(1, 50));
    rig.message("keys", &Message::RealTime(RealTime::Clock));
    rig.message(
        "keys",
        &Message::PitchBend {
            channel: 1,
            value: 9,
        },
    );
    rig.off(60);
    assert!(rig.sent.is_empty(), "{:?}", rig.sent);
}

#[test]
fn note_values_follow_the_tempo() {
    let nodes = r#"{ node = "envelope", attack = "1/16", release = "1/4" }"#;
    let errors = load("no_tempo", ROUTE, &patch(nodes)).unwrap_err();
    assert!(
        errors[0].contains("they need a tempo, in `[clock]`"),
        "{errors:?}"
    );

    let setup = format!("[clock]\ntempo = \"120bpm\"\n{ROUTE}");
    let mut rig = Rig::new("tempo", &setup, &patch(nodes));
    rig.on(60).at(1000);
    assert_eq!(rig.last(), Some((125, 127)));
    rig.off(60).at(1250);
    assert_eq!(rig.last(), Some((1250, 64)));
    rig.at(3000);
    assert_eq!(rig.last(), Some((1500, 0)));
}

/// Each note of the arpeggio moves it, and its end too.
#[test]
fn it_follows_an_arpeggio() {
    let arp = |gate| {
        format!(
            r#"{{ node = "arpeggiator", step = "100ms", gate = {gate} }}, {{ node = "envelope", decay = "20ms", sustain = 0.5, release = "10ms" }}"#
        )
    };
    let mut rig = Rig::new("arpeggio", ROUTE, &patch(&arp("0.5")));
    rig.on(60).at(130).off(60).at(500);
    let step = [
        (0, 127),
        (5, 111),
        (10, 95),
        (15, 79),
        (20, 64),
        (55, 32),
        (60, 0),
    ];
    let next = step.map(|(at, value)| (at + 100, value));
    assert_eq!(rig.values(), [step, next].concat());
    assert!(rig.is_idle());

    // The notes touch each other: no release in between.
    let mut rig = Rig::new("arpeggio_gate", ROUTE, &patch(&arp("1")));
    rig.on(60).at(120);
    let values = rig.values();
    assert_eq!(
        values[4..],
        [
            (20, 64),
            (100, 127),
            (105, 111),
            (110, 95),
            (115, 79),
            (120, 64)
        ]
    );
}

#[test]
fn a_delay_before_delays_everything() {
    let nodes = format!("{{ node = \"delay\", time = \"50ms\" }}, {SHAPE}");
    let mut rig = Rig::new("delay", ROUTE, &patch(&nodes));
    rig.on(60).at(60).off(60).at(500);
    let rise = RISE.map(|(at, value)| (at + 50, value));
    let values = rig.values();
    assert_eq!(values[..4], rise);
    assert_eq!(values.last(), Some(&(130, 0)));
    assert!(rig.is_idle());
}

/// The delay is for the keys: the knob acts at once.
#[test]
fn a_delay_does_not_hold_the_knob() {
    let setup = ROUTE.replace("in = \"keys\"", "in = \"keys\", knob = \"knob\"");
    let nodes = format!(
        "{{ node = \"delay\", time = \"50ms\" }}, {{ node = \"envelope\" }}, {{ node = \"mul\", with = \"knob\" }}, {TO_CC}"
    );
    let patch = whole("in = \"midi\"\nknob = \"unipolar\"", &nodes, "");
    let mut rig = Rig::new("delay_knob", &setup, &patch);
    rig.cc(1, 100).values();
    rig.on(60).at(60).cc(1, 40).at(70).off(60).at(200);
    assert_eq!(rig.values(), [(50, 100), (60, 40), (120, 0)]);
}

/// Nodes before choose the notes, and each key of a chord moves it once.
#[test]
fn other_nodes_come_before() {
    let nodes = format!(
        "{{ node = \"split\", first = 60 }}, {{ node = \"chord\", intervals = [0, 4, 7] }}, {SHAPE}"
    );
    let mut rig = Rig::new("before", ROUTE, &patch(&nodes));
    rig.on(40).at(100);
    assert!(rig.values().is_empty());
    rig.on(60).at(120);
    assert_eq!(rig.values(), RISE.map(|(at, value)| (at + 100, value)));
    rig.at(200).off(40).at(300);
    assert_eq!(rig.last(), Some((160, 64)));
    rig.off(60).at(400);
    assert_eq!(rig.last(), Some((320, 0)));
}

/// A knob sets how deep it goes.
#[test]
fn it_combines_with_a_control() {
    let setup = ROUTE.replace("in = \"keys\"", "in = \"keys\", knob = \"knob\"");
    let inputs = "in = \"midi\"\nknob = \"unipolar\"";
    let nodes = |node| {
        format!("{{ node = \"envelope\" }}, {{ node = \"{node}\", with = \"knob\" }}, {TO_CC}")
    };
    let mut rig = Rig::new("mul", &setup, &whole(inputs, &nodes("mul"), ""));
    rig.cc(1, 64).values();
    rig.on(60).at(10).cc(1, 32).at(20).off(60).at(30).cc(1, 100);
    assert_eq!(rig.values(), [(0, 64), (10, 32), (20, 0)]);

    // Before the first key, it is at 0: the knob alone sets the value.
    let mut rig = Rig::new("sum", &setup, &whole(inputs, &nodes("sum"), ""));
    rig.cc(1, 20).at(10).on(60).at(20).off(60);
    assert_eq!(rig.values(), [(0, 20), (10, 127), (20, 20)]);
}

#[test]
fn it_can_go_down() {
    let nodes = r#"{ node = "envelope", decay = "10ms", sustain = 0, one_shot = true }, { node = "range", out = [1, 0.2] }"#;
    let mut rig = Rig::new("pump", ROUTE, &patch(nodes));
    rig.on(60).at(100);
    assert_eq!(rig.values(), [(0, 25), (5, 76), (10, 127)]);
}

#[test]
fn it_moves_a_pitch_bend_and_an_aftertouch() {
    let nodes = r#"{ node = "envelope", attack = "10ms" }, { node = "to_pitchbend", channel = 1 }"#;
    let mut rig = Rig::new("bend", ROUTE, &whole("in = \"midi\"", nodes, ""));
    rig.on(60).at(10).off(60);
    let bend = |value| Message::PitchBend { channel: 1, value };
    let sent: Vec<_> = rig.sent.drain(..).map(|(at, _, m)| (at, m)).collect();
    assert_eq!(sent, [(5, bend(4096)), (10, bend(8191)), (10, bend(0))]);

    let nodes = r#"{ node = "envelope" }, { node = "to_aftertouch", channel = 1 }"#;
    let mut rig = Rig::new("aftertouch", ROUTE, &whole("in = \"midi\"", nodes, ""));
    rig.on(60).off(60);
    let touch = |value| Message::ChannelPressure { channel: 1, value };
    let sent: Vec<_> = rig.sent.drain(..).map(|(.., m)| m).collect();
    assert_eq!(sent, [touch(127), touch(0)]);
}

const LIVE: &str = r#"
[params]
time = { type = "duration", default = "20ms" }
level = { type = "unipolar", default = 0.5 }
button = { type = "on_off", default = false }
[[flows]]
from = "knob"
through = [{ node = "to_duration", out = ["10ms", "40ms"] }]
to = "$time"
"#;

fn live(name: &str, nodes: &str) -> Rig {
    let setup = "[[routes]]\nuse = \"test\"\ninputs = { in = \"keys\", knob = \"knob\" }\nto = \"synth\"\nparams = { level = \"knob\", button = \"button\" }\n";
    let inputs = "in = \"midi\"\nknob = \"unipolar\"";
    // Every parameter must be used.
    let other = r#"
[[flows]]
from = "in"
through = [{ node = "filter", type = "clock" }, { node = "arpeggiator", step = "$time", gate = "$level", hold = "$button" }]
to = "out"
"#;
    let other = other.replace(
        "{ node = \"filter\", type = \"clock\" }",
        "{ node = \"split\", first = 127 }",
    );
    let patch = whole(
        inputs,
        &format!("{nodes}, {TO_CC}"),
        &format!("{other}{LIVE}"),
    );
    Rig::new(name, setup, &patch)
}

#[test]
fn sustain_follows_a_knob() {
    let mut rig = live(
        "live_sustain",
        r#"{ node = "envelope", sustain = "$level" }"#,
    );
    rig.on(60).at(10).cc(1, 100).at(20).cc(1, 30).at(30).off(60);
    assert_eq!(rig.values(), [(0, 64), (10, 100), (20, 30), (30, 0)]);
    // At rest, the knob does nothing.
    rig.cc(1, 90).at(100);
    assert!(rig.values().is_empty());
}

/// A new length counts from the next phase: nothing jumps.
#[test]
fn lengths_follow_a_knob() {
    let mut rig = live("live_time", r#"{ node = "envelope", attack = "$time" }"#);
    rig.on(60).at(10).cc(1, 127).at(100);
    assert_eq!(rig.values(), RISE);
    rig.off(60).at(200).on(60).at(300);
    assert_eq!(rig.last(), Some((240, 127)));
}

#[test]
fn switches_follow_a_button() {
    let mut rig = live(
        "live_retrigger",
        r#"{ node = "envelope", decay = "10ms", sustain = 0, retrigger = "$button" }"#,
    );
    rig.on(60).at(50).values();
    rig.on(61).at(100);
    assert!(rig.values().is_empty());
    rig.cc(2, 127).on(62).at(150);
    assert_eq!(rig.values(), [(100, 127), (105, 64), (110, 0)]);

    let mut rig = live(
        "live_one_shot",
        r#"{ node = "envelope", release = "10ms", one_shot = "$button" }"#,
    );
    rig.on(60).at(50);
    assert_eq!(rig.values(), [(0, 127)]);
    // It no longer waits for the key.
    rig.cc(2, 127).at(100);
    assert_eq!(rig.values(), [(55, 64), (60, 0)]);
}

fn scenes(nodes: &str) -> (String, String) {
    let setup = "start = \"one\"\n[controls]\nscene = { one = \"back\", two = \"go\" }\n[[scenes.one.routes]]\nuse = \"test\"\ninputs = { in = \"keys\" }\nto = \"synth\"\n[[scenes.two.routes]]\nfrom = \"pads\"\nto = \"synth\"\n[[scenes.two.send]]\nto = \"synth\"\nchannel = 1\ncc = { 74 = 0.3 }\n";
    (setup.into(), patch(nodes))
}

/// The settings of the new scene have the last word.
#[test]
fn a_scene_change_puts_it_at_rest() {
    let nodes = format!("{SHAPE}, {{ node = \"range\", out = [0.8, 0] }}");
    let (setup, patch) = scenes(&nodes);
    let mut rig = Rig::new("scene", &setup, &patch);
    rig.on(60).at(100).values();
    rig.cc(3, 127).at(200);
    assert_eq!(rig.values(), [(100, 102), (100, 38)]);
    assert!(rig.is_idle());
    // The key does nothing more, even in its own scene.
    rig.cc(4, 127).at(300).off(60).at(400);
    assert!(rig.values().is_empty());
    rig.on(60).at(420);
    assert_eq!(rig.last(), Some((420, 0)));
}

/// The note of the arpeggio that sounds ends after the scene has changed.
#[test]
fn a_late_end_does_not_wake_it_up() {
    let nodes = r#"{ node = "arpeggiator", step = "30ms" }, { node = "envelope", attack = "20ms", release = "20ms" }"#;
    let (setup, patch) = scenes(nodes);
    let mut rig = Rig::new("late_end", &setup, &patch);
    rig.on(60).at(30).values();
    rig.cc(3, 127).at(500);
    assert_eq!(rig.values(), [(30, 0), (30, 38)]);
}

#[test]
fn panic_and_unplugging_put_it_at_rest() {
    let mut rig = Rig::new("panic", ROUTE, &patch(SHAPE));
    rig.on(60).at(100).values();
    rig.panic();
    assert_eq!(rig.values(), [(100, 0)]);
    assert!(rig.is_idle());
    // At rest, there is nothing to send.
    rig.off(60).panic().at(200);
    assert!(rig.values().is_empty());

    let setup = ROUTE.replace("\"keys\"", "[\"keys\", \"pads\"]");
    let mut rig = Rig::new("unplug", &setup, &patch(SHAPE));
    rig.on(60).message("pads", &on(61, 127)).at(100).values();
    // The other device still holds it.
    rig.unplug("keys").at(200);
    assert!(rig.values().is_empty());
    rig.unplug("pads");
    assert_eq!(rig.values(), [(200, 0)]);

    let nodes = format!("{{ node = \"arpeggiator\", step = \"1s\", gate = 1 }}, {SHAPE}");
    let mut rig = Rig::new("unplug_arpeggio", ROUTE, &patch(&nodes));
    rig.on(60).at(100).values();
    rig.unplug("keys");
    assert_eq!(rig.values(), [(100, 0)]);
    assert!(rig.is_idle());
}

/// One envelope for all the devices of a list, and one for each output.
#[test]
fn a_list_shares_one_envelope() {
    let setup = ROUTE
        .replace("\"keys\"", "[\"keys\", \"pads\"]")
        .replace("\"synth\"", "[\"synth\", \"other\"]");
    let mut rig = Rig::new("list", &setup, &patch(r#"{ node = "envelope" }"#));
    rig.on(60)
        .message("pads", &on(60, 127))
        .at(10)
        .off(60)
        .at(20);
    rig.message("pads", &off(60));
    let sent: Vec<_> = rig
        .sent
        .iter()
        .map(|(at, to, m)| (*at, to.as_str(), m.clone()))
        .collect();
    // The outputs are in the order of the route.
    assert_eq!(
        sent,
        [
            (0, "synth", cc(74, 127)),
            (0, "other", cc(74, 127)),
            (20, "synth", cc(74, 0)),
            (20, "other", cc(74, 0)),
        ]
    );
}

/// After an interruption, the values that were missed are left out.
#[test]
fn a_late_wake_up_gives_one_value() {
    let nodes = r#"{ node = "envelope", attack = "1s" }"#;
    let mut rig = Rig::new("late", ROUTE, &patch(nodes));
    rig.on(60).at(10).values();
    rig.wake(Duration::from_millis(500));
    assert_eq!(rig.values(), [(500, 64)]);
    rig.at(2000);
    assert_eq!(rig.last(), Some((1000, 127)));
}

#[test]
fn mistakes() {
    for (i, (nodes, expected)) in [
        (
            r#"{ node = "envelope", attack = 10 }"#,
            "`attack` must be a duration from 0 to 60 s",
        ),
        (
            r#"{ node = "envelope", release = "2m" }"#,
            "`release` must be a duration from 0 to 60 s",
        ),
        (
            r#"{ node = "envelope", sustain = 2 }"#,
            "`sustain` must be a number from 0 to 1",
        ),
        (
            r#"{ node = "envelope", one_shot = 1 }"#,
            "`one_shot` must be true or false",
        ),
        (
            r#"{ node = "envelope" }, { node = "delay", time = "1s" }"#,
            "node `delay` must come before `envelope`",
        ),
        (
            r#"{ node = "envelope" }, { node = "envelope" }"#,
            "node `envelope` expects on/off or note but receives unipolar 0..1",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let errors = load(&format!("mistake_{i}"), ROUTE, &patch(nodes)).unwrap_err();
        assert!(errors[0].contains(expected), "{nodes}: {errors:?}");
    }

    let arpeggio = r#"{ node = "arpeggiator", step = "1s" }, { node = "envelope" }"#;
    let errors = load("param_arpeggio", &drums("\"keys\"", ""), &force(arpeggio)).unwrap_err();
    assert!(
        errors[0].contains("node `arpeggiator` cannot be used in a flow that sets a parameter"),
        "{errors:?}"
    );

    let errors = load(
        "alone",
        ROUTE,
        &whole("in = \"midi\"", "{ node = \"envelope\" }", ""),
    );
    let errors = errors.unwrap_err();
    assert!(
        errors[0].contains("add a node such as `to_cc`"),
        "{errors:?}"
    );
}

/// The drums play with the velocity `$force`, which these nodes set.
fn force(nodes: &str) -> String {
    format!(
        r#"
[inputs]
in = "midi"
drums = "midi"
knob = {{ type = "unipolar", optional = true }}
[outputs]
out = "midi"
[params]
force = {{ type = "unipolar", default = 0.5 }}
[[flows]]
from = "drums"
through = [{{ node = "velocity", out = [0, "$force"] }}]
to = "out"
[[flows]]
from = "in"
through = [{nodes}]
to = "$force"
"#
    )
}

fn drums(input: &str, more: &str) -> String {
    format!(
        "[[routes]]\nuse = \"test\"\ninputs = {{ in = {input}, drums = \"drums\"{more} }}\nto = \"synth\"\n"
    )
}

#[test]
fn it_moves_a_parameter() {
    let mut rig = Rig::new("param", &drums("\"keys\"", ""), &force(SHAPE));
    // The default, until the first key.
    assert_eq!(rig.force(), 64);
    rig.on(60);
    assert!(rig.sent.is_empty());
    let mut forces = Vec::new();
    for ms in [5, 10, 20, 40, 60] {
        forces.push(rig.at(ms).force());
    }
    assert_eq!(forces, [32, 64, 127, 95, 64]);
    assert!(rig.is_idle());
    rig.at(100).off(60);
    assert_eq!(rig.at(110).force(), 32);
    // The smallest velocity, since 0 would be a release.
    assert_eq!(rig.at(200).force(), 1);
    assert!(rig.is_idle());
}

/// The parameter is set before the notes of the same instant.
#[test]
fn an_arpeggio_fades() {
    let patch = |more: &str| {
        whole(
            "in = \"midi\"",
            "{ node = \"arpeggiator\", step = \"100ms\" }, { node = \"velocity\", out = [\"$force\", \"$force\"] }",
            &format!(
                "[params]\nforce = {{ type = \"unipolar\", default = 0 }}\n[[flows]]\nfrom = \"in\"\nthrough = [{{ node = \"envelope\", decay = \"400ms\", sustain = 0{more} }}]\nto = \"$force\"\n"
            ),
        )
    };
    let mut rig = Rig::new("fade", ROUTE, &patch(", retrigger = false"));
    rig.on(60).at(50).on(64).at(550);
    let fade = [
        (0, 127),
        (100, 95),
        (200, 64),
        (300, 32),
        (400, 1),
        (500, 1),
    ];
    assert_eq!(rig.velocities(), fade);
    rig.off(60).off(64).at(1000).on(60).at(1100);
    assert_eq!(rig.velocities(), [(1000, 127), (1100, 95)]);

    // Each key makes it loud again.
    let mut rig = Rig::new("fade_again", ROUTE, &patch(""));
    rig.on(60).at(200).on(64).at(300);
    let loud = [(0, 127), (100, 95), (200, 64), (300, 95)];
    assert_eq!(rig.velocities(), loud);
}

#[test]
fn an_arpeggio_slows_down() {
    let patch = whole(
        "in = \"midi\"",
        "{ node = \"arpeggiator\", step = \"$step\" }",
        "[params]\nstep = { type = \"duration\", default = \"1s\" }\n[[flows]]\nfrom = \"in\"\nthrough = [{ node = \"envelope\", attack = \"200ms\" }, { node = \"to_duration\", out = [\"50ms\", \"200ms\"] }]\nto = \"$step\"\n",
    );
    let mut rig = Rig::new("slow", ROUTE, &patch);
    rig.on(60).at(1000);
    let times: Vec<_> = rig.velocities().iter().map(|(at, _)| *at).collect();
    let steps: Vec<_> = times.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(steps.is_sorted(), "{steps:?}");
    assert!(steps[0] < 100, "{steps:?}");
    assert_eq!(steps.last(), Some(&200));
}

/// Two keyboards share it, a knob sets its depth, and a control that sets the
/// same parameter takes over until the envelope moves again.
#[test]
fn a_parameter_has_several_sources() {
    let nodes = r#"{ node = "envelope" }, { node = "mul", with = "knob" }"#;
    let setup = drums("[\"keys\", \"pads\"]", ", knob = \"knob\"");
    let mut rig = Rig::new("param_mul", &setup, &force(nodes));
    rig.cc(1, 100).on(60).message("pads", &on(60, 9)).at(10);
    assert_eq!(rig.force(), 100);
    assert_eq!(rig.cc(1, 50).force(), 50);
    assert_eq!(rig.off(60).at(20).force(), 50);
    assert_eq!(rig.message("pads", &off(60)).at(30).force(), 1);

    let more = "[[flows]]\nfrom = \"knob\"\nto = \"$force\"\n";
    let patch = force(r#"{ node = "envelope" }"#) + more;
    let mut rig = Rig::new("param_takeover", &setup, &patch);
    assert_eq!(rig.on(60).force(), 127);
    assert_eq!(rig.cc(1, 30).at(100).force(), 30);
    assert_eq!(rig.on(62).force(), 127);
    assert_eq!(rig.off(62).at(110).cc(1, 30).force(), 30);
    assert_eq!(rig.off(60).at(200).force(), 1);
}

/// Each flow that sets a parameter has its own, and one can set another.
#[test]
fn parameters_have_their_own_envelopes() {
    let patch = whole(
        "in = \"midi\"",
        &format!("{{ node = \"envelope\", sustain = \"$a\" }}, {TO_CC}"),
        r#"[params]
a = { type = "unipolar", default = 0 }
b = { type = "unipolar", default = 0 }
[[flows]]
from = "in"
through = [{ node = "split", first = 60 }, { node = "envelope", decay = "10ms", sustain = "$b" }]
to = "$a"
[[flows]]
from = "in"
through = [{ node = "split", below = 60 }, { node = "envelope" }, { node = "range", out = [0, 0.5] }]
to = "$b"
"#,
    );
    let mut rig = Rig::new("param_chain", ROUTE, &patch);
    // `a` falls to `b`, which is at 0.
    rig.on(60).at(100);
    assert_eq!(rig.values(), [(0, 127), (5, 64), (10, 0)]);
    // This key sets `b`, then `a` follows, then the CC.
    rig.on(40).at(200);
    assert_eq!(rig.values(), [(100, 64)]);
    rig.off(40).at(300);
    assert_eq!(rig.values(), [(200, 0)]);
}

#[test]
fn a_parameter_goes_back_to_rest_at_once() {
    let mut rig = Rig::new("param_panic", &drums("\"keys\"", ""), &force(SHAPE));
    assert_eq!(rig.on(60).at(20).force(), 127);
    rig.panic();
    assert!(rig.is_idle());
    assert_eq!(rig.force(), 1);

    let nodes = r#"{ node = "envelope", release = "1s" }"#;
    let mut rig = Rig::new("param_unplug", &drums("\"keys\"", ""), &force(nodes));
    assert_eq!(rig.on(60).force(), 127);
    assert_eq!(rig.unplug("keys").force(), 1);

    let setup = drums("\"keys\"", "").replace("[[routes]]", "[[scenes.one.routes]]");
    let setup = format!(
        "start = \"one\"\n[controls]\nscene = {{ one = \"back\", two = \"go\" }}\n{setup}[[scenes.two.routes]]\nfrom = \"pads\"\nto = \"synth\"\n"
    );
    let mut rig = Rig::new("param_scene", &setup, &force(nodes));
    assert_eq!(rig.on(60).force(), 127);
    rig.cc(3, 127).at(100);
    assert!(rig.is_idle());
    // The keys of another scene do nothing.
    rig.on(62).cc(4, 127);
    assert_eq!(rig.force(), 1);
    rig.off(60).off(62);
    assert_eq!(rig.on(62).force(), 127);
}

#[test]
fn a_button_moves_a_parameter() {
    let patch = force(r#"{ node = "envelope" }"#).replace("in = \"midi\"", "in = \"on_off\"");
    let mut rig = Rig::new("param_button", &drums("\"latch\"", ""), &patch);
    assert_eq!(rig.cc(5, 127).cc(5, 0).force(), 127);
    assert_eq!(rig.cc(5, 127).cc(5, 0).force(), 1);

    // A switch that is closed at startup is not a press.
    let mut rig = Rig::new("param_switch", &drums("\"switch\"", ""), &patch);
    let switch = rig.router.input("switch").unwrap();
    rig.router.init_switch(switch, true);
    assert_eq!(rig.force(), 64);
}

/// The keyboards share the envelope: it is not a calculation between them.
#[test]
fn a_list_can_have_a_depth() {
    let setup = ROUTE.replace(
        "in = \"keys\"",
        "in = [\"keys\", \"pads\"], knob = \"knob\"",
    );
    let nodes =
        format!("{{ node = \"envelope\" }}, {{ node = \"mul\", with = \"knob\" }}, {TO_CC}");
    let patch = whole("in = \"midi\"\nknob = \"unipolar\"", &nodes, "");
    let mut rig = Rig::new("list_depth", &setup, &patch);
    rig.cc(1, 40).values();
    rig.message("pads", &on(60, 127)).on(60).at(10);
    rig.message("pads", &off(60)).at(20).off(60);
    assert_eq!(rig.values(), [(0, 40), (20, 0)]);
}

#[derive(Clone, Debug)]
enum Op {
    Key(u8, bool),
    Pad(u8, bool),
    Wait(u64),
    Knob(u8),
    Button(u8, bool),
    Unplug,
    Panic,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        8 => (60..63u8, any::<bool>()).prop_map(|(note, down)| Op::Key(note, down)),
        2 => (60..63u8, any::<bool>()).prop_map(|(note, down)| Op::Pad(note, down)),
        8 => (0..60u64).prop_map(Op::Wait),
        2 => (0..=127u8).prop_map(Op::Knob),
        3 => (2..5u8, any::<bool>()).prop_map(|(number, on)| Op::Button(number, on)),
        1 => Just(Op::Unplug),
        1 => Just(Op::Panic),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, failure_persistence: None, ..ProptestConfig::default() })]

    /// Whatever happens, it is back at rest once every key is up.
    #[test]
    fn it_always_goes_back_to_rest(ops in prop::collection::vec(op(), 0..60)) {
        let patch = r#"
[inputs]
in = "midi"
drums = "midi"
knob = "unipolar"
[outputs]
out = "midi"
[params]
time = { type = "duration", default = "20ms" }
level = { type = "unipolar", default = 0.5 }
force = { type = "unipolar", default = 0 }
button = { type = "on_off", default = false }
[[flows]]
from = "drums"
through = [{ node = "velocity", out = [0, "$force"] }]
to = "out"
[[flows]]
from = "in"
through = [
  { node = "envelope", attack = "$time", decay = "$time", sustain = "$level", release = "$time", one_shot = "$button" },
  { node = "mul", with = "knob" },
]
to = "$force"
[[flows]]
from = "knob"
through = [{ node = "to_duration", out = ["1ms", "300ms"] }]
to = "$time"
[[flows]]
from = "in"
through = [
  { node = "envelope", attack = "$time", decay = "$time", sustain = "$level", release = "$time", velocity = "$level", one_shot = "$button" },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
[[flows]]
from = "in"
through = [
  { node = "delay", time = "20ms" },
  { node = "arpeggiator", step = "30ms", gate = "$level" },
  { node = "envelope", attack = "$time", release = "$time", retrigger = "$button" },
  { node = "to_cc", cc = 75, channel = 1 },
]
to = "out"
"#;
        let setup = "start = \"one\"\n[controls]\nscene = { one = \"back\", two = \"go\" }\n[[scenes.one.routes]]\nuse = \"test\"\ninputs = { in = [\"keys\", \"pads\"], drums = \"drums\", knob = \"knob\" }\nto = \"synth\"\nparams = { level = \"knob\", button = \"button\" }\n[[scenes.two.routes]]\nfrom = \"drums\"\nto = \"synth\"\n";
        let mut rig = Rig::new("any", setup, patch);
        let mut ms = 0;
        let ends = (60..63).flat_map(|note| [Op::Key(note, false), Op::Pad(note, false)]);
        for op in ops.into_iter().chain(ends) {
            let note = |note, down| if down { on(note, 90) } else { off(note) };
            match op {
                Op::Key(key, down) => _ = rig.message("keys", &note(key, down)),
                Op::Pad(key, down) => _ = rig.message("pads", &note(key, down)),
                Op::Wait(time) => {
                    ms += time;
                    rig.at(ms);
                }
                Op::Knob(value) => _ = rig.cc(1, value),
                Op::Button(number, on) => _ = rig.cc(number, if on { 127 } else { 0 }),
                Op::Unplug => _ = rig.unplug("keys"),
                Op::Panic => _ = rig.panic(),
            }
        }
        rig.at(ms + 2000);
        prop_assert!(rig.is_idle());
        for number in [74, 75] {
            let last = rig.sent.iter().rev().find_map(|(.., message)| match message {
                Message::ControlChange { number: n, value, .. } if *n == number => Some(*value),
                _ => None,
            });
            prop_assert!(last.is_none_or(|value| value == 0), "CC {number}: {last:?}");
        }
        // In the scene that has the flow.
        rig.cc(4, 0).cc(4, 127);
        prop_assert_eq!(rig.force(), 1);
    }
}
