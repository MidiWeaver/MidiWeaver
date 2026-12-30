//! Signals that carry MIDI messages: several flows share what the nodes before
//! them have made.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::{PortId, Router};
use proptest::prelude::*;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
pads = { type = "midi", device = "b" }
desk = { type = "midi", device = "c" }
knob = { type = "cc", source = "desk", channel = 1, cc = 1 }
first = { type = "cc", source = "desk", channel = 1, cc = 4, as = "on_off" }
second = { type = "cc", source = "desk", channel = 1, cc = 5, as = "on_off" }
wheel = { type = "cc", source = "desk", channel = 1, cc = 7, as = "selector" }
soft = { type = "cc", source = "desk", channel = 1, cc = 6, pickup = true }
[outputs]
high = { type = "midi", device = "d" }
low = { type = "midi", device = "e" }
"#;
const PORTS: &str = r#"
[inputs]
keys = { type = "midi", optional = true }
pads = { type = "midi", optional = true }
knob = { type = "unipolar", optional = true }
[outputs]
high = "midi"
low = { type = "midi", optional = true }
"#;
const ROUTE: &str = "use = \"test\"\n\
    inputs = { keys = \"keys\", pads = \"pads\", knob = \"knob\" }\n\
    outputs = { high = \"high\", low = \"low\" }\n";
const CHORD: &str = r#"{ node = "chord", intervals = [0, 4, 7] }"#;
const DOWN: &str = r#"{ node = "transpose", semitones = -12 }"#;

fn route() -> String {
    format!("[[routes]]\n{ROUTE}")
}

/// Two scenes with the same patch.
fn scenes() -> String {
    format!(
        "start = \"a\"\n[controls]\nscene = {{ a = \"first\", b = \"second\" }}\n\
         [[scenes.a.routes]]\n{ROUTE}[[scenes.b.routes]]\n{ROUTE}"
    )
}

fn flow(from: &str, through: &str, to: &str) -> String {
    format!("[[flows]]\nfrom = \"{from}\"\nthrough = [{through}]\nto = \"{to}\"\n")
}

fn patch(signals: &str, flows: &[String]) -> String {
    format!("{PORTS}[signals]\n{signals}\n{}", flows.concat())
}

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str, patch: &str) -> Config {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("midi_signals_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).unwrap()
}

/// A router with a simulated clock, and what it has sent, with the time in ms.
struct Rig {
    router: Router,
    now: u64,
    sent: Vec<(u64, String, Message)>,
}

impl Rig {
    fn new(name: &str, setup: &str, patch: &str) -> Self {
        Self::with(&load(name, setup, patch))
    }

    fn with(config: &Config) -> Self {
        Self {
            router: Router::new(config),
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
        let mut sent = Vec::new();
        action(&mut self.router, &mut |to, message| {
            sent.push((to, message.clone()));
        });
        for (to, message) in sent {
            let to = self.router.output_name(to).to_owned();
            self.sent.push((self.now, to, message));
        }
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

    /// What was sent since the last call, without the time.
    fn sent(&mut self) -> Vec<(String, Message)> {
        self.sent.drain(..).map(|(_, to, m)| (to, m)).collect()
    }

    /// The notes that began on an output since the last call: their time and
    /// their number.
    fn started(&self, output: &str) -> Vec<(u64, u8)> {
        let sent = self.sent.iter().filter(|(_, to, _)| to == output);
        sent.filter_map(|(at, _, message)| match message {
            Message::NoteOn { note, .. } => Some((*at, *note)),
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

fn high(message: Message) -> (String, Message) {
    ("high".into(), message)
}

fn low(message: Message) -> (String, Message) {
    ("low".into(), message)
}

#[test]
fn flows_share_what_a_signal_carries() {
    let flows = [
        flow("notes", "", "high"),
        flow("notes", DOWN, "low"),
        flow("keys", CHORD, "notes"),
    ];
    let mut rig = Rig::new("share", &route(), &patch("notes = \"midi\"", &flows));
    let both = |message: fn(u8) -> Message| {
        let notes = [60, 64, 67].into_iter();
        let sent = notes.flat_map(|note| [high(message(note)), low(message(note - 12))]);
        sent.collect::<Vec<_>>()
    };
    assert_eq!(rig.press(60).sent(), both(on));
    assert_eq!(rig.release(60).sent(), both(off));
}

/// Copies of a random arpeggio would play different notes.
#[test]
fn a_random_arpeggio_is_the_same_everywhere() {
    let arpeggio = r#"{ node = "arpeggiator", step = "100ms", order = "random", octaves = 4 }"#;
    let flows = [
        flow("keys", arpeggio, "notes"),
        flow("notes", "", "high"),
        flow("notes", DOWN, "low"),
    ];
    let mut rig = Rig::new("random", &route(), &patch("notes = \"midi\"", &flows));
    rig.press(60).press(64).press(67).at(3150);
    let notes = rig.started("high");
    assert_eq!(notes.len(), 32);
    let lower: Vec<_> = notes.iter().map(|(at, note)| (*at, note - 12)).collect();
    assert_eq!(rig.started("low"), lower);
    // Both stop with the keys.
    rig.release(60).release(64).release(67).at(5000);
    assert_eq!(rig.started("high").len(), 32);
    let ends = |rig: &Rig, output: &str| {
        let ends = |(_, to, message): &&(u64, String, Message)| {
            to == output && matches!(message, Message::NoteOff { .. })
        };
        rig.sent.iter().filter(ends).count()
    };
    assert_eq!([ends(&rig, "high"), ends(&rig, "low")], [32, 32]);
}

/// A route has one signal, even for several outputs.
#[test]
fn outputs_in_a_list_share_the_arpeggio() {
    let arpeggio = r#"{ node = "arpeggiator", step = "100ms", order = "random", octaves = 4 }"#;
    let flows = [flow("keys", arpeggio, "notes"), flow("notes", "", "high")];
    let setup = "[[routes]]\nuse = \"test\"\ninputs = { keys = \"keys\" }\n\
        outputs = { high = [\"high\", \"low\"] }\n";
    let mut rig = Rig::new("list", setup, &patch("notes = \"midi\"", &flows));
    rig.press(60).press(64).at(2050);
    assert_eq!(rig.started("high").len(), 21);
    assert_eq!(rig.started("high"), rig.started("low"));
}

/// The first flow has played something else than what the settings now say.
#[test]
fn a_note_stops_where_it_was_sent() {
    let flows = [
        flow(
            "keys",
            r#"{ node = "transpose", semitones = "$before" }"#,
            "notes",
        ),
        flow(
            "notes",
            r#"{ node = "transpose", semitones = "$after" }"#,
            "high",
        ),
    ];
    let shift = "{ type = \"selector\", options = [0, 12], default = 0 }";
    let text = patch("notes = \"midi\"", &flows)
        + &format!("[params]\nbefore = {shift}\nafter = {shift}\n");
    let setup = "[[routes]]\nuse = \"test\"\ninputs = { keys = \"keys\" }\n\
        outputs = { high = \"high\" }\nparams = { before = \"wheel\", after = \"wheel\" }\n";
    let mut rig = Rig::new("settings", setup, &text);
    assert_eq!(rig.press(60).sent(), [high(on(60))]);
    assert_eq!(rig.cc(7, 127).sent(), []);
    assert_eq!(rig.press(62).sent(), [high(on(86))]);
    assert_eq!(rig.cc(7, 0).release(60).sent(), [high(off(60))]);
    assert_eq!(rig.release(62).sent(), [high(off(86))]);
}

/// A note that two flows hold in a signal goes on until the last one.
#[test]
fn signals_merge_messages() {
    let flows = [
        flow("keys", "", "notes"),
        flow("pads", "", "notes"),
        flow("notes", "", "high"),
    ];
    let mut rig = Rig::new("merge", &route(), &patch("notes = \"midi\"", &flows));
    assert_eq!(
        rig.press(60).message("pads", &on(60)).sent(),
        [high(on(60)), high(on(60))]
    );
    assert_eq!(rig.release(60).sent(), []);
    // One note off for each note on.
    assert_eq!(
        rig.message("pads", &off(60)).sent(),
        [high(off(60)), high(off(60))]
    );
}

/// The clock goes out once, whatever the ways that lead there.
#[test]
fn the_clock_is_not_doubled() {
    let flows = [
        flow("keys", "", "all"),
        flow("keys", "", "high"),
        flow("all", "", "high"),
        flow("all", "", "low"),
    ];
    let mut rig = Rig::new("clock", &route(), &patch("all = \"midi\"", &flows));
    let tick = Message::RealTime(RealTime::Clock);
    assert_eq!(
        rig.message("keys", &tick).sent(),
        [high(tick.clone()), low(tick.clone())]
    );
    assert_eq!(rig.message("keys", &tick).sent().len(), 2);
}

/// Knobs, envelopes and delays work on both sides.
#[test]
fn everything_can_come_before_or_after() {
    let flows = [
        flow("knob", r#"{ node = "to_cc", cc = 74, channel = 1 }"#, "all"),
        flow("keys", r#"{ node = "delay", time = "10ms" }"#, "all"),
        flow("all", "", "high"),
        flow("all", r#"{ node = "delay", time = "10ms" }"#, "low"),
        flow("all", r#"{ node = "envelope", attack = "5ms" }"#, "level"),
        flow(
            "level",
            r#"{ node = "to_cc", cc = 7, channel = 1 }"#,
            "high",
        ),
    ];
    let signals = "all = \"midi\"\nlevel = \"unipolar\"";
    let mut rig = Rig::new("everything", &route(), &patch(signals, &flows));
    assert_eq!(rig.cc(1, 127).sent(), [high(cc(74, 127))]);
    assert_eq!(rig.at(10).sent(), [low(cc(74, 127))]);
    rig.press(60).at(40);
    let sent = std::mem::take(&mut rig.sent);
    assert_eq!(sent[0], (20, "high".into(), on(60)));
    assert!(sent.contains(&(25, "high".into(), cc(7, 127))), "{sent:?}");
    assert!(sent.contains(&(30, "low".into(), on(60))), "{sent:?}");
}

/// An arpeggio of an arpeggio: at the same instant, the second one hears the note
/// of the first one.
#[test]
fn arpeggios_follow_one_another() {
    let first = r#"{ node = "arpeggiator", step = "100ms", gate = 1 }"#;
    let second = r#"{ node = "arpeggiator", step = "50ms", octaves = 2 }"#;
    let flows = [flow("notes", second, "high"), flow("keys", first, "notes")];
    let mut rig = Rig::new("chain", &route(), &patch("notes = \"midi\"", &flows));
    rig.press(60).press(64).at(199);
    assert_eq!(
        rig.started("high"),
        [(0, 60), (50, 72), (100, 64), (150, 76)]
    );
}

#[test]
fn a_held_arpeggio_stops_when_its_device_is_unplugged() {
    let hold = r#"{ node = "arpeggiator", step = "100ms", hold = true }"#;
    let flows = [
        flow("keys", CHORD, "chords"),
        flow("chords", "", "notes"),
        flow("notes", hold, "high"),
    ];
    let signals = "chords = \"midi\"\nnotes = \"midi\"";
    let mut rig = Rig::new("hold", &route(), &patch(signals, &flows));
    rig.press(60).release(60).at(1050);
    assert_eq!(rig.started("high").len(), 11);
    rig.unplug("keys").at(2000);
    assert_eq!(rig.started("high").len(), 11);
}

/// An LFO that runs by itself stops and starts with its scene in the same way.
#[test]
fn an_lfo_goes_through_a_signal() {
    let lfo = r#"{ node = "lfo", period = "200ms" }, { node = "to_cc", cc = 74, channel = 1 }"#;
    let lfo = |to: &str| format!("[[flows]]\nthrough = [{lfo}]\nto = \"{to}\"\n");
    let direct = patch("", &[flow("keys", "", "low"), lfo("high")]);
    let through = [
        flow("keys", "", "low"),
        flow("wave", "", "high"),
        lfo("wave"),
    ];
    let through = patch("wave = \"midi\"", &through);
    let [direct, through] =
        [("lfo_direct", direct), ("lfo_through", through)].map(|(name, text)| {
            let mut rig = Rig::new(name, &scenes(), &text);
            rig.at(130).cc(5, 127).at(250).cc(5, 0).cc(4, 127).at(500);
            rig.run(|router, send| router.panic(send));
            rig.at(700);
            rig.sent
        });
    assert!(direct.len() > 50);
    assert_eq!(direct, through);
}

#[test]
fn pickup_works_before_a_signal() {
    let flows = [
        flow("knob", r#"{ node = "to_cc", cc = 74, channel = 1 }"#, "all"),
        flow("keys", "", "all"),
        flow("all", "", "high"),
    ];
    let setup = "[[routes]]\nuse = \"test\"\n\
        inputs = { keys = \"keys\", knob = \"soft\" }\noutputs = { high = \"high\" }\n";
    let config = load("pickup", setup, &patch("all = \"midi\"", &flows));
    let warnings = config.warnings.iter().map(ToString::to_string);
    assert!(!warnings.into_iter().any(|text| text.contains("`pickup`")));
    let mut rig = Rig::with(&config);
    assert_eq!(rig.message("keys", &cc(74, 64)).sent().len(), 1);
    // It waits until it reaches 64.
    assert_eq!(rig.cc(6, 10).cc(6, 40).sent(), []);
    assert_eq!(rig.cc(6, 70).sent(), [high(cc(74, 70))]);
}

#[derive(Clone, Debug)]
enum Op {
    Play(usize, Message),
    Turn(u8, u8),
    Unplug(usize),
    Panic,
    Wait(u64),
}

const KEYBOARDS: [&str; 2] = ["keys", "pads"];

fn op() -> impl Strategy<Value = Op> {
    // Few notes, so that chords share some.
    let note = proptest::sample::select(&[0, 60, 64, 67, 71, 120, 127][..]);
    let key = (0..2usize, 1..=2u8, note);
    let device = 0..2usize;
    prop_oneof![
        8 => (key.clone(), 1..=127u8).prop_map(|((input, channel, note), velocity)| {
            Op::Play(input, Message::NoteOn { channel, note, velocity })
        }),
        8 => (key.clone(), 0..=127u8).prop_map(|((input, channel, note), velocity)| {
            Op::Play(input, Message::NoteOff { channel, note, velocity })
        }),
        1 => key.prop_map(|(input, channel, note)| {
            Op::Play(input, Message::PolyPressure { channel, note, value: 50 })
        }),
        // Only one device has a pedal and a wheel: with two, a signal gives those
        // of the last one that moved.
        2 => proptest::sample::select(&[0, 127][..]).prop_map(|value| Op::Play(0, cc(64, value))),
        2 => proptest::sample::select(&[0, 100][..])
            .prop_map(|value| Op::Play(0, Message::PitchBend { channel: 1, value })),
        1 => device.clone().prop_map(|input| {
            Op::Play(input, Message::RealTime(RealTime::Clock))
        }),
        2 => (4..=5u8, proptest::sample::select(&[0, 127][..]))
            .prop_map(|(number, value)| Op::Turn(number, value)),
        2 => (0..=127u8).prop_map(|value| Op::Turn(1, value)),
        1 => device.prop_map(Op::Unplug),
        1 => Just(Op::Panic),
        4 => (0..=70u64).prop_map(Op::Wait),
    ]
}

impl Rig {
    fn play(&mut self, op: &Op) {
        match op {
            Op::Play(input, message) => _ = self.message(KEYBOARDS[*input], message),
            Op::Turn(number, value) => _ = self.cc(*number, *value),
            Op::Unplug(input) => _ = self.unplug(KEYBOARDS[*input]),
            Op::Panic => self.run(|router, send| router.panic(send)),
            Op::Wait(ms) => _ = self.at(self.now + ms),
        }
    }
}

/// The same patch without signals, then with some.
fn both_ways() -> [String; 2] {
    let chord_down = format!("{CHORD}, {DOWN}");
    let direct = [
        flow("keys", CHORD, "high"),
        flow("pads", "", "high"),
        flow("keys", &chord_down, "low"),
        flow("pads", DOWN, "low"),
    ];
    let through = [
        flow("all", "", "high"),
        flow("all", DOWN, "low"),
        flow("chords", "", "all"),
        flow("pads", "", "all"),
        flow("keys", CHORD, "chords"),
    ];
    [
        format!("{PORTS}{}", direct.concat()),
        patch("all = \"midi\"\nchords = \"midi\"", &through),
    ]
}

/// Everything that can hold a note, one after the other.
fn everything() -> String {
    let flows = [
        flow(
            "keys",
            r#"{ node = "arpeggiator", step = "20ms", order = "random", octaves = 2, gate = "$gate" }"#,
            "steps",
        ),
        flow("pads", CHORD, "steps"),
        flow(
            "steps",
            r#"{ node = "delay", time = "15ms" }, { node = "chord", intervals = [0, 7] }"#,
            "late",
        ),
        flow("steps", "", "high"),
        flow(
            "late",
            r#"{ node = "velocity", out = [0, "$gate"] }"#,
            "high",
        ),
        flow(
            "late",
            r#"{ node = "arpeggiator", step = "7ms" }, { node = "delay", time = "3ms" }"#,
            "low",
        ),
    ];
    patch("steps = \"midi\"\nlate = \"midi\"", &flows)
        + "[params]\ngate = { type = \"unipolar\", default = 0.5 }\n"
        + &flow("knob", "", "$gate")
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, ..ProptestConfig::default() })]

    /// A signal changes nothing to what a patch sends, with two scenes.
    #[test]
    fn signals_are_transparent(ops in proptest::collection::vec(op(), 0..60)) {
        static CONFIGS: OnceLock<[Config; 2]> = OnceLock::new();
        let configs = CONFIGS.get_or_init(|| {
            let [direct, through] = both_ways();
            [load("direct", &scenes(), &direct), load("through", &scenes(), &through)]
        });
        let mut rigs = configs.each_ref().map(Rig::with);
        for op in ops {
            let [direct, through] = rigs.each_mut().map(|rig| {
                rig.play(&op);
                let mut sent = rig.sent();
                // The messages of one event may come in another order.
                sent.sort_by_key(|message| format!("{message:?}"));
                sent
            });
            // The same pedal can be released twice, once by each scene.
            let state = |sent: &[(String, Message)]| {
                let mut state = sent.to_vec();
                if let Op::Unplug(_) = op {
                    state.dedup_by(|a, b| {
                        a == b && !matches!(a.1, Message::NoteOff { .. })
                    });
                }
                state
            };
            let (direct, through) = (state(&direct), state(&through));
            prop_assert_eq!(direct, through, "after {:?}", op);
        }
    }

    /// Nothing sounds any more once every key is up.
    #[test]
    fn no_note_is_stuck(ops in proptest::collection::vec(op(), 0..60)) {
        static CONFIG: OnceLock<Config> = OnceLock::new();
        let mut rig = Rig::with(CONFIG.get_or_init(|| load("stuck", &scenes(), &everything())));
        let mut down: Vec<(usize, u8, u8)> = Vec::new();
        for op in ops {
            rig.play(&op);
            if let Op::Play(input, Message::NoteOn { channel, note, .. }) = op {
                down.push((input, channel, note));
            }
        }
        for (input, channel, note) in down {
            let message = Message::NoteOff { channel, note, velocity: 0 };
            rig.message(KEYBOARDS[input], &message);
        }
        rig.at(rig.now + 500);
        // There may be fewer note offs than note ons: there is a limit.
        let mut sounding = BTreeSet::new();
        for (_, to, message) in &rig.sent {
            match *message {
                Message::NoteOn { channel, note, .. } => _ = sounding.insert((to, channel, note)),
                Message::NoteOff { channel, note, .. } => {
                    sounding.remove(&(to, channel, note));
                }
                _ => {}
            }
        }
        prop_assert!(sounding.is_empty(), "{:?}", sounding);
        // The arpeggios have stopped too.
        prop_assert_eq!(rig.router.next_deadline(), None);
    }
}
