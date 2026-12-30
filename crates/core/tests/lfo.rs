//! `lfo`: a value that goes up and down by itself.

use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::{PortId, Router};
use proptest::prelude::*;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
desk = { type = "midi", device = "b" }
knob = { type = "cc", source = "desk", channel = 1, cc = 1 }
go = { type = "cc", source = "desk", channel = 1, cc = 3, as = "on_off" }
back = { type = "cc", source = "desk", channel = 1, cc = 4, as = "on_off" }
wheel = { type = "cc", source = "desk", channel = 1, cc = 5, as = "selector" }
hold = { type = "cc", source = "desk", channel = 1, cc = 6, as = "on_off" }
[outputs]
synth = { type = "midi", device = "c" }
other = { type = "midi", device = "d" }
"#;
/// Nothing is connected to the patch.
const ROUTE: &str = "[[routes]]\nuse = \"test\"\nto = \"synth\"\n";
const WITH_KNOB: &str =
    "[[routes]]\nuse = \"test\"\ninputs = { knob = \"knob\" }\nto = \"synth\"\n";
const TO_CC: &str = r#"{ node = "to_cc", cc = 74, channel = 1 }"#;

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lfo_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

/// A single flow, without input, with these settings and then a CC.
fn patch(settings: &str) -> String {
    whole(&format!("{{ node = \"lfo\", {settings} }}, {TO_CC}"))
}

fn whole(nodes: &str) -> String {
    format!("[outputs]\nout = \"midi\"\n[[flows]]\nthrough = [{nodes}]\nto = \"out\"\n")
}

/// The same with an input `knob`.
fn with_knob(nodes: &str) -> String {
    format!("[inputs]\nknob = \"unipolar\"\n{}", whole(nodes))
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

    fn keep(&mut self, sent: Vec<(PortId, Message)>) {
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

    fn cc(&mut self, number: u8, value: u8) -> &mut Self {
        self.message("desk", &cc(number, value))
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
}

const fn cc(number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel: 1,
        number,
        value,
    }
}

/// These values, one every 5 ms from `start`.
fn every_5_ms<const N: usize>(start: u64, values: [u8; N]) -> Vec<(u64, u8)> {
    (start..).step_by(5).zip(values).collect()
}

/// What this LFO gives until `ms`.
fn run(name: &str, settings: &str, ms: u64) -> Vec<(u64, u8)> {
    Rig::new(name, ROUTE, &patch(settings)).at(ms).values()
}

#[test]
fn shapes() {
    for (shape, expected) in [
        // (1 - cos) / 2
        (
            "sine",
            every_5_ms(0, [0, 12, 44, 83, 115, 127, 115, 83, 44, 12, 0, 12]),
        ),
        (
            "triangle",
            every_5_ms(0, [0, 25, 51, 76, 102, 127, 102, 76, 51, 25, 0, 25]),
        ),
        (
            "saw",
            every_5_ms(0, [0, 13, 25, 38, 51, 64, 76, 89, 102, 114, 0, 13]),
        ),
        ("square", vec![(0, 127), (25, 0), (50, 127)]),
    ] {
        let settings = format!("period = \"50ms\", shape = \"{shape}\"");
        assert_eq!(run(shape, &settings, 55), expected, "{shape}");
    }
}

/// It begins at its centre, and goes up.
#[test]
fn bipolar_shapes() {
    for (shape, expected) in [
        (
            "sine",
            every_5_ms(0, [64, 109, 127, 109, 64, 19, 0, 19, 64]),
        ),
        (
            "triangle",
            every_5_ms(0, [64, 96, 127, 96, 64, 32, 0, 32, 64]),
        ),
        ("saw", every_5_ms(0, [64, 80, 96, 111, 0, 16, 32, 48, 64])),
        ("square", vec![(0, 127), (20, 0), (40, 127)]),
    ] {
        let settings = format!("period = \"40ms\", type = \"bipolar\", shape = \"{shape}\"");
        let values = run(&format!("bipolar_{shape}"), &settings, 40);
        assert_eq!(values.len(), expected.len(), "{shape}: {values:?}");
        for (value, expected) in values.iter().zip(&expected) {
            // The centre may fall just below 64.
            let near = value.1.abs_diff(expected.1) <= 1;
            assert!(value.0 == expected.0 && near, "{shape}: {values:?}");
        }
    }
}

/// Half-way is 63.5: 64 on the way up, 63 on the way down.
#[test]
fn symmetry_moves_the_top() {
    let triangle = "period = \"50ms\", shape = \"triangle\", symmetry";
    assert_eq!(
        run("symmetry", &format!("{triangle} = 0.4"), 50),
        every_5_ms(0, [0, 32, 64, 95, 127, 106, 85, 63, 42, 21, 0])
    );
    // It falls, then comes back at once.
    assert_eq!(
        run("symmetry_0", &format!("{triangle} = 0"), 50),
        every_5_ms(0, [127, 114, 102, 89, 76, 63, 51, 38, 25, 13, 127])
    );
    let up = run("symmetry_1", &format!("{triangle} = 1"), 200);
    assert_eq!(
        up,
        run("saw_200", "period = \"50ms\", shape = \"saw\"", 200)
    );

    // The time spent at the top, exactly.
    let square = "period = \"100ms\", shape = \"square\", symmetry = 0.12";
    let times = [(0, 127), (12, 0), (100, 127), (112, 0)];
    assert_eq!(run("symmetry_square", square, 150), times);
}

/// The corners are reached whatever the time between two values.
#[test]
fn it_reaches_its_ends() {
    let values = run("ends", "period = \"46ms\", shape = \"triangle\"", 1000);
    let count = |value| values.iter().filter(|(_, v)| *v == value).count();
    // 21 whole cycles, and most of another.
    assert_eq!((count(0), count(127)), (22, 22));
}

#[test]
fn random_values() {
    let settings = "period = \"20ms\", shape = \"random\"";
    let values = run("random", settings, 20_000);
    let mut counts = [0; 4];
    for (at, value) in &values {
        assert_eq!(at % 20, 0);
        counts[usize::from(value / 32)] += 1;
    }
    // Spread over the whole travel.
    assert!(
        counts.iter().all(|count| (200..300).contains(count)),
        "{counts:?}"
    );
    assert_eq!(values, run("random_again", settings, 20_000));

    // Each flow has its own.
    let flow = |number| {
        format!(
            "[[flows]]\nthrough = [{{ node = \"lfo\", {settings} }}, {{ node = \"to_cc\", cc = {number}, channel = 1 }}]\nto = \"out\"\n"
        )
    };
    let two = format!("[outputs]\nout = \"midi\"\n{}{}", flow(74), flow(75));
    let mut rig = Rig::new("two_random", ROUTE, &two);
    rig.at(1000);
    let of = |rig: &Rig, wanted: u8| -> Vec<u8> {
        let sent = rig.sent.iter();
        sent.filter_map(|(_, _, message)| match message {
            Message::ControlChange { number, value, .. } if *number == wanted => Some(*value),
            _ => None,
        })
        .collect()
    };
    assert_ne!(of(&rig, 74), of(&rig, 75));
}

/// It goes through the values of `random`, without a jump.
#[test]
fn drift_joins_random_values() {
    let settings = |shape| format!("period = \"200ms\", shape = \"{shape}\"");
    let random = run("drift_random", &settings("random"), 4000);
    let drift = run("drift", &settings("drift"), 4000);
    for (at, value) in &random {
        assert!(
            drift
                .iter()
                .rfind(|(t, _)| t <= at)
                .unwrap()
                .1
                .abs_diff(*value)
                <= 1
        );
    }
    // At most pi / 2 times the average speed, which is 1 / 40 for each value.
    let steps = drift.windows(2).map(|pair| pair[0].1.abs_diff(pair[1].1));
    assert!(steps.max().unwrap() <= 6);
}

#[test]
fn depth_and_phase() {
    let triangle = "period = \"40ms\", shape = \"triangle\"";
    assert_eq!(
        run("depth", &format!("{triangle}, depth = 0.4"), 40),
        every_5_ms(0, [0, 13, 25, 38, 51, 38, 25, 13, 0])
    );
    assert_eq!(
        run("phase", &format!("{triangle}, phase = 0.5"), 20),
        every_5_ms(0, [127, 95, 63, 32, 0])
    );
    // The centre stays where it is.
    let bipolar = format!("{triangle}, type = \"bipolar\", depth = 0");
    assert_eq!(run("depth_0", &bipolar, 100), [(0, 64)]);
}

/// Shorter and longer cycles, without a jump.
#[test]
fn settings_follow_controls() {
    let params = r#"[params]
period = { type = "duration", default = "100ms" }
shape = { type = "selector", options = ["triangle", "square"], default = 0 }
depth = { type = "unipolar", default = 1 }
[[flows]]
from = "knob"
through = [{ node = "to_duration", out = ["100ms", "400ms"] }]
to = "$period"
"#;
    let lfo = |period: &str| {
        format!(
            "{{ node = \"lfo\", period = {period}, shape = \"$shape\", depth = \"$depth\" }}, {TO_CC}"
        )
    };
    let patch = with_knob(&lfo("\"$period\"")) + params;
    let mut rig = Rig::new("live", WITH_KNOB, &patch);
    rig.at(20).values();
    // Four times as slow, from where it was.
    rig.cc(1, 127).at(40);
    let slower = rig.values();
    assert_eq!(slower.last(), Some(&(40, 64)));
    assert!(
        slower
            .windows(2)
            .all(|pair| pair[0].1.abs_diff(pair[1].1) <= 4)
    );

    let setup = format!("{WITH_KNOB}params = {{ shape = \"wheel\", depth = \"knob\" }}\n");
    let mut rig = Rig::new("live_shape", &setup, &patch);
    rig.at(20).cc(5, 127).cc(1, 100).at(26);
    assert_eq!(rig.values().last(), Some(&(25, 100)));
}

/// 24 ticks for a beat, which lasts 500 ms.
#[test]
fn it_follows_the_clock() {
    let setup = format!("[clock]\nfrom = \"keys\"\ntempo = \"120bpm\"\n{ROUTE}");
    let settings = "period = \"1/4\", shape = \"square\"";
    let errors = load("no_tempo", ROUTE, &patch(settings)).unwrap_err();
    assert!(
        errors[0].contains("they need a tempo, in `[clock]`"),
        "{errors:?}"
    );

    let mut rig = Rig::new("clock", &setup, &patch(settings));
    // Free until Start.
    assert_eq!(rig.at(400).values(), [(0, 127), (250, 0)]);
    let start = Message::RealTime(RealTime::Start);
    let tick = Message::RealTime(RealTime::Clock);
    rig.message("keys", &start);
    for i in 0..96 {
        rig.at(400 + i * 20).message("keys", &tick);
    }
    // At the tempo of the device: 480 ms for each beat.
    let beats: Vec<_> = rig.values();
    let expected = [
        (400, 127),
        (640, 0),
        (880, 127),
        (1120, 0),
        (1360, 127),
        (1600, 0),
        (1840, 127),
        (2080, 0),
    ];
    assert_eq!(beats.len(), expected.len(), "{beats:?}");
    for (beat, expected) in beats.iter().zip(expected) {
        assert!(
            beat.1 == expected.1 && beat.0.abs_diff(expected.0) <= 5,
            "{beats:?}"
        );
    }
    // It goes on without the clock, from where it was.
    rig.message("keys", &Message::RealTime(RealTime::Stop))
        .at(2500);
    let values = rig.values();
    assert_eq!(values.len(), 1, "{values:?}");
    assert!((2310..=2330).contains(&values[0].0), "{values:?}");
}

#[test]
fn it_combines_with_a_control() {
    let nodes = format!(
        "{{ node = \"lfo\", period = \"40ms\", shape = \"triangle\" }}, {{ node = \"mul\", with = \"knob\" }}, {TO_CC}"
    );
    let mut rig = Rig::new("mul", WITH_KNOB, &with_knob(&nodes));
    rig.cc(1, 0).at(100);
    // At depth 0, nothing moves.
    assert_eq!(rig.values(), [(0, 0)]);
    rig.at(120).cc(1, 50).at(140);
    let peak = rig.values().iter().map(|(_, value)| *value).max();
    assert_eq!(peak, Some(50));
}

#[test]
fn it_moves_around_a_control() {
    let nodes = format!(
        "{{ node = \"lfo\", period = \"40ms\", shape = \"square\" }}, {{ node = \"range\", out = [-0.2, 0.2] }}, {{ node = \"sum\", with = \"knob\" }}, {TO_CC}"
    );
    let mut rig = Rig::new("around", WITH_KNOB, &with_knob(&nodes));
    rig.at(0).values();
    rig.cc(1, 50).at(45);
    assert_eq!(rig.values(), [(0, 75), (20, 25), (40, 75)]);
}

/// Two outputs, a pitch bend and a parameter.
#[test]
fn destinations() {
    let setup = ROUTE.replace("\"synth\"", "[\"synth\", \"other\"]");
    let nodes = "{ node = \"lfo\", period = \"40ms\", shape = \"square\", type = \"bipolar\" }, { node = \"to_pitchbend\", channel = 1 }";
    let mut rig = Rig::new("bend", &setup, &whole(nodes));
    rig.at(20);
    let bend = |value| Message::PitchBend { channel: 1, value };
    let sent: Vec<_> = rig
        .sent
        .iter()
        .map(|(at, to, m)| (*at, to.as_str(), m.clone()))
        .collect();
    assert_eq!(
        sent,
        [
            (0, "synth", bend(8191)),
            (0, "other", bend(8191)),
            (20, "synth", bend(-8192)),
            (20, "other", bend(-8192)),
        ]
    );

    // Each note takes the value of its moment.
    let patch = r#"
[inputs]
keys = "midi"
[outputs]
out = "midi"
[params]
force = { type = "unipolar", default = 1 }
[[flows]]
from = "keys"
through = [{ node = "velocity", out = ["$force", "$force"] }]
to = "out"
[[flows]]
through = [{ node = "lfo", period = "100ms", shape = "triangle" }]
to = "$force"
"#;
    let mut rig = Rig::new(
        "param",
        &ROUTE.replace("to =", "from = \"keys\"\nto ="),
        patch,
    );
    let mut velocities = Vec::new();
    for ms in [0, 10, 25, 50, 90, 100] {
        rig.at(ms);
        assert!(rig.sent.is_empty());
        let (channel, note) = (1, 60);
        rig.message(
            "keys",
            &Message::NoteOn {
                channel,
                note,
                velocity: 9,
            },
        );
        rig.message(
            "keys",
            &Message::NoteOff {
                channel,
                note,
                velocity: 0,
            },
        );
        if let (_, _, Message::NoteOn { velocity, .. }) = rig.sent[0] {
            velocities.push(velocity);
        }
        rig.sent.clear();
    }
    assert_eq!(velocities, [1, 25, 64, 127, 25, 1]);
}

/// It begins again with its scene, after the settings of this scene.
#[test]
fn it_runs_in_its_scene() {
    let setup = "start = \"one\"\n[controls]\nscene = { one = \"back\", two = \"go\" }\n[[scenes.one.routes]]\nuse = \"test\"\nto = \"synth\"\n[[scenes.one.send]]\nto = \"synth\"\nchannel = 1\ncc = { 74 = 0.4 }\n[[scenes.two.routes]]\nfrom = \"keys\"\nto = \"synth\"\n[[scenes.two.send]]\nto = \"synth\"\nchannel = 1\ncc = { 74 = 0.3 }\n";
    let nodes = |shape: &str| {
        whole(&format!(
            "{{ node = \"lfo\", period = \"40ms\", shape = \"{shape}\" }}, {{ node = \"range\", out = [0.1, 1] }}, {TO_CC}"
        ))
    };
    let mut rig = Rig::new("scene", setup, &nodes("triangle"));
    rig.at(10).values();
    // Back to rest first.
    rig.cc(3, 127).at(100);
    assert_eq!(rig.values(), [(10, 13), (10, 38)]);
    assert!(rig.router.next_deadline().is_none());
    rig.cc(4, 127).at(110);
    assert_eq!(rig.values(), [(100, 51), (100, 13), (105, 41), (110, 70)]);

    // The first value is sent even if it is the one of the rest.
    let mut rig = Rig::new(
        "scene_phase",
        setup,
        &nodes("triangle").replace("40ms", "10s"),
    );
    rig.at(0);
    assert_eq!(rig.values(), [(0, 13)]);
    rig.cc(3, 127).cc(4, 127);
    assert_eq!(rig.values(), [(0, 38), (0, 51), (0, 13)]);
}

#[test]
fn a_panic_puts_it_at_the_start() {
    let settings = "period = \"40ms\", shape = \"triangle\"";
    let mut rig = Rig::new("panic", ROUTE, &patch(settings));
    rig.at(20).values();
    rig.panic();
    assert_eq!(rig.values(), [(20, 0)]);
    assert_eq!(rig.at(30).values(), [(25, 32), (30, 64)]);
}

#[test]
fn a_late_wake_up_gives_one_value() {
    let mut rig = Rig::new(
        "late",
        ROUTE,
        &patch("period = \"100ms\", shape = \"triangle\""),
    );
    rig.at(0).values();
    rig.wake(Duration::from_millis(1030));
    assert_eq!(rig.values(), [(1030, 76)]);
    assert_eq!(rig.at(1035).values(), [(1035, 89)]);
}

#[test]
fn a_useless_symmetry_is_a_warning() {
    let warnings = |name: &str, shape: &str| {
        let settings = format!("period = \"1s\", shape = \"{shape}\", symmetry = 0.2");
        load(name, ROUTE, &patch(&settings)).unwrap().warnings
    };
    assert!(warnings("useful", "sine").is_empty());
    let useless = warnings("useless", "saw");
    assert_eq!(useless.len(), 1);
    assert!(
        useless[0]
            .to_string()
            .contains("`symmetry` has no effect on this shape")
    );
}

#[test]
fn mistakes() {
    let lfo = r#"{ node = "lfo", period = "1s" }"#;
    for (i, (patch, expected)) in [
        (patch("depth = 1"), "node `lfo`: missing key `period`"),
        (patch("period = \"10ms\""), "`period` must be 20 ms or more"),
        (patch("period = 1"), "`period` must be a duration"),
        (
            patch("period = \"1s\", shape = \"sin\""),
            "`shape` must be sine, triangle, saw, square, random or drift",
        ),
        (
            patch("period = \"1s\", type = \"on_off\""),
            "`type` must be unipolar or bipolar",
        ),
        (
            patch("period = \"1s\", symmetry = 2"),
            "`symmetry` must be a number from 0 to 1",
        ),
        (
            whole(TO_CC),
            "node `to_cc` needs a value: only a flow that begins with `lfo` can leave out `from`",
        ),
        (
            whole(""),
            "a flow without `from` must begin with the node `lfo`",
        ),
        (
            whole(&format!("{lfo}, {lfo}, {TO_CC}")),
            "node `lfo` expects on/off or note but receives unipolar 0..1",
        ),
        (
            whole(&format!(
                "{lfo}, {{ node = \"delay\", time = \"1s\" }}, {TO_CC}"
            )),
            "node `delay` cannot come after `lfo`: use its setting `phase`",
        ),
        (
            whole(&format!(
                "{lfo}, {{ node = \"to_note\", note = 1, channel = 1 }}"
            )),
            "node `to_note` expects on/off but receives unipolar 0..1",
        ),
        (
            with_knob(&format!("{lfo}, {TO_CC}"))
                .replace("[[flows]]", "[[flows]]\nfrom = \"knob\""),
            "node `lfo` expects on/off or note but receives unipolar 0..1",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let setup = if patch.contains("[inputs]") {
            WITH_KNOB
        } else {
            ROUTE
        };
        let errors = load(&format!("mistake_{i}"), setup, &patch).unwrap_err();
        assert_eq!(errors.len(), 1, "{patch}: {errors:?}");
        assert!(errors[0].contains(expected), "{patch}: {errors:?}");
    }

    let setup = ROUTE.replace("to =", "from = \"keys\"\nto =");
    let errors = load("no_input", &setup, &patch("period = \"1s\"")).unwrap_err();
    assert!(
        errors[0].contains("patch `test` has no input: remove `from`"),
        "{errors:?}"
    );
}

/// With keys: the notes are heard, then the movement.
const KEYS_ROUTE: &str = "[[routes]]\nuse = \"test\"\nfrom = \"keys\"\nto = \"synth\"\n";

fn with_keys(nodes: &str) -> String {
    let patch = whole(nodes).replace("[[flows]]", "[[flows]]\nfrom = \"in\"");
    format!("[inputs]\nin = \"midi\"\n{patch}")
}

const fn note(note: u8, down: bool) -> Message {
    let channel = 1;
    if down {
        Message::NoteOn {
            channel,
            note,
            velocity: 90,
        }
    } else {
        Message::NoteOff {
            channel,
            note,
            velocity: 0,
        }
    }
}

impl Rig {
    fn on(&mut self, key: u8) -> &mut Self {
        self.message("keys", &note(key, true));
        // What a key starts comes at once.
        self.at(self.now)
    }

    fn off(&mut self, key: u8) -> &mut Self {
        self.message("keys", &note(key, false));
        self.at(self.now)
    }

    fn is_idle(&self) -> bool {
        self.router.next_deadline().is_none()
    }
}

fn keyed(name: &str, settings: &str) -> Rig {
    let patch = with_keys(&format!("{{ node = \"lfo\", {settings} }}, {TO_CC}"));
    Rig::new(name, KEYS_ROUTE, &patch)
}

const TRIANGLE: &str = "period = \"40ms\", shape = \"triangle\"";

#[test]
fn a_key_starts_it_and_its_cycle_goes_to_the_end() {
    let mut rig = keyed("key", TRIANGLE);
    assert!(rig.at(7).is_idle());
    rig.on(60).at(60).off(60).at(200);
    let cycle = [0, 32, 64, 95, 127, 95, 63, 32];
    let expected: Vec<_> = (7..)
        .step_by(5)
        .zip(cycle.into_iter().chain(cycle).chain([0]))
        .collect();
    let mut values = rig.values();
    // One more when the key goes up: 95 + 13 / 20 of the way down.
    assert_eq!(values.remove(11), (60, 83));
    // It then counts 5 ms from there.
    assert_eq!(values.first(), Some(&(7, 0)));
    assert_eq!(values[..11], expected[..11]);
    assert_eq!(values.last(), Some(&(87, 0)));
    assert!(rig.is_idle());
}

/// Wherever the movement is, its end is that of the cycle.
#[test]
fn it_ends_at_its_rest() {
    for (name, settings, key_up, end, rest) in [
        ("short", TRIANGLE.to_owned(), 0, 40, 0),
        ("on_time", TRIANGLE.to_owned(), 80, 80, 0),
        ("just_after", TRIANGLE.to_owned(), 81, 120, 0),
        // It begins in the middle, and goes to the end all the same.
        ("phase", format!("{TRIANGLE}, phase = 0.5"), 0, 20, 0),
        (
            "bipolar",
            format!("{TRIANGLE}, type = \"bipolar\""),
            41,
            80,
            64,
        ),
        (
            "sine",
            "period = \"46ms\", type = \"bipolar\", symmetry = 0.3".to_owned(),
            50,
            92,
            64,
        ),
        (
            "square",
            "period = \"40ms\", shape = \"square\"".to_owned(),
            5,
            20,
            0,
        ),
        (
            "random",
            "period = \"40ms\", shape = \"random\"".to_owned(),
            5,
            40,
            0,
        ),
    ] {
        let mut rig = keyed(&format!("end_{name}"), &settings);
        rig.on(60).at(key_up).off(60).at(500);
        let values = rig.values();
        assert_eq!(values.last(), Some(&(end, rest)), "{name}: {values:?}");
        assert!(rig.is_idle(), "{name}");
        // Without a jump, except for the shapes that have some.
        if !["square", "random"].contains(&name) {
            let step = values
                .windows(2)
                .map(|pair| pair[0].1.abs_diff(pair[1].1))
                .max();
            assert!(step.unwrap() <= 70, "{name}: {values:?}");
        }
    }
}

#[test]
fn retrigger_or_not() {
    let mut rig = keyed("retrigger", TRIANGLE);
    rig.on(60).at(15).on(62).at(20);
    assert_eq!(
        rig.values(),
        [(0, 0), (5, 32), (10, 64), (15, 95), (15, 0), (20, 32)]
    );

    let mut tied = keyed("tied", &format!("{TRIANGLE}, retrigger = false"));
    tied.on(60).at(15).on(62).at(17).off(60).at(20);
    // The second key changes nothing.
    assert_eq!(tied.values(), every_5_ms(0, [0, 32, 64, 95, 127]));
    tied.off(62).at(35).values();
    // Every key was up: a new movement, although the last one is not over.
    tied.on(64);
    assert_eq!(tied.values(), [(35, 0)]);
    // It is held again, so it goes on.
    tied.at(35 + 45);
    assert_eq!(tied.values().last(), Some(&(80, 32)));
}

/// Each key has its own value, but the same playing gives the same ones.
#[test]
fn random_values_with_keys() {
    let play = |name: &str| {
        let mut rig = keyed(name, "period = \"10s\", shape = \"random\"");
        for i in 0..20 {
            rig.at(i * 10).on(60).off(60);
        }
        // Not either after a panic.
        rig.panic().on(60);
        rig.values()
    };
    let values = play("keyed_random");
    assert!(values.len() >= 21, "{values:?}");
    assert_eq!(values, play("keyed_random_again"));
    let first: Vec<_> = values.iter().map(|(_, value)| *value).collect();
    assert_ne!(first.first(), first.last());
}

/// The key decides, not the bar.
#[test]
fn a_key_does_not_wait_for_the_clock() {
    let setup = format!("[clock]\nfrom = \"desk\"\ntempo = \"120bpm\"\n{KEYS_ROUTE}");
    let patch = with_keys(&format!(
        "{{ node = \"lfo\", period = \"1/4\", shape = \"square\" }}, {TO_CC}"
    ));
    let mut rig = Rig::new("keyed_clock", &setup, &patch);
    rig.message("desk", &Message::RealTime(RealTime::Start));
    rig.message("desk", &Message::RealTime(RealTime::Clock));
    rig.at(100).on(60).at(700);
    assert_eq!(rig.values(), [(100, 127), (350, 0), (600, 127)]);
}

#[test]
fn a_new_period_does_not_make_a_key_jump() {
    let patch = with_keys(&format!(
        "{{ node = \"lfo\", period = \"$period\", shape = \"triangle\" }}, {TO_CC}"
    ))
    .replace("[inputs]", "[inputs]\nknob = \"unipolar\"")
        + "[params]\nperiod = { type = \"duration\", default = \"100ms\" }\n[[flows]]\nfrom = \"knob\"\nthrough = [{ node = \"to_duration\", out = [\"100ms\", \"400ms\"] }]\nto = \"$period\"\n";
    let setup = KEYS_ROUTE.replace(
        "from = \"keys\"",
        "inputs = { in = \"keys\", knob = \"knob\" }",
    );
    let mut rig = Rig::new("keyed_period", &setup, &patch);
    rig.on(60).at(20).off(60).values();
    rig.cc(1, 127).at(1000);
    let values = rig.values();
    assert!(
        values
            .windows(2)
            .all(|pair| pair[0].1.abs_diff(pair[1].1) <= 4),
        "{values:?}"
    );
    // Four fifths of a cycle were left.
    assert_eq!(values.last(), Some(&(340, 0)));
}

/// It stops at once, without the end of its cycle.
#[test]
fn what_stops_it_at_once() {
    let mut rig = keyed("panic_key", TRIANGLE);
    rig.on(60).at(20).panic();
    assert_eq!(rig.values().last(), Some(&(20, 0)));
    assert!(rig.is_idle());

    let mut rig = keyed("unplug_key", TRIANGLE);
    rig.on(60).at(20);
    let keys = rig.router.input("keys").unwrap();
    let mut last = None;
    rig.router
        .unplug(keys, |_, message| last = Some(message.clone()));
    assert_eq!(last, Some(cc(74, 0)));
    assert!(rig.is_idle());

    let setup = "start = \"one\"\n[controls]\nscene = { one = \"back\", two = \"go\" }\n[[scenes.one.routes]]\nuse = \"test\"\nfrom = \"keys\"\nto = \"synth\"\n[[scenes.two.routes]]\nfrom = \"desk\"\nto = \"other\"\n";
    let patch = with_keys(&format!("{{ node = \"lfo\", {TRIANGLE} }}, {TO_CC}"));
    let mut rig = Rig::new("scene_key", setup, &patch);
    rig.on(60).at(20).cc(3, 127);
    assert_eq!(rig.values().last(), Some(&(20, 0)));
    assert!(rig.is_idle());
    // The key that is still down does nothing in the scene that comes back.
    rig.cc(4, 127).at(100).off(60);
    assert_eq!(rig.values(), []);
    assert!(rig.is_idle());
    // The settings of the other scene may have changed the CC.
    assert_eq!(rig.on(62).values(), [(100, 0)]);
    assert_eq!(rig.at(105).values(), [(105, 32)]);
}

/// A button, an arpeggio and a delay can start it.
#[test]
fn what_starts_it() {
    let nodes = format!("{{ node = \"lfo\", {TRIANGLE} }}, {TO_CC}");
    let patch = with_keys(&nodes).replace("\"midi\"\n[out", "\"on_off\"\n[out");
    let mut rig = Rig::new("button", &KEYS_ROUTE.replace("keys", "go"), &patch);
    rig.cc(3, 127).at(10).cc(3, 0).at(100);
    let values = rig.values();
    assert_eq!((values[1], values.last()), ((5, 32), Some(&(40, 0))));

    let before = |node: &str| with_keys(&format!("{node}, {nodes}"));
    let mut rig = Rig::new(
        "arpeggio",
        KEYS_ROUTE,
        &before("{ node = \"arpeggiator\", step = \"100ms\" }"),
    );
    rig.on(60).at(210).off(60).at(400);
    let starts: Vec<_> = rig
        .values()
        .iter()
        .filter(|(_, value)| *value == 32)
        .map(|(at, _)| at / 100)
        .collect();
    // Two short cycles for each note.
    assert_eq!(starts, [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2]);
    assert!(rig.is_idle());

    let mut rig = Rig::new(
        "delay",
        KEYS_ROUTE,
        &before("{ node = \"delay\", time = \"50ms\" }"),
    );
    rig.on(60).at(10).off(60).at(300);
    let values = rig.values();
    assert_eq!((values[0], values.last()), ((50, 0), Some(&(90, 0))));
}

/// The vibrato comes little by little, then stops with the key.
#[test]
fn an_envelope_can_move_its_depth() {
    let patch = r#"
[inputs]
in = "midi"
[outputs]
out = "midi"
[params]
depth = { type = "unipolar", default = 0 }
[[flows]]
from = "in"
through = [{ node = "envelope", attack = "400ms", retrigger = false }]
to = "$depth"
[[flows]]
from = "in"
through = [
  { node = "lfo", period = "40ms", shape = "triangle", type = "bipolar", depth = "$depth", retrigger = false },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
"#;
    let mut rig = Rig::new("vibrato", KEYS_ROUTE, patch);
    rig.on(60).at(410).off(60);
    let values = rig.values();
    let tops: Vec<_> = (0..10)
        .map(|i| {
            let cycle = values.iter().filter(|(at, _)| at / 40 == i);
            cycle.map(|(_, value)| *value).max().unwrap()
        })
        .collect();
    // A quarter of a cycle after its beginning.
    let expected: Vec<_> = (0..10)
        .map(|i| (64.0 + f64::from(10 + 40 * i) / 400.0 * 63.0).round())
        .collect();
    let tops: Vec<_> = tops.into_iter().map(f64::from).collect();
    assert_eq!(tops, expected);
    // No depth, no movement, although the cycle goes on to its end.
    assert_eq!(values.last(), Some(&(410, 64)));
    assert_eq!(rig.at(1000).values(), []);
    assert!(rig.is_idle());
}

#[test]
fn two_keyboards_share_it() {
    let setup = KEYS_ROUTE.replace("from = \"keys\"", "from = [\"keys\", \"desk\"]");
    let patch = with_keys(&format!(
        "{{ node = \"lfo\", {TRIANGLE}, retrigger = false }}, {TO_CC}"
    ));
    let mut rig = Rig::new("two_keyboards", &setup, &patch);
    rig.on(60).at(10).message("desk", &note(60, true));
    rig.at(12).off(60).at(45);
    assert_eq!(rig.values().last(), Some(&(45, 32)));
    rig.message("desk", &note(60, false)).at(300);
    assert_eq!(rig.values().last(), Some(&(80, 0)));
}

#[test]
fn mistakes_with_keys() {
    let load = |name: &str, patch: &str, setup: &str| match load(name, setup, patch) {
        Ok(config) => config.warnings.iter().map(ToString::to_string).collect(),
        Err(errors) => errors,
    };
    let delayed = with_keys(&format!(
        "{{ node = \"lfo\", {TRIANGLE} }}, {{ node = \"delay\", time = \"1s\" }}, {TO_CC}"
    ));
    let errors = load("late_delay", &delayed, KEYS_ROUTE);
    assert!(
        errors[0].contains("node `delay` must come before `lfo`"),
        "{errors:?}"
    );

    let useless = patch(&format!("{TRIANGLE}, retrigger = false"));
    let warnings = load("useless_retrigger", &useless, ROUTE);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("`retrigger` has no effect without `from`"));
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Wait(u64),
    /// The program sleeps for longer than it should.
    Oversleep(u64),
    Knob(u8),
    Shape(u8),
    Scene(bool),
    Clock(RealTime),
    Key(u8, bool),
    Unplug,
    Panic,
}

fn op() -> impl Strategy<Value = Op> {
    let clock = proptest::sample::select(vec![
        RealTime::Clock,
        RealTime::Clock,
        RealTime::Start,
        RealTime::Continue,
        RealTime::Stop,
    ]);
    prop_oneof![
        8 => (0..60u64).prop_map(Op::Wait),
        1 => (0..5000u64).prop_map(Op::Oversleep),
        4 => (0..=127u8).prop_map(Op::Knob),
        2 => (0..=127u8).prop_map(Op::Shape),
        2 => any::<bool>().prop_map(Op::Scene),
        8 => clock.prop_map(Op::Clock),
        8 => (60..63u8, any::<bool>()).prop_map(|(key, down)| Op::Key(key, down)),
        1 => Just(Op::Unplug),
        1 => Just(Op::Panic),
    ]
}

/// Two movements, one of which moves a setting of the other, and the same two
/// with keys. Every setting follows the knob.
const ANY: &str = r#"
[inputs]
knob = "unipolar"
in = "midi"
[outputs]
out = "midi"
[params]
button = { type = "on_off", default = false }
swing = { type = "unipolar", default = 0 }
period = { type = "duration", default = "100ms" }
shape = { type = "selector", options = ["sine", "triangle", "saw", "square", "random", "drift"], default = 0 }
part = { type = "unipolar", default = 0.5 }
depth = { type = "unipolar", default = 1 }
[[flows]]
from = "knob"
through = [{ node = "to_duration", out = ["1ms", "300ms"] }]
to = "$period"
[[flows]]
through = [{ node = "lfo", period = "$period", shape = "$shape", symmetry = "$part", phase = "$part" }]
to = "$depth"
[[flows]]
through = [
  { node = "lfo", period = "1/4", shape = "$shape", symmetry = "$part", phase = "$part", depth = "$depth", type = "bipolar" },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
[[flows]]
from = "in"
through = [{ node = "lfo", period = "$period", shape = "$shape", symmetry = "$part", phase = "$part", retrigger = "$button" }]
to = "$swing"
[[flows]]
from = "in"
through = [
  { node = "delay", time = "10ms" },
  { node = "lfo", period = "$period", shape = "$shape", symmetry = "$part", phase = "$part", depth = "$swing", retrigger = "$button" },
  { node = "mul", with = "knob" },
  { node = "to_cc", cc = 75, channel = 1 },
]
to = "out"
"#;

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, failure_persistence: None, ..ProptestConfig::default() })]

    /// Whatever happens, it gives no useless value, always does the same, and
    /// goes back to rest at the end.
    #[test]
    fn it_always_goes_back_to_rest(ops in prop::collection::vec(op(), 0..60)) {
        let setup = "start = \"one\"\n[clock]\nfrom = \"keys\"\ntempo = \"120bpm\"\n[controls]\nscene = { one = \"back\", two = \"go\" }\n[[scenes.one.routes]]\nuse = \"test\"\ninputs = { knob = \"knob\", in = \"keys\" }\nto = \"synth\"\nparams = { shape = \"wheel\", part = \"knob\", button = \"hold\" }\n[[scenes.two.routes]]\nfrom = \"keys\"\nto = \"other\"\n";
        let run = |name: &str| {
            let mut rig = Rig::new(name, setup, ANY);
            let mut ms = 0;
            for op in &ops {
                match *op {
                    Op::Wait(time) => {
                        ms += time;
                        rig.at(ms);
                    }
                    Op::Oversleep(time) => {
                        ms += time;
                        rig.wake(Duration::from_millis(ms));
                    }
                    Op::Knob(value) => _ = rig.cc(1, value),
                    Op::Shape(value) => _ = rig.cc(5, value).cc(6, value),
                    Op::Scene(one) => {
                        let button = if one { 4 } else { 3 };
                        rig.cc(button, 127).cc(button, 0);
                    }
                    Op::Clock(message) => _ = rig.message("keys", &Message::RealTime(message)),
                    Op::Key(key, down) => _ = rig.message("keys", &note(key, down)),
                    Op::Unplug => {
                        for device in ["desk", "keys"] {
                            let device = rig.router.input(device).unwrap();
                            let mut sent = Vec::new();
                            rig.router
                                .unplug(device, |to, message| sent.push((to, message.clone())));
                            rig.keep(sent);
                        }
                    }
                    Op::Panic => _ = rig.panic(),
                }
            }
            rig.at(ms + 200);
            rig.cc(3, 127);
            rig
        };
        let mut rig = run("any");
        // What the delay holds still goes through, in the old scene.
        rig.at(rig.now + 100);
        prop_assert!(rig.router.next_deadline().is_none());
        let keyed = rig.sent.iter().rev().find_map(|(.., message)| match message {
            Message::ControlChange { number: 75, value, .. } => Some(*value),
            _ => None,
        });
        prop_assert!(keyed.is_none_or(|value| value == 0), "{keyed:?}");
        let values = rig.values();
        prop_assert_eq!(&values, &run("any_again").values());
        prop_assert!(values.iter().all(|(_, value)| *value <= 127));
        prop_assert!(values.last().is_none_or(|(_, value)| *value == 64));
        // The first value in a scene is always sent: it may be the same.
        let same = values.windows(2).filter(|pair| pair[0].1 == pair[1].1).count();
        let scenes = ops.iter().filter(|op| matches!(op, Op::Scene(_))).count();
        prop_assert!(same <= scenes, "{values:?}");
        // One every 5 ms at most, apart from the ends of its lines.
        let moments = 2 * (rig.now / 5 + ops.len() as u64 + 2);
        prop_assert!(values.len() as u64 <= moments, "{}", values.len());
    }
}
