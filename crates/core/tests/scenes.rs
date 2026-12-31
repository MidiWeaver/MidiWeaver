//! Changing scenes, while keys and pedals are held.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;
use proptest::prelude::*;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
desk = { type = "midi", device = "b" }
one = { type = "cc", source = "desk", channel = 1, cc = 1, as = "on_off" }
two = { type = "cc", source = "desk", channel = 1, cc = 2, as = "on_off" }
knob = { type = "cc", source = "desk", channel = 1, cc = 3, as = "selector" }
level = { type = "cc", source = "desk", channel = 1, cc = 4 }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0 }
wide = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 1, as = "selector" }
button = { type = "switch", chip = "mcp23017", bus = "i2c-1", pin = "GPA0", interrupt = "GPIO17" }
[outputs]
synth = { type = "midi", device = "c" }
"#;

const CHORD: &str = r#"
[inputs]
keys = "midi"
[outputs]
out = "midi"
[params]
chord = { type = "selector", options = [[0, 4, 7], [0, 3, 7]], default = 0 }
[[flows]]
from = "keys"
through = [{ node = "chord", intervals = "$chord" }]
to = "out"
"#;

/// Scene `a` plays chords on the channel of the keyboard, `b` single notes on
/// channel 2. The third route is always active, on channel 3.
const SCENES: &str = r#"
[[routes]]
from = "keys"
use = "set_channel"
params = { channel = 3 }
to = "synth"
[[scenes.a.routes]]
from = "keys"
use = "chord"
to = "synth"
[[scenes.b.routes]]
from = "keys"
use = "set_channel"
params = { channel = 2 }
to = "synth"
"#;

const BUTTONS: &str = "start = \"a\"\ncontrols.scene = { a = \"one\", b = \"two\" }\n";

/// `name` must be unique, because tests run in parallel.
fn write(name: &str, setup: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("scenes_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/chord.toml"), CHORD).unwrap();
    dir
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

fn turn(router: &mut Router, pot: &str, raw: u16) -> Vec<Message> {
    let mut sent = Vec::new();
    let input = router.input(pot).unwrap();
    router.adc(input, raw, |_, message| sent.push(message.clone()));
    sent
}

fn note_on(channel: u8, note: u8) -> Message {
    Message::NoteOn {
        channel,
        note,
        velocity: 90,
    }
}

fn note_off(channel: u8, note: u8) -> Message {
    Message::NoteOff {
        channel,
        note,
        velocity: 0,
    }
}

fn cc(channel: u8, number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel,
        number,
        value,
    }
}

#[test]
fn a_selector_chooses_the_scene() {
    let setup =
        "start = \"b\"\ncontrols.scene = { from = \"knob\", scenes = [\"a\", \"b\", \"a\"] }\n";
    let mut router = router("selector", &format!("{setup}{SCENES}"));
    assert_eq!(router.scene(), Some(1));
    for (value, scene) in [(0, 0), (42, 0), (43, 1), (85, 1), (86, 0), (127, 0)] {
        assert!(handle(&mut router, "desk", &cc(1, 3, value)).is_empty());
        assert_eq!(router.scene(), Some(scene), "{value}");
    }
}

#[test]
fn a_potentiometer_sets_the_scene_at_startup() {
    let setup = "start = \"a\"\ncontrols.scene = { from = \"wide\", scenes = [\"a\", \"b\"] }\n";
    let mut router = router("adc", &format!("{setup}{SCENES}"));
    turn(&mut router, "wide", 600);
    assert_eq!(router.scene(), Some(1));
    // On the border, noise does not change the scene.
    for raw in [512, 511, 510, 512] {
        turn(&mut router, "wide", raw);
        assert_eq!(router.scene(), Some(1), "{raw}");
    }
    turn(&mut router, "wide", 500);
    assert_eq!(router.scene(), Some(0));
}

#[test]
fn a_button_chooses_its_scene_when_pressed() {
    let mut router = router("buttons", &format!("{BUTTONS}{SCENES}"));
    for (number, value, scene) in [(2, 127, 1), (2, 0, 1), (1, 0, 1), (1, 127, 0), (2, 0, 0)] {
        handle(&mut router, "desk", &cc(1, number, value));
        assert_eq!(router.scene(), Some(scene), "CC {number} = {value}");
    }
}

#[test]
fn a_wired_button_chooses_its_scene() {
    let setup = "start = \"a\"\ncontrols.scene = { b = \"button\" }\n";
    let mut router = router("wired", &format!("{setup}{SCENES}"));
    let button = router.input("button").unwrap();
    // Held at startup: not a press.
    router.init_switch(button, true);
    assert_eq!(router.scene(), Some(0));
    for (at, closed, scene) in [(100, false, 0), (200, true, 1), (300, false, 1)] {
        router.switch(button, closed, Duration::from_millis(at), |_, _| {});
        assert_eq!(router.scene(), Some(scene));
    }
}

#[test]
fn a_pedal_is_released_where_it_was_pressed() {
    let mut router = router("pedal", &format!("{BUTTONS}{SCENES}"));
    let sent = handle(&mut router, "keys", &cc(1, 64, 127));
    assert_eq!(sent, [cc(3, 64, 127), cc(1, 64, 127)]);
    assert!(handle(&mut router, "desk", &cc(1, 2, 127)).is_empty());
    // The other scene never had it down.
    let sent = handle(&mut router, "keys", &cc(1, 64, 0));
    assert_eq!(sent, [cc(3, 64, 0), cc(1, 64, 0)]);
    let sent = handle(&mut router, "keys", &cc(1, 64, 0));
    assert_eq!(sent, [cc(3, 64, 0), cc(2, 64, 0)]);
}

#[test]
fn a_pedal_that_moves_after_the_change_is_down_in_both_scenes() {
    let mut router = router("half_pedal", &format!("{BUTTONS}{SCENES}"));
    handle(&mut router, "keys", &cc(1, 64, 127));
    handle(&mut router, "desk", &cc(1, 2, 127));
    let sent = handle(&mut router, "keys", &cc(1, 64, 100));
    assert_eq!(sent, [cc(3, 64, 100), cc(2, 64, 100)]);
    let sent = handle(&mut router, "keys", &cc(1, 64, 0));
    assert_eq!(sent, [cc(3, 64, 0), cc(1, 64, 0), cc(2, 64, 0)]);
}

#[test]
fn a_pedal_played_by_a_knob_is_released_too() {
    let setup = r#"
start = "a"
controls.scene = { a = "one", b = "two" }
[[scenes.a.routes]]
from = "level"
use = "to_cc"
params = { cc = 64, channel = 5 }
to = "synth"
[[scenes.b.routes]]
from = "keys"
to = "synth"
"#;
    let mut router = router("knob_pedal", setup);
    assert_eq!(
        handle(&mut router, "desk", &cc(1, 4, 127)),
        [cc(5, 64, 127)]
    );
    handle(&mut router, "desk", &cc(1, 2, 127));
    assert!(handle(&mut router, "desk", &cc(1, 4, 90)).is_empty());
    assert_eq!(handle(&mut router, "desk", &cc(1, 4, 20)), [cc(5, 64, 0)]);
    assert!(handle(&mut router, "desk", &cc(1, 4, 10)).is_empty());
}

#[test]
fn a_parameter_knows_its_control_when_the_scene_starts() {
    let setup = r#"
start = "a"
controls.scene = { a = "one", b = "two" }
[[scenes.a.routes]]
from = "keys"
to = "synth"
[[scenes.b.routes]]
from = "keys"
use = "chord"
params = { chord = "knob" }
to = "synth"
"#;
    let mut router = router("known", setup);
    handle(&mut router, "desk", &cc(1, 3, 127));
    handle(&mut router, "desk", &cc(1, 2, 127));
    let sent = handle(&mut router, "keys", &note_on(1, 60));
    assert_eq!(sent, [60, 63, 67].map(|note| note_on(1, note)));
}

#[test]
fn a_key_keeps_the_settings_it_was_pressed_with_in_another_scene() {
    let setup = r#"
start = "a"
controls.scene = { a = "one", b = "two" }
[[scenes.a.routes]]
from = "level"
use = "to_cc"
params = { cc = 7, channel = 1 }
to = "synth"
[[scenes.b.routes]]
from = "keys"
use = "octave"
params = { shift = "knob" }
to = "synth"
"#;
    let patch = r#"
[inputs]
keys = "midi"
[outputs]
out = "midi"
[params]
shift = { type = "selector", options = [0, 12], default = 0 }
[[flows]]
from = "keys"
through = [{ node = "transpose", semitones = "$shift" }]
to = "out"
"#;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("scenes_pressed");
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("patches/octave.toml"), patch).unwrap();
    let mut router = router("pressed", setup);
    // Nothing plays in this scene.
    assert!(handle(&mut router, "keys", &note_on(1, 60)).is_empty());
    handle(&mut router, "desk", &cc(1, 3, 127));
    handle(&mut router, "desk", &cc(1, 2, 127));
    assert_eq!(
        handle(&mut router, "keys", &note_on(1, 62)),
        [note_on(1, 74)]
    );
    let sent = handle(&mut router, "keys", &note_off(1, 60));
    assert_eq!(sent, [note_off(1, 60)]);
}

#[test]
fn a_potentiometer_sends_only_once_it_is_turned() {
    let setup = r#"
start = "a"
controls.scene = { a = "one", b = "two" }
[[scenes.a.routes]]
from = "keys"
to = "synth"
[[scenes.b.routes]]
from = "pot"
use = "to_cc"
params = { cc = 7, channel = 1 }
to = "synth"
"#;
    let mut router = router("pot", setup);
    assert!(turn(&mut router, "pot", 500).is_empty());
    handle(&mut router, "desk", &cc(1, 2, 127));
    assert!(turn(&mut router, "pot", 501).is_empty());
    assert_eq!(turn(&mut router, "pot", 520), [cc(1, 7, 65)]);
}

#[test]
fn the_event_that_changes_the_scene_goes_to_the_new_one() {
    let route = |scene, note| {
        format!(
            "[[scenes.{scene}.routes]]\nfrom = \"two\"\nuse = \"to_note\"\n\
             params = {{ note = {note}, channel = 1, velocity = 1 }}\nto = \"synth\"\n"
        )
    };
    let setup = format!("{BUTTONS}{}{}", route("a", 40), route("b", 50));
    let mut router = router("trigger", &setup);
    let sent = handle(&mut router, "desk", &cc(1, 2, 127));
    let on = Message::NoteOn {
        channel: 1,
        note: 50,
        velocity: 127,
    };
    assert_eq!(sent, [on]);
    assert_eq!(handle(&mut router, "desk", &cc(1, 2, 0)), [note_off(1, 50)]);
}

#[test]
fn mistakes() {
    for (i, (control, expected)) in [
        ("{}", "control `scene`: it selects no scene"),
        ("{ c = \"one\" }", "control `scene`: unknown scene `c`"),
        (
            "{ a = 1 }",
            "control `scene`: `a` must be the name of an input",
        ),
        (
            "{ a = \"one\", b = \"one\" }",
            "control `scene`: `one` cannot select two scenes",
        ),
        ("{ a = \"oen\" }", "unknown input `oen`"),
        (
            "{ a = \"knob\" }",
            "control `scene`, scene `a`, expects on_off, but `knob` is selector: `as` in hardware.toml changes it",
        ),
        (
            "{ from = \"knob\" }",
            "control `scene`: missing key `scenes`",
        ),
        (
            "{ scenes = [\"a\", \"b\"] }",
            "control `scene`: missing key `from`",
        ),
        (
            "{ from = \"knob\", scenes = [\"a\"] }",
            "control `scene`: `scenes` must be a list of 2 to 128 scenes",
        ),
        (
            "{ from = \"knob\", scenes = [\"a\", \"c\"] }",
            "control `scene`: unknown scene `c`",
        ),
        (
            "{ from = \"knob\", scenes = [\"a\", \"b\"], a = \"one\" }",
            "control `scene`: unknown key `a`",
        ),
        (
            "{ from = \"level\", scenes = [\"a\", \"b\"] }",
            "control `scene` expects selector, but `level` is unipolar: `as` in hardware.toml changes it",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let setup = format!("start = \"a\"\ncontrols.scene = {control}\n{SCENES}");
        let errors = config::load(&write(&format!("mistake_{i}"), &setup)).unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            (errors[0].line, errors[0].reason.as_str()),
            (Some(2), expected)
        );
    }
}

#[test]
fn resume_is_off_by_default() {
    let load = |name, keys: &str| {
        let setup = format!("start = \"a\"\n{keys}controls.scene = {{ b = \"two\" }}\n{SCENES}");
        config::load(&write(name, &setup)).unwrap()
    };
    assert!(!load("no_resume", "").setup.resume);
    assert!(!load("resume_false", "resume = false\n").setup.resume);
    let config = load("resume", "resume = true\n");
    assert!(config.setup.resume && config.warnings.is_empty());

    let route = "resume = true\n[[routes]]\nfrom = \"keys\"\nto = \"synth\"\n";
    let config = config::load(&write("resume_nothing", route)).unwrap();
    assert_eq!(config.warnings.len(), 1);
    assert_eq!(config.warnings[0].line, Some(1));
    assert_eq!(
        config.warnings[0].reason,
        "`resume` has no effect: there is no scene"
    );
}

#[test]
fn warnings() {
    let warnings = |name, controls: &str| {
        let setup = format!("start = \"a\"\n{controls}{SCENES}");
        let config = config::load(&write(name, &setup)).unwrap();
        config
            .warnings
            .into_iter()
            .map(|warning| warning.reason)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        warnings("unused", ""),
        ["scene `b` is never used: no control selects it"]
    );
    assert!(warnings("used", "controls.scene = { b = \"two\" }\n").is_empty());

    let scenes = vec!["\"b\""; 17].join(", ");
    let many = format!("controls.scene = {{ from = \"wide\", scenes = [{scenes}] }}\n");
    assert_eq!(
        warnings("many", &many),
        [
            "control `scene` has 17 positions: more than 16 are hard to reach with the potentiometer `wide`"
        ]
    );
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Press(u8),
    Release(u8),
    Pedal(bool),
    Scene(u8),
    Unplug,
    Panic,
}

const NOTES: [u8; 5] = [60, 64, 67, 71, 125];

fn op() -> impl Strategy<Value = Op> {
    let note = || proptest::sample::select(&NOTES[..]);
    prop_oneof![
        6 => note().prop_map(Op::Press),
        6 => note().prop_map(Op::Release),
        3 => any::<bool>().prop_map(Op::Pedal),
        6 => (0..=1u8).prop_map(Op::Scene),
        1 => Just(Op::Unplug),
        1 => Just(Op::Panic),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, failure_persistence: None, ..ProptestConfig::default() })]

    /// Whenever the scene changes, the synth plays what each key started, gets
    /// no useless release, and is silent once everything is released.
    #[test]
    fn nothing_stays_stuck(ops in prop::collection::vec(op(), 0..60)) {
        static DIR: OnceLock<PathBuf> = OnceLock::new();
        let dir = DIR.get_or_init(|| write("property", &format!("{BUTTONS}{SCENES}")));
        let mut router = Router::new(&config::load(dir).unwrap());
        let keys = router.input("keys").unwrap();
        let desk = router.input("desk").unwrap();
        let mut scene = 0;
        let mut held: BTreeMap<u8, BTreeSet<(u8, u8)>> = BTreeMap::new();
        let mut down: BTreeSet<u8> = BTreeSet::new();
        // Voices of each note: one per note on, 16 at most.
        let mut synth: BTreeMap<(u8, u8), u8> = BTreeMap::new();
        let mut pedals = BTreeSet::new();

        let end = NOTES.map(Op::Release).into_iter().chain([Op::Pedal(false)]);
        for op in ops.into_iter().chain(end) {
            // A key or pedal that is not down is still forwarded.
            let strict = match op {
                Op::Release(note) => held.contains_key(&note),
                Op::Pedal(false) => !down.is_empty(),
                _ => false,
            };
            let mut useless = false;
            let mut send = |_, message: &Message| match *message {
                Message::NoteOn { channel, note, .. } => {
                    let voices = synth.entry((channel, note)).or_default();
                    *voices = 16.min(*voices + 1);
                }
                Message::NoteOff { channel, note, .. } => match synth.get_mut(&(channel, note)) {
                    Some(1) => { synth.remove(&(channel, note)); }
                    Some(voices) => *voices -= 1,
                    None => useless = true,
                },
                Message::ControlChange { channel, number: 64, value: 0 } => {
                    useless |= !pedals.remove(&channel);
                }
                Message::ControlChange { channel, number: 64, .. } => { pedals.insert(channel); }
                Message::ControlChange { number: 123, .. } => {}
                _ => panic!("unexpected {message:?}"),
            };
            match op {
                Op::Press(note) => {
                    router.handle(keys, &note_on(1, note), &mut send);
                    let started = held.entry(note).or_default();
                    started.insert((3, note));
                    if scene == 0 {
                        started.extend([0, 4, 7].map(|i| (1, note + i)).iter().filter(|(_, n)| *n <= 127));
                    } else {
                        started.insert((2, note));
                    }
                }
                Op::Release(note) => {
                    router.handle(keys, &note_off(1, note), &mut send);
                    held.remove(&note);
                }
                Op::Pedal(true) => {
                    router.handle(keys, &cc(1, 64, 127), &mut send);
                    down.extend([3, scene + 1]);
                }
                Op::Pedal(false) => {
                    router.handle(keys, &cc(1, 64, 0), &mut send);
                    down.clear();
                }
                Op::Scene(new) => {
                    router.handle(desk, &cc(1, new + 1, 127), &mut send);
                    router.handle(desk, &cc(1, new + 1, 0), &mut send);
                    scene = new;
                }
                Op::Unplug => {
                    router.unplug(keys, &mut send);
                    held.clear();
                    down.clear();
                }
                Op::Panic => {
                    router.panic(&mut send);
                    held.clear();
                    down.clear();
                }
            }
            let expected: BTreeSet<_> = held.values().flatten().copied().collect();
            let playing: BTreeSet<_> = synth.keys().copied().collect();
            prop_assert_eq!(&playing, &expected, "after {:?}", op);
            prop_assert_eq!(&pedals, &down, "after {:?}", op);
            prop_assert!(!(strict && useless), "useless release after {:?}", op);
        }
        prop_assert!(synth.is_empty() && pedals.is_empty());
    }
}

/// The event that changes the scene may also play: its notes come after the
/// settings. A panic then resets the channel that only they used.
#[test]
fn settings_come_before_the_flows() {
    let setup = r#"
start = "a"
controls.scene = { from = "knob", scenes = ["a", "b"] }
[[routes]]
from = "desk"
to = "synth"
[[scenes.a.routes]]
from = "keys"
to = "synth"
[[scenes.b.send]]
to = "synth"
channel = 5
program = 9
"#;
    let mut router = router("settings", setup);
    let change = cc(1, 3, 127);
    let program = Message::ProgramChange {
        channel: 5,
        number: 9,
    };
    assert_eq!(
        handle(&mut router, "desk", &change),
        [program, change.clone()]
    );
    let mut sent = Vec::new();
    router.panic(|_, message| sent.push(message.clone()));
    assert_eq!(
        sent,
        [cc(1, 64, 0), cc(1, 123, 0), cc(5, 64, 0), cc(5, 123, 0)]
    );
}

/// A scene with motions, one with an arpeggio and an echo, and a route that is
/// always active.
fn moving() -> Config {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    config::load(DIR.get_or_init(write_moving)).unwrap()
}

fn write_moving() -> PathBuf {
    let dir = write(
        "asked",
        &format!(
            r#"
{BUTTONS}
[clock]
tempo = "120bpm"
[[routes]]
from = "level"
use = "to_cc"
params = {{ cc = 7, channel = 9 }}
to = "synth"
[[scenes.a.routes]]
use = "moving-filter"
inputs = {{ keys = "keys", cutoff = "level" }}
to = "synth"
[[scenes.a.send]]
to = "synth"
channel = 1
program = 1
[[scenes.b.routes]]
use = "arpeggio"
inputs = {{ keys = "keys" }}
to = "synth"
params = {{ gate = "level" }}
[[scenes.b.routes]]
use = "echo"
inputs = {{ keys = "keys" }}
to = "synth"
"#
        ),
    );
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for (example, patch) in [
        ("26-moving-filter", "moving-filter.toml"),
        ("20-arpeggiator", "arpeggio.toml"),
        ("17-echo", "echo.toml"),
    ] {
        let from = examples.join(example).join("patches").join(patch);
        fs::copy(from, dir.join("patches").join(patch)).unwrap();
    }
    dir
}

#[derive(Clone, Copy, Debug)]
enum Asked {
    Key(u8, bool),
    Level(u8),
    Scene(u8),
    Wait(u64),
}

fn asked() -> impl Strategy<Value = Asked> {
    let note = proptest::sample::select(&NOTES[..]);
    prop_oneof![
        4 => (note, any::<bool>()).prop_map(|(note, on)| Asked::Key(note, on)),
        1 => (0..=127u8).prop_map(Asked::Level),
        3 => (0..=1u8).prop_map(Asked::Scene),
        3 => (1..400u64).prop_map(Asked::Wait),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, failure_persistence: None, ..ProptestConfig::default() })]

    /// A scene that is asked for, and not chosen with a control, changes in the
    /// same way.
    #[test]
    fn a_scene_can_be_asked_for(ops in prop::collection::vec(asked(), 0..40)) {
        let config = moving();
        let mut routers = [Router::new(&config), Router::new(&config)];
        let mut now = Duration::ZERO;
        for op in ops {
            if let Asked::Wait(time) = op {
                now += Duration::from_millis(time);
            }
            let sent = [0, 1].map(|index| {
                let router = &mut routers[index];
                let mut sent = Vec::new();
                let mut send = |_, message: &Message| sent.push(message.clone());
                router.poll(now, &mut send);
                let [keys, desk] = ["keys", "desk"].map(|name| router.input(name).unwrap());
                match op {
                    Asked::Key(note, true) => router.handle(keys, &note_on(1, note), &mut send),
                    Asked::Key(note, false) => router.handle(keys, &note_off(1, note), &mut send),
                    Asked::Level(value) => router.handle(desk, &cc(1, 4, value), &mut send),
                    Asked::Scene(scene) if index == 0 => {
                        router.handle(desk, &cc(1, scene + 1, 127), &mut send);
                        router.handle(desk, &cc(1, scene + 1, 0), &mut send);
                    }
                    Asked::Scene(scene) => router.select_scene(scene.into(), &mut send),
                    Asked::Wait(_) => {}
                }
                (router.scene(), router.next_deadline(), sent)
            });
            prop_assert_eq!(&sent[0], &sent[1], "after {:?}", op);
        }
    }
}

/// As a button would, it sends the settings of the active scene again.
#[test]
fn asking_for_the_active_scene_sends_its_settings() {
    let mut router = Router::new(&moving());
    // The filter takes its first value.
    router.poll(Duration::from_millis(1), |_, _| {});
    let mut sent = Vec::new();
    router.select_scene(0, |_, message| sent.push(message.clone()));
    let program = Message::ProgramChange {
        channel: 1,
        number: 1,
    };
    assert_eq!(sent, [program]);
}
