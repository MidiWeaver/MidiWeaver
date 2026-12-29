//! Parameters that follow a control while notes are held.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use midiweaver_core::config;
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;
use proptest::prelude::*;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
desk = { type = "midi", device = "b" }
kind = { type = "cc", source = "desk", channel = 1, cc = 1, as = "selector" }
part = { type = "cc", source = "desk", channel = 1, cc = 2, as = "selector" }
level = { type = "cc", source = "desk", channel = 1, cc = 3 }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0 }
tilt = { type = "pitchbend", source = "desk", channel = 1 }
pan = { type = "cc", source = "desk", channel = 1, cc = 10 }
wide = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 1, as = "selector" }
button = { type = "switch", chip = "mcp23017", bus = "i2c-1", pin = "GPA0", interrupt = "GPIO17" }
[outputs]
synth = { type = "midi", device = "c" }
"#;

const PLAY: &str = r#"
[inputs]
keys = "midi"
[outputs]
out = "midi"
[params]
chord = { type = "selector", options = [[0, 4, 7], [0, 3, 7, 10]], default = 0 }
channel = { type = "selector", options = [1, 2, 3], default = 0 }
[[flows]]
from = "keys"
through = [{ node = "chord", intervals = "$chord" }, { node = "set_channel", channel = "$channel" }]
to = "out"
"#;

const SHIFT: &str = r#"
[inputs]
keys = "midi"
[outputs]
out = "midi"
[params]
octave = { type = "selector", options = [-12, 0, 12], default = 1 }
fixed = { type = "semitones", default = 0 }
[[flows]]
from = "keys"
through = [{ node = "transpose", semitones = "$octave" }, { node = "transpose", semitones = "$fixed" }]
to = "out"
"#;

const TUNE: &str = r#"
[inputs]
keys = "midi"
[outputs]
out = "midi"
[params]
root = { type = "selector", options = [60, 62], default = 0 }
scale = { type = "selector", options = [[0, 2, 4, 5, 7, 9, 11], [0, 3, 5, 7, 10]], default = 0 }
[[flows]]
from = "keys"
through = [{ node = "scale", root = "$root", intervals = "$scale" }]
to = "out"
"#;

const DRUMS: &str = r#"
[inputs]
keys = "midi"
[outputs]
out = "midi"
[params]
drums = { type = "selector", options = [1, 10], default = 1 }
[[flows]]
from = "keys"
through = [{ node = "filter", except_channels = ["$drums"] }]
to = "out"
"#;

const FORCE: &str = r#"
[inputs]
keys = "midi"
[outputs]
out = "midi"
[params]
top = { type = "unipolar", default = 1 }
[[flows]]
from = "keys"
through = [{ node = "velocity", out = [0, "$top"] }]
to = "out"
"#;

/// The bass goes to channel 2 to 4, as chosen by `part`.
const SPLIT: &str = r#"
[inputs]
keys = "midi"
[outputs]
out = "midi"
[params]
point = { type = "selector", options = [60, 48, 0], default = 0 }
part = { type = "selector", options = [2, 3, 4], default = 0 }
[[flows]]
from = "keys"
through = [{ node = "split", below = "$point" }, { node = "set_channel", channel = "$part" }]
to = "out"
[[flows]]
from = "keys"
through = [{ node = "split", first = "$point" }]
to = "out"
"#;

const HIT: &str = r#"
[inputs]
pad = "on_off"
[outputs]
out = "midi"
[params]
force = { type = "unipolar", default = 0.5 }
note = { type = "selector", options = [36, 38], default = 0 }
[[flows]]
from = "pad"
through = [{ node = "to_note", note = "$note", channel = 10, velocity = "$force" }]
to = "out"
"#;

const FADE: &str = r#"
[inputs]
knob = "unipolar"
[outputs]
out = "midi"
[params]
top = { type = "unipolar", default = 1 }
[[flows]]
from = "knob"
through = [{ node = "range", out = [0, "$top"] }, { node = "to_cc", cc = 7, channel = 1 }]
to = "out"
"#;

const WIDTH: &str = r#"
[inputs]
pan = "bipolar"
[outputs]
out = "midi"
[params]
right = { type = "bipolar", default = 0.5 }
[[flows]]
from = "pan"
through = [{ node = "range", out = [-1, "$right"] }, { node = "to_cc", cc = 10, channel = 1 }]
to = "out"
"#;

/// `name` must be unique, because tests run in parallel.
fn write(name: &str, setup: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("live_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    for (patch, text) in [
        ("play", PLAY),
        ("shift", SHIFT),
        ("split", SPLIT),
        ("force", FORCE),
        ("tune", TUNE),
        ("drums", DRUMS),
        ("hit", HIT),
        ("fade", FADE),
        ("width", WIDTH),
    ] {
        fs::write(dir.join(format!("patches/{patch}.toml")), text).unwrap();
    }
    dir
}

fn route(patch: &str, from: &str, params: &str) -> String {
    format!(
        "[[routes]]\nuse = \"{patch}\"\nfrom = \"{from}\"\nto = \"synth\"\nparams = {{ {params} }}\n"
    )
}

fn router(name: &str, setup: &str) -> Router {
    Router::new(&config::load(&write(name, setup)).unwrap())
}

fn handle(router: &mut Router, from: &str, message: &Message) -> Vec<Message> {
    let mut sent = Vec::new();
    let input = router.input(from).unwrap();
    router.handle(input, message, |_, message| sent.push(message.clone()));
    sent
}

fn note_on(channel: u8, note: u8, velocity: u8) -> Message {
    Message::NoteOn {
        channel,
        note,
        velocity,
    }
}

fn note_off(channel: u8, note: u8, velocity: u8) -> Message {
    Message::NoteOff {
        channel,
        note,
        velocity,
    }
}

fn cc(channel: u8, number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel,
        number,
        value,
    }
}

const BOTH: &str = "chord = \"kind\", channel = \"part\"";

#[test]
fn a_held_chord_is_released_as_it_was_played() {
    let mut router = router("chord", &route("play", "keys", BOTH));
    let major = [60, 64, 67];
    let sent = handle(&mut router, "keys", &note_on(5, 60, 90));
    assert_eq!(sent, major.map(|note| note_on(1, note, 90)));

    // Turning the knobs sends nothing.
    assert!(handle(&mut router, "desk", &cc(1, 1, 127)).is_empty());
    assert!(handle(&mut router, "desk", &cc(1, 2, 127)).is_empty());

    let minor = [62, 65, 69, 72];
    let sent = handle(&mut router, "keys", &note_on(5, 62, 90));
    assert_eq!(sent, minor.map(|note| note_on(3, note, 90)));

    let sent = handle(&mut router, "keys", &note_off(5, 60, 33));
    assert_eq!(sent, major.map(|note| note_off(1, note, 33)));
    let sent = handle(&mut router, "keys", &note_off(5, 62, 0));
    assert_eq!(sent, minor.map(|note| note_off(3, note, 0)));
}

#[test]
fn a_pedal_is_released_where_it_was_pressed() {
    let mut router = router("pedal", &route("play", "keys", BOTH));
    assert_eq!(
        handle(&mut router, "keys", &cc(1, 64, 127)),
        [cc(1, 64, 127)]
    );
    handle(&mut router, "desk", &cc(1, 2, 127));
    assert_eq!(
        handle(&mut router, "keys", &cc(1, 64, 0)),
        [cc(3, 64, 0), cc(1, 64, 0)]
    );
    assert_eq!(handle(&mut router, "keys", &cc(1, 64, 0)), [cc(3, 64, 0)]);
}

#[test]
fn a_switch_releases_the_note_it_started() {
    let mut router = router(
        "switch",
        &route("hit", "button", "force = \"level\", note = \"kind\""),
    );
    let button = router.input("button").unwrap();
    let flip = |router: &mut Router, closed, at| {
        let mut sent = Vec::new();
        let now = Duration::from_millis(at);
        router.switch(button, closed, now, |_, message| sent.push(message.clone()));
        sent
    };
    // The position of `level` is not known yet: the default applies.
    assert_eq!(flip(&mut router, true, 0), [note_on(10, 36, 64)]);
    handle(&mut router, "desk", &cc(1, 1, 127));
    handle(&mut router, "desk", &cc(1, 3, 100));
    assert_eq!(flip(&mut router, false, 100), [note_off(10, 36, 0)]);
    assert_eq!(flip(&mut router, true, 200), [note_on(10, 38, 100)]);
}

#[test]
fn a_switch_state_is_known_at_startup() {
    let mut router = router("startup", &route("hit", "button", "force = \"button\""));
    let button = router.input("button").unwrap();
    router.init_switch(button, true);
    let mut sent = Vec::new();
    let mut now = Duration::ZERO;
    for closed in [false, true] {
        now += Duration::from_millis(100);
        router.switch(button, closed, now, |_, message| sent.push(message.clone()));
    }
    // The setting is updated before the flow runs: closed is 1.
    assert_eq!(sent, [note_off(10, 36, 0), note_on(10, 36, 127)]);
}

#[test]
fn a_potentiometer_reaches_its_ends_after_a_change() {
    let mut router = router("ends", &route("fade", "pot", "top = \"level\""));
    let pot = router.input("pot").unwrap();
    let turn = |router: &mut Router, raw| {
        let mut sent = Vec::new();
        router.adc(pot, raw, |_, message| sent.push(message.clone()));
        sent
    };
    assert_eq!(turn(&mut router, 1015), [cc(1, 7, 126)]);
    assert!(handle(&mut router, "desk", &cc(1, 3, 64)).is_empty());
    // Moved by 3 only, but the value is the new end of the range.
    assert_eq!(turn(&mut router, 1018), [cc(1, 7, 64)]);
}

#[test]
fn a_bipolar_setting_follows_a_wheel() {
    let mut router = router("bipolar", &route("width", "pan", "right = \"tilt\""));
    let mut pan = |bend: Option<i16>| {
        if let Some(value) = bend {
            let bend = Message::PitchBend { channel: 1, value };
            assert!(handle(&mut router, "desk", &bend).is_empty());
        }
        handle(&mut router, "desk", &cc(1, 10, 127))
    };
    assert_eq!(pan(None), [cc(1, 10, 96)]);
    assert_eq!(pan(Some(8191)), [cc(1, 10, 127)]);
    assert_eq!(pan(Some(-8192)), [cc(1, 10, 0)]);
}

#[test]
fn a_point_of_a_curve_follows_a_control() {
    let dir = write("curve", &route("fade", "pot", "top = \"level\""));
    let patch = FADE.replace(
        "node = \"range\", out = [0, \"$top\"]",
        "node = \"curve\", in = [0, 0.5, 1], out = [0, \"$top\", 0]",
    );
    assert_ne!(patch, FADE);
    fs::write(dir.join("patches/fade.toml"), patch).unwrap();
    let mut router = Router::new(&config::load(&dir).unwrap());
    let pot = router.input("pot").unwrap();
    let mut middle = |level: Option<u8>| {
        if let Some(level) = level {
            assert!(handle(&mut router, "desk", &cc(1, 3, level)).is_empty());
        }
        let mut sent = Vec::new();
        router.adc(pot, 0, |_, _| {});
        router.adc(pot, 512, |_, message| sent.push(message.clone()));
        sent
    };
    assert_eq!(middle(None), [cc(1, 7, 127)]);
    assert_eq!(middle(Some(40)), [cc(1, 7, 40)]);
}

#[test]
fn a_large_number_is_a_warning() {
    let load = |name: &str, node: &str, param: &str| {
        let dir = write(name, &route("fade", "pot", ""));
        let patch = FADE
            .replace("{ node = \"range\", out = [0, \"$top\"] }", node)
            .replace("{ type = \"unipolar\", default = 1 }", param);
        assert_ne!(patch, FADE);
        fs::write(dir.join("patches/fade.toml"), patch).unwrap();
        let warnings = config::load(&dir).unwrap().warnings;
        warnings.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    let unipolar = "{ type = \"unipolar\", default = 1 }";
    let options = |list| format!("{{ type = \"selector\", options = {list}, default = 0 }}");
    let range = "{ node = \"range\", out = [0, \"$top\"] }";
    let curve =
        |top| format!("{{ node = \"curve\", in = [0, 0.5, 1], out = [0, \"$top\", {top}] }}");

    assert!(load("within", &curve("-10"), &options("[1, 10]")).is_empty());
    for (name, node, param, kind) in [
        ("large", curve("127"), unipolar.to_owned(), "curve"),
        // Not only the option selected now.
        (
            "large_option",
            range.to_owned(),
            options("[1, -64]"),
            "range",
        ),
    ] {
        let warnings = load(name, &node, &param);
        let [warning] = &warnings[..] else {
            panic!("{warnings:?}");
        };
        assert!(
            warning.ends_with(&format!(
                "patches/fade.toml:10: node `{kind}`: `out` has a number beyond 10: the usual values go up to 1, not 127"
            )),
            "{warning}"
        );
    }
}

#[test]
fn mistakes() {
    for (i, (params, expected)) in [
        (
            "chord = \"kidn\"",
            "5: unknown input `kidn`",
        ),
        (
            "chord = \"level\"",
            "5: parameter `chord` of patch `play` expects selector, but `level` is unipolar: `as` in hardware.toml changes it",
        ),
        (
            "chord = \"desk\"",
            "5: parameter `chord` of patch `play` expects selector, but `desk` is midi",
        ),
        (
            "chord = [\"kind\", \"part\"]",
            "5: parameter `chord` of patch `play` must be an integer from 0 to 1, or the name of a control",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let dir = write(&format!("mistake_{i}"), &route("play", "keys", params));
        let errors = config::load(&dir).unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].to_string().ends_with(&format!("setup.toml:{expected}")), "{}", errors[0]);
    }

    let setup = "[[routes]]\nuse = \"set_channel\"\nfrom = \"keys\"\nto = \"synth\"\nparams = { channel = \"kind\" }\n";
    let errors = config::load(&write("fixed", setup)).unwrap_err();
    assert_eq!(
        errors[0].reason,
        "parameter `channel` of patch `set_channel` must be an integer from 1 to 16: it cannot follow a control"
    );
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Press(u8),
    Release(u8),
    Pedal(bool),
    /// CC 1 or 2 of the desk.
    Turn(u8, u8),
    Unplug,
    Panic,
}

const NOTES: [u8; 5] = [60, 63, 64, 67, 125];

fn op() -> impl Strategy<Value = Op> {
    let note = || proptest::sample::select(&NOTES[..]);
    prop_oneof![
        6 => note().prop_map(Op::Press),
        6 => note().prop_map(Op::Release),
        2 => any::<bool>().prop_map(Op::Pedal),
        6 => (1..=2u8, 0..=127u8).prop_map(|(number, value)| Op::Turn(number, value)),
        1 => Just(Op::Unplug),
        1 => Just(Op::Panic),
    ]
}

#[test]
fn a_held_key_keeps_its_transposition() {
    let setup = route("shift", "keys", "octave = \"kind\", fixed = 2");
    let mut router = router("transpose", &setup);
    let pressure = |note, value| Message::PolyPressure {
        channel: 1,
        note,
        value,
    };
    let mut play = |from, message| handle(&mut router, from, &message);

    assert_eq!(play("keys", note_on(1, 60, 90)), [note_on(1, 62, 90)]);
    assert_eq!(play("keys", pressure(60, 10)), [pressure(62, 10)]);
    // Up an octave: sends nothing by itself.
    assert_eq!(play("desk", cc(1, 1, 127)), []);
    assert_eq!(play("keys", note_on(1, 64, 90)), [note_on(1, 78, 90)]);
    // Each pressure follows the note that its key plays.
    assert_eq!(play("keys", pressure(60, 20)), [pressure(62, 20)]);
    assert_eq!(play("keys", pressure(64, 30)), [pressure(78, 30)]);
    assert_eq!(play("keys", note_off(1, 60, 0)), [note_off(1, 62, 0)]);
    assert_eq!(play("keys", note_off(1, 64, 0)), [note_off(1, 78, 0)]);
    assert_eq!(play("keys", pressure(60, 40)), [pressure(74, 40)]);
}

#[test]
fn a_knob_sets_how_hard_the_next_notes_are_played() {
    let mut router = router("force", &route("force", "keys", "top = \"level\""));
    let mut play = |from, message| handle(&mut router, from, &message);

    assert_eq!(play("keys", note_on(1, 60, 100)), [note_on(1, 60, 100)]);
    assert_eq!(play("desk", cc(1, 3, 0)), []);
    assert_eq!(play("keys", note_on(1, 62, 100)), [note_on(1, 62, 1)]);
    // The velocity of the release is not changed.
    assert_eq!(play("keys", note_off(1, 60, 70)), [note_off(1, 60, 70)]);
    assert_eq!(play("keys", note_off(1, 62, 70)), [note_off(1, 62, 70)]);
}

#[test]
fn a_held_key_stays_in_its_scale() {
    let setup = route("tune", "keys", "root = \"part\", scale = \"kind\"");
    let mut router = router("tune", &setup);
    let pressure = |note, value| Message::PolyPressure {
        channel: 1,
        note,
        value,
    };
    let mut play = |from, message| handle(&mut router, from, &message);

    // C major. Both keys play the same note, which the last one releases.
    assert_eq!(play("keys", note_on(1, 64, 90)), [note_on(1, 64, 90)]);
    assert_eq!(play("keys", note_on(1, 60, 90)), [note_on(1, 60, 90)]);
    assert_eq!(play("keys", note_on(1, 61, 90)), [note_on(1, 60, 90)]);
    assert_eq!(play("keys", note_off(1, 60, 0)), []);
    // D minor pentatonic
    assert_eq!(play("desk", cc(1, 1, 127)), []);
    assert_eq!(play("desk", cc(1, 2, 127)), []);
    assert_eq!(play("keys", pressure(64, 20)), [pressure(64, 20)]);
    assert_eq!(play("keys", note_on(1, 66, 90)), [note_on(1, 65, 90)]);
    assert_eq!(play("keys", note_on(1, 59, 90)), [note_on(1, 60, 90)]);
    assert_eq!(play("keys", note_off(1, 64, 0)), [note_off(1, 64, 0)]);
    // A note off for each of the three note ons.
    assert_eq!(play("keys", note_off(1, 61, 0)), []);
    assert_eq!(
        play("keys", note_off(1, 59, 0)),
        vec![note_off(1, 60, 0); 3]
    );
}

#[test]
fn a_held_key_is_released_after_its_channel_is_dropped() {
    let mut router = router("drums", &route("drums", "keys", "drums = \"part\""));
    let mut play = |from, message| handle(&mut router, from, &message);

    assert_eq!(play("keys", note_on(10, 36, 90)), []);
    assert_eq!(play("keys", note_on(1, 60, 90)), [note_on(1, 60, 90)]);
    // Channel 1 is now the one to drop.
    assert_eq!(play("desk", cc(1, 2, 127)), []);
    assert_eq!(play("desk", cc(1, 2, 0)), []);
    assert_eq!(play("keys", note_on(1, 62, 90)), []);
    assert_eq!(play("keys", note_off(1, 60, 0)), [note_off(1, 60, 0)]);
    assert_eq!(play("keys", note_on(10, 36, 90)), [note_on(10, 36, 90)]);
}

#[test]
fn a_held_key_stays_in_its_zone() {
    let setup = route("split", "keys", "point = \"kind\", part = \"part\"");
    let mut router = router("split", &setup);
    let pressure = |channel, note, value| Message::PolyPressure {
        channel,
        note,
        value,
    };
    let mut play = |from, message| handle(&mut router, from, &message);

    assert_eq!(play("keys", note_on(1, 50, 90)), [note_on(2, 50, 90)]);
    // The split point goes below the key, and the bass to another channel.
    assert_eq!(play("desk", cc(1, 1, 64)), []);
    assert_eq!(play("desk", cc(1, 2, 127)), []);
    assert_eq!(play("keys", pressure(1, 50, 10)), [pressure(2, 50, 10)]);
    assert_eq!(play("keys", note_on(1, 51, 90)), [note_on(1, 51, 90)]);
    assert_eq!(play("keys", pressure(1, 51, 20)), [pressure(1, 51, 20)]);
    assert_eq!(play("keys", note_on(1, 47, 90)), [note_on(4, 47, 90)]);
    // At 0, everything is on the right.
    assert_eq!(play("desk", cc(1, 1, 127)), []);
    assert_eq!(play("keys", note_on(1, 0, 90)), [note_on(1, 0, 90)]);
    assert_eq!(play("keys", pressure(1, 47, 30)), [pressure(4, 47, 30)]);
    assert_eq!(play("keys", note_off(1, 47, 0)), [note_off(4, 47, 0)]);
    // Released: the current settings apply again.
    assert_eq!(play("keys", pressure(1, 47, 40)), [pressure(1, 47, 40)]);
    assert_eq!(play("keys", note_off(1, 50, 0)), [note_off(2, 50, 0)]);
}

#[test]
fn the_ends_of_a_zone_must_not_cross() {
    let zone = "[inputs]\nkeys = \"midi\"\n[outputs]\nout = \"midi\"\n[params]\n\
        low = { type = \"note\" }\nhigh = { type = \"note\" }\n\
        [[flows]]\nfrom = \"keys\"\nthrough = [{ node = \"split\", first = \"$low\", below = \"$high\" }]\nto = \"out\"\n";
    let load = |low, high| {
        let params = format!("low = {low}, high = {high}");
        let dir = write(&format!("zone_{low}"), &route("zone", "keys", &params));
        fs::write(dir.join("patches/zone.toml"), zone).unwrap();
        config::load(&dir)
    };
    assert!(load(48, 60).is_ok());
    let errors = load(61, 60).unwrap_err();
    assert_eq!(errors.len(), 1);
    let error = errors[0].to_string();
    assert!(
        error.ends_with(
            "node `split` of patch `zone`: `first` (61) must be lower than `below` (60)"
        ),
        "{error}"
    );
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, failure_persistence: None, ..ProptestConfig::default() })]

    /// Whatever the knobs do, the synth plays what each key started, and
    /// nothing once everything is released.
    #[test]
    fn nothing_stays_stuck(ops in prop::collection::vec(op(), 0..60)) {
        static NAME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        let dir = NAME.get_or_init(|| write("property", &route("play", "keys", BOTH)));
        let mut router = Router::new(&config::load(dir).unwrap());
        let keys = router.input("keys").unwrap();
        let desk = router.input("desk").unwrap();
        let (mut kind, mut part) = (0, 0);
        let mut held: BTreeMap<u8, BTreeSet<(u8, u8)>> = BTreeMap::new();
        let mut pedal_channels = BTreeSet::new();
        let mut synth = BTreeSet::new();
        let mut pedals = BTreeSet::new();

        let end = NOTES.map(Op::Release).into_iter().chain([Op::Pedal(false)]);
        for op in ops.into_iter().chain(end) {
            let mut send = |_, message: &Message| match *message {
                Message::NoteOn { channel, note, .. } => { synth.insert((channel, note)); }
                Message::NoteOff { channel, note, .. } => { synth.remove(&(channel, note)); }
                Message::ControlChange { channel, number: 64, value: 0 } => { pedals.remove(&channel); }
                Message::ControlChange { channel, number: 64, .. } => { pedals.insert(channel); }
                Message::ControlChange { number: 123, .. } => {}
                _ => panic!("unexpected {message:?}"),
            };
            match op {
                Op::Press(note) => {
                    router.handle(keys, &note_on(1, note, 90), &mut send);
                    let intervals: &[u8] = if kind == 0 { &[0, 4, 7] } else { &[0, 3, 7, 10] };
                    held.entry(note).or_default().extend(
                        intervals.iter().map(|i| (part + 1, note + i)).filter(|(_, n)| *n <= 127),
                    );
                }
                Op::Release(note) => {
                    router.handle(keys, &note_off(1, note, 0), &mut send);
                    held.remove(&note);
                }
                Op::Pedal(true) => {
                    router.handle(keys, &cc(1, 64, 127), &mut send);
                    pedal_channels.insert(part + 1);
                }
                Op::Pedal(false) => {
                    router.handle(keys, &cc(1, 64, 0), &mut send);
                    pedal_channels.clear();
                }
                Op::Turn(number, value) => {
                    router.handle(desk, &cc(1, number, value), &mut send);
                    if number == 1 {
                        kind = value / 64;
                    } else {
                        part = u8::try_from(u16::from(value) * 3 / 128).unwrap();
                    }
                }
                Op::Unplug => {
                    router.unplug(keys, &mut send);
                    held.clear();
                    pedal_channels.clear();
                }
                Op::Panic => {
                    router.panic(&mut send);
                    held.clear();
                    pedal_channels.clear();
                }
            }
            let expected: BTreeSet<_> = held.values().flatten().copied().collect();
            prop_assert_eq!(&synth, &expected, "after {:?}", op);
            prop_assert_eq!(&pedals, &pedal_channels, "after {:?}", op);
        }
        prop_assert!(synth.is_empty() && pedals.is_empty());
    }
}
