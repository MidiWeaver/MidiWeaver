//! The `arpeggiator` node.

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
pads = { type = "midi", device = "b" }
desk = { type = "midi", device = "c" }
drums = { type = "midi", device = "d" }
knob = { type = "cc", source = "desk", channel = 1, cc = 1 }
choice = { type = "program", source = "desk", channel = 1 }
play = { type = "cc", source = "desk", channel = 1, cc = 2, as = "on_off" }
go = { type = "cc", source = "desk", channel = 1, cc = 3, as = "on_off" }
back = { type = "cc", source = "desk", channel = 1, cc = 4, as = "on_off" }
latch = { type = "cc", source = "desk", channel = 1, cc = 5, as = "on_off", toggle = true }
pedal = { type = "cc", source = "keys", channel = 1, cc = 64 }
wheel = { type = "cc", source = "desk", channel = 1, cc = 6, right = 65, left = 63, as = "selector" }
[outputs]
synth = { type = "midi", device = "e" }
other = { type = "midi", device = "f" }
"#;
const ROUTE: &str = "[[routes]]\nuse = \"test\"\ninputs = { in = \"keys\" }\nto = \"synth\"\n";
const FOLLOWED: &str = "[clock]\nfrom = \"drums\"\ntempo = \"100bpm\"\n";
/// Each step lasts 100 ms, half of which sounds.
const ARP: &str = r#"{ node = "arpeggiator", step = "100ms" }"#;

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("arpeggiator_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

fn patch(through: &str) -> String {
    format!(
        r#"
[inputs]
in = "midi"
[outputs]
out = "midi"
[[flows]]
from = "in"
through = [{through}]
to = "out"
"#
    )
}

/// A patch whose parameter `x` a control gives.
fn live(param: &str, control: &str, arpeggiator: &str) -> (String, String) {
    let patch = patch(arpeggiator);
    let setup = ROUTE.replace("to = ", &format!("params = {{ x = \"{control}\" }}\nto = "));
    (setup, format!("{patch}\n[params]\nx = {param}\n"))
}

type Sent = Vec<(u64, u8, Option<u8>)>;

/// A router with a simulated clock, and what it has sent, with the time in µs.
struct Rig {
    router: Router,
    now: u64,
    sent: Vec<(u64, PortId, Message)>,
}

fn micros(time: Duration) -> u64 {
    time.as_micros().try_into().unwrap()
}

impl Rig {
    fn new(name: &str, setup: &str, patch: &str) -> Self {
        Self {
            router: Router::new(&load(name, setup, patch).unwrap()),
            now: 0,
            sent: Vec::new(),
        }
    }

    fn at_micros(&mut self, end: u64) -> &mut Self {
        let end_time = Duration::from_micros(end);
        while let Some(now) = self
            .router
            .next_deadline()
            .filter(|deadline| *deadline <= end_time)
        {
            let sent = &mut self.sent;
            self.router.poll(now, |to, message| {
                sent.push((micros(now), to, message.clone()));
            });
        }
        self.now = end;
        self.router
            .poll(end_time, |_, message| panic!("{message:?} is late"));
        self
    }

    fn at(&mut self, ms: u64) -> &mut Self {
        self.at_micros(ms * 1000)
    }

    fn message(&mut self, from: &str, message: &Message) -> &mut Self {
        let input = self.router.input(from).unwrap();
        let (now, sent) = (self.now, &mut self.sent);
        self.router.handle(input, message, |to, message| {
            sent.push((now, to, message.clone()));
        });
        self
    }

    fn unplug(&mut self, input: &str) -> &mut Self {
        let input = self.router.input(input).unwrap();
        let (now, sent) = (self.now, &mut self.sent);
        self.router.unplug(input, |to, message| {
            sent.push((now, to, message.clone()));
        });
        self
    }

    fn on(&mut self, note: u8) -> &mut Self {
        self.message("keys", &on(note, 100))
    }

    fn off(&mut self, note: u8) -> &mut Self {
        self.message("keys", &off(note))
    }

    /// Presses a button.
    fn press(&mut self, number: u8) -> &mut Self {
        self.message("desk", &cc(number, 127))
            .message("desk", &cc(number, 0))
    }

    fn real_time(&mut self, message: RealTime) -> &mut Self {
        self.message("drums", &Message::RealTime(message))
    }

    /// `count` ticks of 25 ms, the first one at once: a beat lasts 600 ms.
    fn ticks(&mut self, count: u64) -> &mut Self {
        let start = self.now;
        for i in 0..count {
            self.at_micros(start + i * 25_000)
                .real_time(RealTime::Clock);
        }
        self.at_micros(start + count * 25_000)
    }

    /// The notes sent to `synth` since the last call: the time in ms, the note,
    /// and its velocity when it starts.
    fn notes(&mut self) -> Sent {
        let synth = self.router.output("synth").unwrap();
        let sent = std::mem::take(&mut self.sent).into_iter();
        sent.filter(|(_, to, _)| *to == synth)
            .filter_map(|(at, _, message)| match message {
                Message::NoteOn { note, velocity, .. } => Some((at / 1000, note, Some(velocity))),
                Message::NoteOff { note, .. } => Some((at / 1000, note, None)),
                _ => None,
            })
            .collect()
    }

    /// Only the starts.
    fn starts(&mut self) -> Vec<(u64, u8)> {
        let notes = self.notes().into_iter();
        notes
            .filter_map(|(at, note, velocity)| velocity.map(|_| (at, note)))
            .collect()
    }

    fn played(&mut self) -> Vec<u8> {
        self.starts().into_iter().map(|(_, note)| note).collect()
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

const fn cc(number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel: 1,
        number,
        value,
    }
}

#[test]
fn a_held_key_repeats() {
    let mut rig = Rig::new("one_key", ROUTE, &patch(ARP));
    rig.at(10).on(60).at(250).off(60).at(1000);
    assert_eq!(
        rig.notes(),
        [
            (10, 60, Some(100)),
            (60, 60, None),
            (110, 60, Some(100)),
            (160, 60, None),
            // The key goes up, and the note keeps its length.
            (210, 60, Some(100)),
            (260, 60, None),
        ]
    );
    assert_eq!(rig.router.next_deadline(), None);
}

/// Every order, from the keys G3, C3 and E4 pressed in this order.
#[test]
fn orders() {
    let (c, g, e) = (48, 55, 64);
    for (order, octaves, expected) in [
        ("up", 1, vec![c, g, e, c, g, e]),
        ("down", 1, vec![e, g, c, e, g, c]),
        ("up_down", 1, vec![c, g, e, g, c, g]),
        ("up_down_twice", 1, vec![c, g, e, e, g, c, c, g]),
        ("played", 1, vec![g, c, e, g, c, e]),
        // All the notes from the lowest to the highest, not one octave after
        // the other.
        ("up", 2, vec![c, g, c + 12, e, g + 12, e + 12, c]),
        ("down", 2, vec![e + 12, g + 12, e, c + 12, g, c, e + 12]),
        ("played", 2, vec![g, c, e, g + 12, c + 12, e + 12, g]),
        ("up", 3, vec![c, g, c + 12, e, g + 12, c + 24, e + 12]),
    ] {
        let name = format!("order_{order}_{octaves}");
        let nodes = format!(
            r#"{{ node = "chord", intervals = [0, -7, 9] }},
            {{ node = "arpeggiator", step = "100ms", order = "{order}", octaves = {octaves} }}"#
        );
        let mut rig = Rig::new(&name, ROUTE, &patch(&nodes));
        rig.on(g).at(expected.len() as u64 * 100 - 1);
        assert_eq!(rig.played(), expected, "{name}");
    }
}

#[test]
fn up_down_over_two_octaves() {
    let nodes = r#"{ node = "chord", intervals = [0, 4, 7] },
        { node = "arpeggiator", step = "100ms", order = "up_down", octaves = 2 }"#;
    let mut rig = Rig::new("up_down_octaves", ROUTE, &patch(nodes));
    rig.on(48).at(1199);
    assert_eq!(
        rig.played(),
        [48, 52, 55, 60, 64, 67, 64, 60, 55, 52, 48, 52]
    );
}

#[test]
fn orders_with_few_notes() {
    for order in ["up_down", "up_down_twice", "random", "down", "played"] {
        let nodes = format!(r#"{{ node = "arpeggiator", step = "100ms", order = "{order}" }}"#);
        let mut rig = Rig::new(&format!("few_{order}"), ROUTE, &patch(&nodes));
        rig.on(60).at(350);
        assert_eq!(rig.played(), [60; 4], "{order}");
    }
    let nodes = r#"{ node = "chord", intervals = [0, 4] },
        { node = "arpeggiator", step = "100ms", order = "up_down" }"#;
    let mut rig = Rig::new("few_two", ROUTE, &patch(nodes));
    rig.on(60).at(450);
    assert_eq!(rig.played(), [60, 64, 60, 64, 60]);
}

#[test]
fn a_note_obtained_twice_is_played_once() {
    for order in ["up", "played"] {
        let nodes = format!(
            r#"{{ node = "chord", intervals = [0, 12] }},
            {{ node = "arpeggiator", step = "100ms", octaves = 2, order = "{order}" }}"#
        );
        let mut rig = Rig::new(&format!("twice_{order}"), ROUTE, &patch(&nodes));
        rig.on(48).at(350);
        assert_eq!(rig.played(), [48, 60, 72, 48], "{order}");
    }
}

/// The highest notes do not exist: they leave no silence.
#[test]
fn octaves_stop_at_the_highest_note() {
    let nodes = r#"{ node = "arpeggiator", step = "100ms", octaves = 4 }"#;
    let mut rig = Rig::new("highest", ROUTE, &patch(nodes));
    rig.on(110).at(350);
    assert_eq!(rig.played(), [110, 122, 110, 122]);
}

#[test]
fn random_never_repeats_a_note() {
    let nodes = r#"{ node = "chord", intervals = [0, 4, 7] },
        { node = "arpeggiator", step = "100ms", order = "random", octaves = 2 }"#;
    let play = |name| {
        let mut rig = Rig::new(name, ROUTE, &patch(nodes));
        rig.on(48).at(19_950);
        rig.played()
    };
    let played = play("random");
    assert_eq!(played.len(), 200);
    assert!(played.windows(2).all(|pair| pair[0] != pair[1]));
    for note in [48, 52, 55, 60, 64, 67] {
        let count = played.iter().filter(|played| **played == note).count();
        assert!((15..=55).contains(&count), "{note} comes {count} times");
    }
    // The same events always give the same result.
    assert_eq!(play("random_again"), played);
}

#[test]
fn chord_plays_all_the_notes() {
    let nodes = r#"{ node = "chord", intervals = [0, 4] },
        { node = "arpeggiator", step = "100ms", order = "chord", octaves = 2 }"#;
    let mut rig = Rig::new("chord", ROUTE, &patch(nodes));
    rig.on(60).at(110).off(60).at(1000);
    let once = |at: u64| {
        let starts = [60, 64, 72, 76].map(|note| (at, note, Some(100)));
        let ends = [60, 64, 72, 76].map(|note| (at + 50, note, None));
        [starts, ends].concat()
    };
    assert_eq!(rig.notes(), [once(0), once(100)].concat());
}

/// The next note is counted from the one just played.
#[test]
fn it_goes_on_when_the_chord_changes() {
    let mut rig = Rig::new("change", ROUTE, &patch(ARP));
    rig.on(60).on(64).on(67).at(150);
    assert_eq!(rig.played(), [60, 64]);
    // All keys go up, so this is a new arpeggio.
    rig.off(60).off(64).off(67).on(59).on(65).on(69);
    assert_eq!(rig.played(), [59]);
    rig.at(300);
    assert_eq!(rig.played(), [65]);
    // 66 is the first one above 65, which is not there any more.
    rig.on(66).off(65).at(650);
    assert_eq!(rig.played(), [66, 69, 59, 66]);
}

#[test]
fn each_note_has_the_velocity_of_its_key() {
    let nodes = r#"{ node = "arpeggiator", step = "100ms", octaves = 2 }"#;
    let mut rig = Rig::new("velocity", ROUTE, &patch(nodes));
    rig.message("keys", &on(60, 20))
        .message("keys", &on(64, 90))
        .at(310);
    let velocities: Vec<_> = rig.notes().iter().filter_map(|(_, _, v)| *v).collect();
    assert_eq!(velocities, [20, 90, 20, 90]);
}

#[test]
fn gates() {
    for (gate, expected) in [
        ("0", vec![(0, true), (5, false), (100, true), (105, false)]),
        (
            "0.25",
            vec![(0, true), (25, false), (100, true), (125, false)],
        ),
        // A note ends before the next one begins.
        (
            "1",
            vec![(0, true), (100, false), (100, true), (200, false)],
        ),
    ] {
        let nodes = format!(r#"{{ node = "arpeggiator", step = "100ms", gate = {gate} }}"#);
        let mut rig = Rig::new(&format!("gate_{gate}"), ROUTE, &patch(&nodes));
        rig.on(60).at(110).off(60).at(500);
        let notes = rig.notes().into_iter();
        let notes: Vec<_> = notes.map(|(at, _, v)| (at, v.is_some())).collect();
        assert_eq!(notes, expected, "{gate}");
    }
}

#[test]
fn the_rest_passes() {
    let mut rig = Rig::new("rest", ROUTE, &patch(ARP));
    let bend = Message::PitchBend {
        channel: 1,
        value: 100,
    };
    let others = [cc(64, 127), cc(74, 3), bend];
    rig.on(60);
    rig.sent.clear();
    for message in &others {
        rig.message("keys", message);
    }
    let sent: Vec<_> = rig.sent.iter().map(|(_, _, message)| message).collect();
    assert_eq!(sent, others.iter().collect::<Vec<_>>());
    // The release of a key that was down before the start has nothing to stop.
    rig.sent.clear();
    rig.off(61);
    assert!(rig.sent.is_empty());
}

#[test]
fn a_key_pressed_again_starts_at_once() {
    let nodes = r#"{ node = "arpeggiator", step = "1s", gate = 1 }"#;
    let mut rig = Rig::new("again", ROUTE, &patch(nodes));
    rig.on(60)
        .at(100)
        .off(60)
        .at(200)
        .on(62)
        .at(300)
        .off(62)
        .at(5000);
    assert_eq!(
        rig.notes(),
        [
            (0, 60, Some(100)),
            // Only one step sounds at a time.
            (200, 60, None),
            (200, 62, Some(100)),
            (1200, 62, None),
        ]
    );
}

/// The steps are counted from Start, not from the key.
#[test]
fn steps_fall_on_the_clock() {
    for (step, expected) in [
        ("1/16", vec![150, 300, 450, 600]),
        ("1/8", vec![300, 600]),
        ("1/8t", vec![200, 400, 600]),
        ("1/8.", vec![450]),
        ("1/4", vec![600]),
        // Not on the clock.
        ("150ms", vec![110, 260, 410, 560]),
    ] {
        let name = format!("clock_{}", step.replace(['/', '.'], "_"));
        let nodes = format!(r#"{{ node = "arpeggiator", step = "{step}" }}"#);
        let mut rig = Rig::new(&name, &format!("{FOLLOWED}{ROUTE}"), &patch(&nodes));
        rig.real_time(RealTime::Start).ticks(4);
        rig.at(100).real_time(RealTime::Clock);
        rig.at(110).on(60).at(125).ticks(20);
        let starts: Vec<_> = rig.starts().into_iter().map(|(at, _)| at).collect();
        assert_eq!(starts, expected, "{step}");
    }
}

/// Three steps in two ticks: 16.67 ms each.
#[test]
fn steps_can_fall_between_two_ticks() {
    let nodes = r#"{ node = "arpeggiator", step = "1/64" }"#;
    let setup = format!("{FOLLOWED}{ROUTE}");
    let mut rig = Rig::new("between", &setup, &patch(nodes));
    // The clock gives its tempo first.
    rig.ticks(24).real_time(RealTime::Start).on(60).ticks(4);
    let starts: Vec<_> = rig.starts().into_iter().map(|(at, _)| at).collect();
    assert_eq!(starts, [600, 637, 675]);
}

/// A key pressed exactly on a tick plays there.
#[test]
fn a_key_can_be_on_time() {
    let nodes = r#"{ node = "arpeggiator", step = "1/16" }"#;
    let setup = format!("{FOLLOWED}{ROUTE}");
    let mut rig = Rig::new("on_time", &setup, &patch(nodes));
    rig.real_time(RealTime::Start).ticks(6);
    rig.real_time(RealTime::Clock).on(60);
    assert_eq!(rig.starts(), [(150, 60)]);
}

/// Locked to the ticks, even when they are not regular.
#[test]
fn the_clock_can_change_its_tempo() {
    let nodes = r#"{ node = "arpeggiator", step = "1/16", gate = 1 }"#;
    let setup = format!("{FOLLOWED}{ROUTE}");
    let mut rig = Rig::new("tempo", &setup, &patch(nodes));
    rig.real_time(RealTime::Start).on(60);
    let mut at = 0;
    let mut expected = Vec::new();
    for (tick, interval) in [20, 25, 30, 22, 27, 35, 40, 15]
        .iter()
        .cycle()
        .take(30)
        .enumerate()
    {
        if tick % 6 == 0 {
            expected.push((at, 60));
        }
        rig.at(at).real_time(RealTime::Clock);
        at += interval;
    }
    assert_eq!(rig.starts(), expected);
}

#[test]
fn start_begins_the_arpeggio_again() {
    let nodes = r#"{ node = "arpeggiator", step = "1/16" }"#;
    let setup = format!("{FOLLOWED}{ROUTE}");
    let mut rig = Rig::new("start", &setup, &patch(nodes));
    // The clock does not play: the steps are counted from the key.
    rig.at(10).on(60).on(64).on(67).at(200);
    assert_eq!(rig.starts(), [(10, 60), (160, 64)]);
    rig.real_time(RealTime::Start).at(210).ticks(12);
    assert_eq!(rig.starts(), [(210, 60), (360, 64)]);
    // The last tick was at 485, and the last step at 360. It goes on alone.
    rig.real_time(RealTime::Stop).at(700);
    assert_eq!(rig.starts(), [(510, 67), (660, 60)]);
    // From where it stopped, 12 ticks after Start.
    rig.real_time(RealTime::Continue).at(710).ticks(7);
    assert_eq!(rig.starts(), [(710, 64), (860, 67)]);
}

#[test]
fn the_position_in_the_song_moves_the_steps() {
    let nodes = r#"{ node = "arpeggiator", step = "1/4" }"#;
    let setup = format!("{FOLLOWED}{ROUTE}");
    let mut rig = Rig::new("position", &setup, &patch(nodes));
    // Three sixteenth notes after a beat.
    rig.message("drums", &Message::SongPosition { beats: 7 })
        .real_time(RealTime::Continue)
        .on(60)
        .ticks(30);
    assert_eq!(rig.starts(), [(150, 60)]);
}

#[test]
fn the_clock_can_disappear() {
    let nodes = r#"{ node = "arpeggiator", step = "1/16" }"#;
    let setup = format!("{FOLLOWED}{ROUTE}");
    let mut rig = Rig::new("lost_clock", &setup, &patch(nodes));
    rig.real_time(RealTime::Start).on(60).ticks(2);
    assert_eq!(rig.starts(), [(0, 60)]);
    rig.unplug("drums").at(400);
    assert_eq!(rig.starts(), [(150, 60), (300, 60)]);
}

#[test]
fn steps_fall_on_our_own_clock() {
    let nodes = r#"{ node = "arpeggiator", step = "1/16" }"#;
    let clock = "[clock]\ntempo = \"100bpm\"\nto = [\"other\"]\nplay = \"play\"\n";
    let mut rig = Rig::new("own_clock", &format!("{clock}{ROUTE}"), &patch(nodes));
    rig.at(10).on(60).at(170);
    assert_eq!(rig.starts(), [(10, 60), (160, 60)]);
    // The first tick after Start is at 175 ms.
    rig.press(2).at(180);
    assert_eq!(rig.starts(), [(175, 60)]);
    rig.off(60).at(200).on(62).at(480);
    assert_eq!(rig.starts(), [(325, 62), (475, 62)]);
    // Stop.
    rig.press(2).off(62).at(500).on(64).at(700);
    assert_eq!(rig.starts(), [(500, 64), (650, 64)]);
}

/// Without outputs, our own clock does not tick, so nothing can follow it.
#[test]
fn a_clock_without_outputs_blocks_nothing() {
    let nodes = r#"{ node = "arpeggiator", step = "1/16" }"#;
    let clock = "[clock]\ntempo = \"100bpm\"\nplay = \"play\"\n";
    let mut rig = Rig::new("no_output", &format!("{clock}{ROUTE}"), &patch(nodes));
    rig.press(2).at(10).on(60).at(170);
    assert_eq!(rig.starts(), [(10, 60), (160, 60)]);
}

/// A change counts from the next step.
#[test]
fn step_follows_a_control() {
    let param = r#"{ type = "selector", options = ["100ms", "50ms"], default = 0 }"#;
    let (setup, patch) = live(param, "choice", r#"{ node = "arpeggiator", step = "$x" }"#);
    let mut rig = Rig::new("live_step", &setup, &patch);
    let faster = Message::ProgramChange {
        channel: 1,
        number: 1,
    };
    rig.on(60).at(110).message("desk", &faster).at(290);
    assert_eq!(rig.starts(), [(0, 60), (100, 60), (200, 60), (250, 60)]);
}

#[test]
fn step_follows_a_flow() {
    let patch = r#"
[inputs]
in = "midi"
turn = "unipolar"
[outputs]
out = "midi"
[params]
step = { type = "duration", default = "100ms" }
[[flows]]
from = "turn"
through = [{ node = "to_duration", out = ["1ms", "1s"] }]
to = "$step"
[[flows]]
from = "in"
through = [{ node = "arpeggiator", step = "$step" }]
to = "out"
"#;
    let setup = ROUTE.replace("in = \"keys\"", "in = \"keys\", turn = \"knob\"");
    let mut rig = Rig::new("flow_step", &setup, patch);
    rig.on(60).at(10).message("desk", &cc(1, 0)).at(112);
    // Never less than 5 ms.
    assert_eq!(rig.starts(), [(0, 60), (100, 60), (105, 60), (110, 60)]);
}

#[test]
fn order_and_octaves_follow_a_selector() {
    let second = Message::ProgramChange {
        channel: 1,
        number: 1,
    };
    let order = r#"{ type = "selector", options = ["up", "down"], default = 0 }"#;
    let octaves = r#"{ type = "selector", options = [1, 2], default = 0 }"#;
    for (key, param, expected) in [
        ("order", order, [60, 64, 60, 67]),
        ("octaves", octaves, [60, 64, 67, 72]),
    ] {
        let nodes = format!(
            r#"{{ node = "chord", intervals = [0, 4, 7] }},
            {{ node = "arpeggiator", step = "100ms", {key} = "$x" }}"#
        );
        let (setup, patch) = live(param, "choice", &nodes);
        let mut rig = Rig::new(&format!("live_{key}"), &setup, &patch);
        rig.on(60).at(110).message("desk", &second).at(310);
        assert_eq!(rig.played(), expected, "{key}");
    }
}

#[test]
fn gate_follows_a_control() {
    let param = r#"{ type = "unipolar", default = 0.5 }"#;
    let (setup, patch) = live(
        param,
        "knob",
        r#"{ node = "arpeggiator", step = "100ms", gate = "$x" }"#,
    );
    let mut rig = Rig::new("live_gate", &setup, &patch);
    rig.on(60)
        .at(10)
        .message("desk", &cc(1, 127))
        .at(110)
        .off(60)
        .at(500);
    let ends: Vec<_> = rig.notes().into_iter().filter(|n| n.2.is_none()).collect();
    assert_eq!(ends, [(50, 60, None), (200, 60, None)]);
}

const TWO: &str =
    "[[routes]]\nuse = \"test\"\ninputs = { in = [\"keys\", \"pads\"] }\nto = \"synth\"\n";

/// Two devices in one route share an arpeggio; two routes have one each.
#[test]
fn devices_can_share_an_arpeggio() {
    let mut rig = Rig::new("shared", TWO, &patch(ARP));
    rig.on(60).message("pads", &on(64, 50)).at(250);
    assert_eq!(rig.starts(), [(0, 60), (100, 64), (200, 60)]);
    // The other keys go on.
    rig.unplug("keys").at(450);
    assert_eq!(rig.starts(), [(300, 64), (400, 64)]);
    // The last one stops at once.
    rig.notes();
    rig.unplug("pads");
    assert_eq!(rig.router.next_deadline(), None);

    let setup = format!("{ROUTE}{}", ROUTE.replace("keys", "pads"));
    let mut rig = Rig::new("apart", &setup, &patch(ARP));
    rig.on(60).message("pads", &on(64, 50)).at(150);
    assert_eq!(rig.starts(), [(0, 60), (0, 64), (100, 60), (100, 64)]);
}

#[test]
fn unplugging_stops_the_note() {
    let nodes = format!("{ARP}, {{ node = \"delay\", time = \"500ms\" }}");
    let mut rig = Rig::new("unplug", ROUTE, &patch(&nodes));
    rig.on(60).at(510).unplug("keys").at(2000);
    assert_eq!(rig.notes(), [(500, 60, Some(100)), (510, 60, None)]);
}

/// Each output has its own notes, but they are the same.
#[test]
fn several_outputs_play_together() {
    let nodes = r#"{ node = "chord", intervals = [0, 4, 7] },
        { node = "arpeggiator", step = "100ms", order = "random" }"#;
    let setup = ROUTE.replace("\"synth\"", "[\"synth\", \"other\"]");
    let mut rig = Rig::new("outputs", &setup, &patch(nodes));
    rig.on(60).at(2000);
    let synth = rig.router.output("synth").unwrap();
    let (first, second): (Vec<_>, Vec<_>) = std::mem::take(&mut rig.sent)
        .into_iter()
        .partition(|(_, to, _)| *to == synth);
    let messages = |sent: Vec<(u64, PortId, Message)>| {
        let sent = sent.into_iter();
        sent.map(|(at, _, message)| (at, message))
            .collect::<Vec<_>>()
    };
    assert_eq!(first.len(), 41);
    assert_eq!(messages(first), messages(second));
}

#[test]
fn panic_stops_everything() {
    let mut rig = Rig::new("panic", ROUTE, &patch(ARP));
    rig.on(60).at(110);
    rig.notes();
    let sent = &mut rig.sent;
    rig.router
        .panic(|to, message| sent.push((110_000, to, message.clone())));
    assert_eq!(rig.notes(), [(110, 60, None)]);
    rig.at(1000).off(60);
    assert!(rig.sent.is_empty());
    rig.on(62);
    assert_eq!(rig.played(), [62]);
}

fn scenes(second: &str) -> String {
    let route = |scene: &str, name: &str| {
        ROUTE
            .replace("[[routes]]", &format!("[[scenes.{scene}.routes]]"))
            .replace("\"test\"", &format!("\"{name}\""))
    };
    format!(
        "start = \"one\"\n[controls]\nscene = {{ one = \"back\", two = \"go\" }}\n{}{}",
        route("one", "test"),
        route("two", second)
    )
}

#[test]
fn a_scene_change_stops_the_arpeggio() {
    let mut rig = Rig::new("scene", &scenes("thru"), &patch(ARP));
    rig.on(60).at(110).press(3).at(500);
    let mut expected = vec![(0, 60, Some(100)), (50, 60, None)];
    expected.extend([(100, 60, Some(100)), (150, 60, None)]);
    assert_eq!(rig.notes(), expected);
    // The release of the key belongs to the first scene, also once it is back.
    rig.press(4).at(700).press(3).off(60).at(900);
    assert!(rig.notes().is_empty());
    rig.press(4).on(62).at(950);
    assert_eq!(rig.played(), [62]);
}

/// One key gives a whole arpeggio, which stays in the scale.
#[test]
fn nodes_before_and_after() {
    let nodes = r#"{ node = "chord", intervals = [0, 4, 7] },
        { node = "scale", root = 0, intervals = [0, 2, 4, 5, 7, 9, 11] },
        { node = "arpeggiator", step = "100ms" },
        { node = "transpose", semitones = 12 },
        { node = "velocity", out = [0.5, 0.5] }"#;
    let mut rig = Rig::new("nodes", ROUTE, &patch(nodes));
    rig.on(62).at(250);
    let notes = rig.notes().into_iter();
    let starts: Vec<_> = notes.filter_map(|(_, note, v)| Some((note, v?))).collect();
    // D, F and A: F sharp is not in the scale.
    assert_eq!(starts, [(74, 64), (77, 64), (81, 64)]);
}

#[test]
fn an_arpeggio_can_have_an_echo() {
    let nodes = format!("{ARP}, {{ node = \"delay\", time = \"30ms\" }}");
    let mut rig = Rig::new("echo", ROUTE, &patch(&nodes));
    rig.on(60).at(110).off(60).at(1000);
    assert_eq!(
        rig.notes(),
        [
            (30, 60, Some(100)),
            (80, 60, None),
            (130, 60, Some(100)),
            (180, 60, None),
        ]
    );
}

#[test]
fn an_arpeggio_can_be_late() {
    let nodes = format!("{{ node = \"delay\", time = \"1s\" }}, {ARP}");
    let mut rig = Rig::new("late", ROUTE, &patch(&nodes));
    rig.on(60).at(110).off(60).at(3000);
    assert_eq!(rig.starts(), [(1000, 60), (1100, 60)]);
    assert_eq!(rig.router.next_deadline(), None);
}

#[test]
fn a_button_can_play_an_arpeggio() {
    let patch = patch(&format!(
        "{{ node = \"to_note\", channel = 1, note = 60 }}, {{ node = \"chord\", intervals = [0, 7] }}, {ARP}"
    ))
    .replace("in = \"midi\"", "in = \"on_off\"");
    let setup = ROUTE.replace("keys", "go");
    let mut rig = Rig::new("button", &setup, &patch);
    rig.message("desk", &cc(3, 127)).at(110);
    rig.message("desk", &cc(3, 0)).at(500);
    assert_eq!(rig.starts(), [(0, 60), (100, 67)]);
}

/// After an interruption, the missing steps do not all come at once.
#[test]
fn it_goes_on_after_an_interruption() {
    let mut rig = Rig::new("interruption", ROUTE, &patch(ARP));
    rig.on(60);
    let mut count = 0;
    rig.router.poll(Duration::from_secs(5), |_, message| {
        count += u32::from(matches!(message, Message::NoteOn { .. }));
    });
    assert_eq!(count, 1);
    assert_eq!(
        rig.router.next_deadline(),
        Some(Duration::from_millis(5050))
    );
}

#[test]
fn swing_delays_every_second_step() {
    for (swing, expected) in [
        ("0", [0, 100, 200, 300, 400]),
        ("0.5", [0, 125, 200, 325, 400]),
        ("1", [0, 150, 200, 350, 400]),
    ] {
        let nodes =
            format!(r#"{{ node = "arpeggiator", step = "100ms", gate = 1, swing = {swing} }}"#);
        let mut rig = Rig::new(&format!("swing_{swing}"), ROUTE, &patch(&nodes));
        rig.on(60).at(410).off(60).at(1000);
        let notes = rig.notes();
        let times = |on: bool| {
            let notes = notes.iter().filter(move |(.., v)| v.is_some() == on);
            notes.map(|(at, ..)| *at).collect::<Vec<_>>()
        };
        assert_eq!(times(true), expected, "{swing}");
        // Each note lasts until the next one, wherever it is.
        assert_eq!(times(false)[..4], expected[1..], "{swing}");
    }
}

/// The second step of a pair is found from Start, whenever the key is pressed.
#[test]
fn swing_follows_the_clock() {
    let nodes = r#"{ node = "arpeggiator", step = "1/16", swing = 1 }"#;
    let setup = format!("{FOLLOWED}{ROUTE}");
    let mut rig = Rig::new("swing_clock", &setup, &patch(nodes));
    rig.real_time(RealTime::Start).ticks(8);
    // The step at 150 ms comes at 225 ms: it is still to come.
    rig.on(60).ticks(18);
    assert_eq!(rig.starts(), [(225, 60), (300, 60), (525, 60), (600, 60)]);
    // It stays when the clock stops.
    rig.real_time(RealTime::Stop).at(1300);
    assert_eq!(rig.starts(), [(825, 60), (900, 60), (1125, 60), (1200, 60)]);
}

#[test]
fn a_rhythm_leaves_steps_silent() {
    for (keys, expected) in [
        ("hits = 3, steps = 8", vec![0, 300, 600, 800, 1100]),
        ("hits = 3, steps = 8, offset = 1", vec![100, 400, 700, 900]),
        ("hits = 2, steps = 2", (0..12).map(|i| i * 100).collect()),
        ("hits = 0, steps = 8", vec![]),
    ] {
        let nodes = format!("{{ node = \"arpeggiator\", step = \"100ms\", gate = 1, {keys} }}");
        let mut rig = Rig::new(&format!("rhythm_{}", expected.len()), ROUTE, &patch(&nodes));
        rig.on(60).on(64).on(67).at(1150).off(60).off(64).off(67);
        rig.at(3000);
        let notes = rig.notes();
        let starts: Vec<_> = notes.iter().filter(|(.., v)| v.is_some()).collect();
        let times: Vec<_> = starts.iter().map(|(at, ..)| *at).collect();
        assert_eq!(times, expected, "{keys}");
        // A silence does not skip a note.
        let sequence = [60, 64, 67].into_iter().cycle();
        assert!(
            starts
                .iter()
                .map(|(_, note, _)| *note)
                .eq(sequence.take(starts.len()))
        );
        // `gate` is a part of one step, whatever comes after.
        let ends = notes
            .iter()
            .filter(|(.., v)| v.is_none())
            .map(|(at, ..)| *at);
        assert!(ends.eq(times.iter().map(|at| at + 100)), "{keys}");
        assert_eq!(rig.router.next_deadline(), None);
    }
}

/// The cycle is counted from Start, whenever the keys are pressed.
#[test]
fn a_rhythm_follows_the_clock() {
    let nodes = r#"{ node = "arpeggiator", step = "1/16", hits = 3, steps = 8 }"#;
    let setup = format!("{FOLLOWED}{ROUTE}");
    let mut rig = Rig::new("rhythm_clock", &setup, &patch(nodes));
    // A step is 6 ticks of 25 ms.
    rig.real_time(RealTime::Start).ticks(8);
    rig.on(60).ticks(42);
    assert_eq!(rig.starts(), [(450, 60), (900, 60), (1200, 60)]);
    // It goes on alone from the same place.
    rig.real_time(RealTime::Stop).at(2500);
    assert_eq!(rig.starts(), [(1650, 60), (2100, 60), (2400, 60)]);
}

/// Swing moves the same steps, silent or not.
#[test]
fn a_rhythm_can_swing() {
    let nodes = r#"{ node = "arpeggiator", step = "100ms", swing = 1, hits = 2, steps = 5 }"#;
    let mut rig = Rig::new("rhythm_swing", ROUTE, &patch(nodes));
    rig.on(60).at(1550);
    // Steps 0, 2, 5, 7, 10, 12 and 15.
    let starts = rig.starts();
    let times: Vec<_> = starts.iter().map(|(at, _)| *at).collect();
    assert_eq!(times, [0, 200, 550, 750, 1000, 1200, 1550]);
}

#[test]
fn a_rhythm_changes_while_playing() {
    let (setup, patch) = live(
        r#"{ type = "selector", options = [1, 2, 4, 32], default = 0 }"#,
        "choice",
        r#"{ node = "arpeggiator", step = "100ms", hits = "$x", steps = 4 }"#,
    );
    let mut rig = Rig::new("rhythm_live", &setup, &patch);
    let mut times = |number, end| {
        let program = Message::ProgramChange { channel: 1, number };
        rig.message("desk", &program).on(60).at(end);
        rig.starts().iter().map(|(at, _)| *at).collect::<Vec<_>>()
    };
    assert_eq!(times(0, 750), [0, 400]);
    assert_eq!(times(1, 1150), [800, 1000]);
    assert_eq!(times(2, 1550), [1200, 1300, 1400, 1500]);
    // More hits than steps: all of them play.
    assert_eq!(times(3, 1950), [1600, 1700, 1800, 1900]);
}

/// The whole chord on a rhythm, and the next chord does not move it.
#[test]
fn a_rhythm_goes_with_chords_and_hold() {
    let nodes = r#"{ node = "chord", intervals = [0, 7] }, { node = "arpeggiator", step = "100ms", order = "chord", hold = true, hits = 3, steps = 8 }"#;
    let mut rig = Rig::new("rhythm_hold", ROUTE, &patch(nodes));
    rig.on(60).off(60).at(350).on(62).off(62).at(850);
    let expected = [
        (0, 60),
        (300, 60),
        (300, 67),
        (600, 62),
        (600, 69),
        (800, 62),
        (800, 69),
    ];
    let mut starts = rig.starts();
    starts.sort_unstable();
    // The first step may come before the rest of the chord.
    starts.retain(|start| *start != (0, 67));
    assert_eq!(starts, expected);
}

const HOLD: &str = r#"{ node = "arpeggiator", step = "100ms", hold = true }"#;

#[test]
fn hold_goes_on_without_the_keys() {
    let mut rig = Rig::new("hold", ROUTE, &patch(HOLD));
    rig.on(60).on(64).at(20).off(60).off(64).at(350);
    assert_eq!(rig.starts(), [(0, 60), (100, 64), (200, 60), (300, 64)]);
    // The next key starts a new chord. The steps go on.
    rig.on(67).on(72).off(67).at(650);
    assert_eq!(rig.starts(), [(400, 67), (500, 72), (600, 67)]);
    // A key is still down: this note is added.
    rig.on(69).off(69).off(72).at(950);
    assert_eq!(rig.starts(), [(700, 69), (800, 72), (900, 67)]);
    // A key of the chord that is held also starts a new one.
    rig.on(69).off(69).at(1150);
    assert_eq!(rig.starts(), [(1000, 69), (1100, 69)]);
}

/// A new chord begins with its first note, even if it is lower than the last one.
#[test]
fn a_new_chord_begins_again() {
    let mut rig = Rig::new("hold_again", ROUTE, &patch(HOLD));
    rig.on(60).at(50).off(60).on(55).on(62).on(65).at(150);
    assert_eq!(rig.starts(), [(0, 60), (100, 55)]);
}

/// The button changes `hold` at each press.
#[test]
fn hold_follows_a_toggle() {
    let (setup, patch) = live(
        r#"{ type = "on_off", default = false }"#,
        "latch",
        r#"{ node = "arpeggiator", step = "100ms", hold = "$x" }"#,
    );
    let mut rig = Rig::new("hold_toggle", &setup, &patch);
    rig.on(60).press(5).on(64).off(60).off(64).at(250);
    assert_eq!(rig.played(), [60, 64, 60]);
    // Without a key, it stops. The note keeps its length.
    rig.at(320).press(5).at(1000);
    assert_eq!(rig.notes(), [(300, 64, Some(100)), (350, 64, None)]);
    // With one, only the others stop.
    rig.press(5).on(60).on(64).off(64).press(5).at(1250);
    assert_eq!(rig.starts(), [(1000, 60), (1100, 60), (1200, 60)]);
    rig.off(60).at(2000);
    assert_eq!(rig.starts(), []);
}

/// Each click of a wheel takes the next name in the list, up to its ends.
#[test]
fn a_wheel_chooses_the_order() {
    let (setup, patch) = live(
        r#"{ type = "selector", options = ["up", "down", "chord"], default = 0 }"#,
        "wheel",
        r#"{ node = "arpeggiator", step = "100ms", order = "$x" }"#,
    );
    let mut rig = Rig::new("wheel", &setup, &patch);
    let chord = |rig: &mut Rig| {
        let start = rig.now / 1000;
        rig.on(60).on(64).on(67).at(start + 110);
        rig.off(60).off(64).off(67).at(start + 1000);
        rig.played()
    };
    rig.message("desk", &cc(6, 63));
    assert_eq!(chord(&mut rig), [60, 64]);
    rig.message("desk", &cc(6, 65));
    assert_eq!(chord(&mut rig), [60, 67]);
    for _ in 0..3 {
        rig.message("desk", &cc(6, 65));
    }
    assert_eq!(chord(&mut rig), [60, 60, 64, 67]);
    rig.message("desk", &cc(6, 63));
    assert_eq!(chord(&mut rig), [60, 67]);
}

#[test]
fn hold_can_follow_a_selector() {
    let (setup, patch) = live(
        r#"{ type = "selector", options = [false, true], default = 0 }"#,
        "choice",
        r#"{ node = "arpeggiator", step = "100ms", hold = "$x" }"#,
    );
    let mut rig = Rig::new("hold_selector", &setup, &patch);
    rig.on(60).off(60).at(250);
    assert_eq!(rig.played(), [60]);
    let program = |number| Message::ProgramChange { channel: 1, number };
    rig.message("desk", &program(1));
    rig.on(60).off(60).at(500);
    assert_eq!(rig.played().len(), 3);
    rig.message("desk", &program(0)).at(1000);
    assert!(rig.played().is_empty());
}

#[test]
fn hold_follows_the_pedal() {
    let (setup, patch) = live(
        r#"{ type = "on_off", default = false }"#,
        "pedal",
        r#"{ node = "filter", except_cc = [64] }, { node = "arpeggiator", step = "100ms", hold = "$x" }"#,
    );
    let mut rig = Rig::new("hold_pedal", &setup, &patch);
    rig.on(60).message("keys", &cc(64, 127)).off(60).at(110);
    rig.message("keys", &cc(64, 0)).at(1000);
    assert_eq!(rig.starts(), [(0, 60), (100, 60)]);
    assert!(!rig.sent.iter().any(|(.., m)| *m == cc(64, 127)));
}

#[test]
fn hold_can_be_a_parameter_of_the_route() {
    let (setup, patch) = live(
        r#"{ type = "on_off", default = false }"#,
        "",
        r#"{ node = "arpeggiator", step = "100ms", hold = "$x" }"#,
    );
    let setup = setup.replace("x = \"\"", "x = true");
    let mut rig = Rig::new("hold_route", &setup, &patch);
    rig.on(60).off(60).at(110);
    assert_eq!(rig.played(), [60, 60]);
}

#[test]
fn what_stops_an_arpeggio_that_is_held() {
    let hold = |name: &str, setup: &str| {
        let mut rig = Rig::new(name, setup, &patch(HOLD));
        rig.on(60).off(60).at(10);
        rig.notes();
        rig
    };
    let mut rig = hold("hold_panic", ROUTE);
    rig.router.panic(|_, _| {});
    assert_eq!(rig.router.next_deadline(), None);

    let mut rig = hold("hold_unplug", ROUTE);
    rig.unplug("keys");
    assert_eq!(rig.notes(), [(10, 60, None)]);
    assert_eq!(rig.router.next_deadline(), None);

    let mut rig = hold("hold_scene", &scenes("thru"));
    rig.press(3).at(500);
    assert_eq!(rig.notes(), [(50, 60, None)]);
    rig.press(4).at(1000);
    assert!(rig.notes().is_empty());
}

#[test]
fn hold_works_with_other_nodes() {
    let nodes = format!(
        "{{ node = \"delay\", time = \"1s\" }}, {{ node = \"chord\", intervals = [0, 7] }}, {HOLD}"
    );
    let mut rig = Rig::new("hold_nodes", ROUTE, &patch(&nodes));
    rig.on(60).at(50).off(60).at(1250);
    assert_eq!(rig.played(), [60, 67, 60]);
    rig.on(62).off(62).at(2450);
    assert_eq!(rig.played()[8..], [67, 60, 62, 69]);
}

#[test]
fn mistakes() {
    let order = "`order` must be up, down, up_down, up_down_twice, played, random or chord";
    for (i, (node, expected)) in [
        (r#"node = "arpeggiator""#, "missing key `step`"),
        (r#"node = "arpeggiator", step = "1ms""#, "`step` must be 5 ms or more"),
        (r#"node = "arpeggiator", step = 100"#, "`step` must be a duration from 0 to 60 s"),
        (r#"node = "arpeggiator", step = "1s", order = "sideways""#, order),
        (r#"node = "arpeggiator", step = "1s", order = 1"#, order),
        (
            r#"node = "arpeggiator", step = "1s", octaves = 5"#,
            "`octaves` must be an integer from 1 to 4",
        ),
        (
            r#"node = "arpeggiator", step = "1s", gate = 2"#,
            "`gate` must be a number from 0 to 1",
        ),
        (
            r#"node = "arpeggiator", step = "1s", swing = -1"#,
            "`swing` must be a number from 0 to 1",
        ),
        (
            r#"node = "arpeggiator", step = "1s", hold = 1"#,
            "`hold` must be true or false",
        ),
        (
            r#"node = "arpeggiator", step = "1s", hits = 3"#,
            "missing key `steps`",
        ),
        (
            r#"node = "arpeggiator", step = "1s", steps = 8"#,
            "missing key `hits`",
        ),
        (
            r#"node = "arpeggiator", step = "1s", offset = 1"#,
            "missing key `hits`",
        ),
        (
            r#"node = "arpeggiator", step = "1s", hits = 9, steps = 8"#,
            "`hits` cannot be more than `steps`",
        ),
        (
            r#"node = "arpeggiator", step = "1s", hits = 3, steps = 33"#,
            "`steps` must be an integer from 1 to 32",
        ),
        (
            r#"node = "arpeggiator", step = "1s", hits = 3, steps = 8, offset = -1"#,
            "`offset` must be an integer from 0 to 31",
        ),
        (
            r#"node = "arpeggiator", step = "1s", hits = "$bad", steps = 8"#,
            "`hits` expects a selector of numbers from 0 to 32, which `$bad` (selector) does not give",
        ),
        (r#"node = "arpeggiator", step = "1/8""#, "they need a tempo, in `[clock]`"),
        (
            r#"node = "arpeggiator", step = "1s", order = "$bad""#,
            "`order` expects a selector of orders, which `$bad` (selector) does not give",
        ),
        (
            r#"node = "arpeggiator", step = "1s", octaves = "$bad""#,
            "`octaves` expects a selector of numbers from 1 to 4, which `$bad` (selector) does not give",
        ),
        (
            r#"node = "arpeggiator", step = "1s" }, { node = "arpeggiator", step = "1s""#,
            "node `arpeggiator` can only be used once in a flow",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let bad = "[params]\nbad = { type = \"selector\", options = [\"up\", 7], default = 0 }\n";
        let bad = if node.contains("$bad") { bad } else { "" };
        let patch = format!("{}{bad}", patch(&format!("{{ {node} }}")));
        let errors = load(&format!("mistake_{i}"), ROUTE, &patch).unwrap_err();
        assert!(errors[0].contains(expected), "{node}: {errors:?}");
    }
}

#[derive(Clone, Debug)]
enum Op {
    Press(u8),
    Release(u8),
    Pad(u8, bool),
    Choice(u8),
    Gate(u8),
    Wait(u64),
    Clock(RealTime),
    Button(u8),
    Unplug,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        8 => (60..64u8).prop_map(Op::Press),
        8 => (60..64u8).prop_map(Op::Release),
        2 => (60..64u8, any::<bool>()).prop_map(|(note, down)| Op::Pad(note, down)),
        2 => (0..7u8).prop_map(Op::Choice),
        1 => (0..=127u8).prop_map(Op::Gate),
        8 => (0..200u64).prop_map(Op::Wait),
        4 => Just(Op::Clock(RealTime::Clock)),
        1 => prop_oneof![
            Just(RealTime::Start),
            Just(RealTime::Stop),
            Just(RealTime::Continue)
        ].prop_map(Op::Clock),
        2 => (3..=5u8).prop_map(Op::Button),
        1 => Just(Op::Unplug),
    ]
}

/// Plays all this with two arpeggiators, one of which has a delay, then releases
/// every key and waits for the end.
fn play(name: &str, ops: Vec<Op>) -> Rig {
    let patch = r#"
[inputs]
in = "midi"
[outputs]
out = "midi"
[params]
step = { type = "selector", options = ["1/16", "30ms", "1/64", "1/8t", "1/1", "7ms", "1/8"], default = 0 }
order = { type = "selector", options = ["up", "down", "up_down", "up_down_twice", "played", "random", "chord"], default = 0 }
octaves = { type = "selector", options = [1, 2, 3, 4, 1, 2, 3], default = 0 }
gate = { type = "unipolar", default = 0.5 }
hold = { type = "on_off", default = false }
hits = { type = "selector", options = [0, 1, 3, 5, 2, 8, 7], default = 5 }
steps = { type = "selector", options = [8, 1, 4, 8, 5, 8, 3], default = 5 }
offset = { type = "selector", options = [0, 0, 1, 2, 3, 0, 31], default = 5 }
[[flows]]
from = "in"
through = [
  { node = "arpeggiator", step = "$step", order = "$order", octaves = "$octaves", gate = "$gate", swing = "$gate", hold = "$hold" },
  { node = "delay", time = "20ms" },
]
to = "out"
[[flows]]
from = "in"
through = [{ node = "arpeggiator", step = "$step", order = "$order", gate = "$gate", swing = "$gate", hold = "$hold", hits = "$hits", steps = "$steps", offset = "$offset" }]
to = "out"
"#;
    let params = "params = { step = \"choice\", order = \"choice\", octaves = \"choice\", hits = \"choice\", steps = \"choice\", offset = \"choice\", gate = \"knob\", hold = \"latch\" }\nto =";
    let setup = format!("{FOLLOWED}{}", scenes("test"))
        .replace("\"keys\"", "[\"keys\", \"pads\"]")
        .replace("to =", params);
    // The keys of the setup come before its tables.
    let setup = setup.replacen("start = \"one\"\n", "", 1);
    let mut rig = Rig::new(name, &format!("start = \"one\"\n{setup}"), patch);
    let mut ms = 0;
    // Without this, `hold` may go on for ever.
    let presses = ops.iter().filter(|op| matches!(op, Op::Button(5))).count();
    let unlatch = (presses % 2 == 1).then_some(Op::Button(5));
    let ends = (60..64).flat_map(|note| [Op::Release(note), Op::Pad(note, false)]);
    let ends = ends.chain(unlatch);
    for op in ops.into_iter().chain(ends) {
        match op {
            Op::Press(note) => _ = rig.on(note),
            Op::Release(note) => _ = rig.off(note),
            Op::Pad(note, true) => _ = rig.message("pads", &on(note, 80)),
            Op::Pad(note, false) => _ = rig.message("pads", &off(note)),
            Op::Choice(number) => {
                rig.message("desk", &Message::ProgramChange { channel: 1, number });
            }
            Op::Gate(value) => _ = rig.message("desk", &cc(1, value)),
            Op::Wait(more) => {
                ms += more;
                rig.at(ms);
            }
            Op::Clock(message) => _ = rig.real_time(message),
            Op::Button(number) => _ = rig.press(number),
            Op::Unplug => _ = rig.unplug("keys"),
        }
    }
    // The longest step at the slowest tempo, half as long again with swing.
    rig.at(ms + 19_000);
    assert_eq!(rig.router.next_deadline(), None);
    rig
}

/// Whether every note gets as many note offs as note ons once nothing holds it.
/// There are 16 at most, even if it was played more often.
fn all_stop(rig: &Rig) -> bool {
    let mut left = [0_i32; 128];
    for (_, _, message) in &rig.sent {
        match *message {
            Message::NoteOn { note, .. } => {
                let count = &mut left[usize::from(note)];
                *count = 16.min(*count + 1);
            }
            Message::NoteOff { note, .. } => left[usize::from(note)] -= 1,
            _ => {}
        }
    }
    left.iter().all(|count| *count == 0)
}

/// The note of the first scene is still held while the fast ones of the second
/// one repeat it, 20 times in all.
#[test]
fn a_note_repeated_very_often_stops() {
    let ops = [
        Op::Button(3),
        Op::Press(61),
        Op::Button(4),
        Op::Choice(5),
        Op::Press(61),
        Op::Wait(80),
    ];
    let rig = play("very_often", ops.to_vec());
    let count = |wanted: Message| rig.sent.iter().filter(|(.., m)| *m == wanted).count();
    assert_eq!([count(on(61, 100)), count(off(61))], [20, 16]);
    assert!(all_stop(&rig));
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, failure_persistence: None, ..ProptestConfig::default() })]

    /// Whatever happens, no note stays, and the arpeggio stops with the keys.
    #[test]
    fn no_note_stays(ops in prop::collection::vec(op(), 0..80)) {
        let rig = play("any", ops);
        prop_assert!(all_stop(&rig));
    }
}
