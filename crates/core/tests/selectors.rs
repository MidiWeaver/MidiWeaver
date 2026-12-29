//! Buttons grouped into a selector.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use midiweaver_core::config;
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
desk = { type = "midi", device = "b" }
one = { type = "cc", source = "desk", channel = 1, cc = 1, as = "on_off" }
two = { type = "cc", source = "desk", channel = 1, cc = 2, as = "on_off" }
pad = { type = "note", source = "desk", channel = 10, note = 36 }
knob = { type = "cc", source = "desk", channel = 1, cc = 3, as = "selector" }
wired = { type = "switch", chip = "mcp23017", bus = "i2c-1", pin = "GPA0", interrupt = "GPIO17" }
[outputs]
synth = { type = "midi", device = "c" }
"#;

const SHIFT: &str = r#"
[inputs]
keys = "midi"
[outputs]
out = "midi"
[params]
by = { type = "selector", options = [0, 12, 24, 36], default = 0 }
[[flows]]
from = "keys"
through = [{ node = "transpose", semitones = "$by" }]
to = "out"
"#;

const SOUND: &str = r#"
[inputs]
sound = { type = "selector", positions = 8 }
[outputs]
out = "midi"
[params]
channel = { type = "channel", default = 1 }
[[flows]]
from = "sound"
through = [{ node = "to_program", channel = "$channel" }]
to = "out"
"#;

const TRANSPOSED: &str = r#"
[[routes]]
from = "keys"
use = "shift"
params = { by = "group" }
to = "synth"
"#;

const PROGRAM: &str = r#"
[[routes]]
from = "group"
use = "sound"
to = "synth"
"#;

/// `name` must be unique, because tests run in parallel.
fn write(name: &str, setup: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("selectors_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/shift.toml"), SHIFT).unwrap();
    fs::write(dir.join("patches/sound.toml"), SOUND).unwrap();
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

/// Presses then releases a button of `desk`.
fn press(router: &mut Router, number: u8) -> Vec<Message> {
    let cc = |value| Message::ControlChange {
        channel: 1,
        number,
        value,
    };
    let sent = handle(router, "desk", &cc(127));
    assert!(handle(router, "desk", &cc(0)).is_empty(), "on release");
    sent
}

fn wired(router: &mut Router, closed: bool, at: u64) -> Vec<Message> {
    let mut sent = Vec::new();
    let input = router.input("wired").unwrap();
    router.switch(input, closed, Duration::from_millis(at), |_, message| {
        sent.push(message.clone());
    });
    sent
}

/// The note that key 10 plays.
fn played(router: &mut Router) -> u8 {
    let note_on = Message::NoteOn {
        channel: 1,
        note: 10,
        velocity: 90,
    };
    let note_off = Message::NoteOff {
        channel: 1,
        note: 10,
        velocity: 0,
    };
    let sent = handle(router, "keys", &note_on);
    handle(router, "keys", &note_off);
    match sent[..] {
        [Message::NoteOn { note, .. }] => note,
        _ => panic!("{sent:?}"),
    }
}

fn program(channel: u8, number: u8) -> Message {
    Message::ProgramChange { channel, number }
}

#[test]
fn the_last_button_pressed_decides_a_setting() {
    let setup = format!("[selectors]\ngroup = {{ one = 1, two = 3, wired = 0 }}\n{TRANSPOSED}");
    let mut router = router("setting", &setup);
    // The default of the patch, until a button is pressed.
    assert_eq!(played(&mut router), 10);
    assert!(press(&mut router, 1).is_empty());
    assert_eq!(played(&mut router), 22);
    assert!(press(&mut router, 2).is_empty());
    assert_eq!(played(&mut router), 46);
    // Buttons of several devices belong to one group.
    assert!(wired(&mut router, true, 0).is_empty());
    assert_eq!(played(&mut router), 10);
    assert!(press(&mut router, 1).is_empty());
    assert!(wired(&mut router, false, 100).is_empty());
    assert_eq!(played(&mut router), 22);
}

#[test]
fn a_pad_belongs_to_a_group() {
    let setup = format!("[selectors]\ngroup = {{ one = 1, pad = 2 }}\n{PROGRAM}");
    let mut router = router("pad", &setup);
    let hit = Message::NoteOn {
        channel: 10,
        note: 36,
        velocity: 3,
    };
    let release = Message::NoteOff {
        channel: 10,
        note: 36,
        velocity: 0,
    };
    assert_eq!(handle(&mut router, "desk", &hit), [program(1, 2)]);
    assert!(handle(&mut router, "desk", &release).is_empty());
    assert_eq!(press(&mut router, 1), [program(1, 1)]);
}

#[test]
fn a_button_sends_its_position_once() {
    let setup = format!("[selectors]\ngroup = {{ one = 5, two = 7, wired = 5 }}\n{PROGRAM}");
    let mut router = router("input", &setup);
    assert_eq!(press(&mut router, 1), [program(1, 5)]);
    assert!(press(&mut router, 1).is_empty());
    // Another button for the same position.
    assert!(wired(&mut router, true, 0).is_empty());
    assert_eq!(press(&mut router, 2), [program(1, 7)]);
    assert_eq!(press(&mut router, 1), [program(1, 5)]);
}

#[test]
fn a_switch_closed_at_startup_is_already_pressed_for_settings() {
    let setup = format!("[selectors]\ngroup = {{ one = 1, wired = 2 }}\n{TRANSPOSED}{PROGRAM}");
    let mut router = router("startup", &setup);
    let input = router.input("wired").unwrap();
    router.init_switch(input, true);
    assert_eq!(played(&mut router), 34);
    // Nothing was sent, so the position still can be.
    assert!(wired(&mut router, false, 0).is_empty());
    assert_eq!(wired(&mut router, true, 100), [program(1, 2)]);
}

#[test]
fn a_group_selects_the_scene() {
    let setup = r#"
start = "a"
[selectors]
group = { one = 0, two = 1 }
other = { two = 4, one = 2 }
[controls]
scene = { from = "group", scenes = ["a", "b"] }
[[scenes.a.routes]]
from = "other"
use = "sound"
to = "synth"
[[scenes.b.routes]]
from = "other"
use = "sound"
params = { channel = 2 }
to = "synth"
"#;
    let mut router = router("scene", setup);
    // One button in two groups: the scene changes first.
    assert_eq!(press(&mut router, 2), [program(2, 4)]);
    assert_eq!(router.scene(), Some(1));
    assert_eq!(press(&mut router, 1), [program(1, 2)]);
    assert_eq!(router.scene(), Some(0));
}

#[test]
fn messages_of_one_button_follow_the_order_of_the_routes() {
    let note = r#"
[[routes]]
from = "one"
use = "to_note"
params = { note = 36, channel = 1 }
to = "synth"
"#;
    let group = "[selectors]\ngroup = { one = 5, two = 7 }\n";
    let is_note = |message: &Message| matches!(message, Message::NoteOn { .. });
    let cc = Message::ControlChange {
        channel: 1,
        number: 1,
        value: 127,
    };
    let mut first = router("order_first", &format!("{group}{PROGRAM}{note}"));
    let sent = handle(&mut first, "desk", &cc);
    assert_eq!(sent.len(), 2);
    assert!(sent[0] == program(1, 5) && is_note(&sent[1]));
    let mut last = router("order_last", &format!("{group}{note}{PROGRAM}"));
    let sent = handle(&mut last, "desk", &cc);
    assert_eq!(sent.len(), 2);
    assert!(is_note(&sent[0]) && sent[1] == program(1, 5));
}

#[test]
fn a_button_works_again_after_its_device_comes_back() {
    let setup = format!("[selectors]\ngroup = {{ one = 1, two = 2 }}\n{PROGRAM}");
    let mut router = router("unplug", &setup);
    let down = |number| Message::ControlChange {
        channel: 1,
        number,
        value: 127,
    };
    assert_eq!(handle(&mut router, "desk", &down(1)), [program(1, 1)]);
    let desk = router.input("desk").unwrap();
    router.unplug(desk, |_, message| panic!("{message:?}"));
    assert_eq!(press(&mut router, 2), [program(1, 2)]);
    // Its release was never received.
    assert_eq!(handle(&mut router, "desk", &down(1)), [program(1, 1)]);
}

#[test]
fn mistakes_are_explained() {
    for (i, (group, routes, expected)) in [
        (
            "group = { one = 1, two = 4 }",
            TRANSPOSED,
            "7: parameter `by` of patch `shift` has 4 positions, from 0 to 3, but `group` selects 4",
        ),
        (
            "group = { one = 8 }",
            PROGRAM,
            "5: input `sound` of patch `sound` has 8 positions, from 0 to 7, but `group` selects 8",
        ),
        (
            "group = {}",
            PROGRAM,
            "2: selector `group`: it has no button",
        ),
        (
            "group = { one = 128 }",
            PROGRAM,
            "2: selector `group`: `one` must be a position, from 0 to 127",
        ),
        (
            "group = { one = -1 }",
            PROGRAM,
            "2: selector `group`: `one` must be a position, from 0 to 127",
        ),
        (
            "group = { three = 1 }",
            PROGRAM,
            "2: unknown input `three`",
        ),
        (
            "group = { knob = 1 }",
            PROGRAM,
            "2: selector `group` expects on_off, but `knob` is selector: `as` in hardware.toml changes it",
        ),
        (
            "group = { one = 1 }\nmore = { group = 1 }",
            PROGRAM,
            "3: selector `more`: `group` is a selector, not a button",
        ),
        (
            "group = { one = 1 }\nknob = { one = 1 }",
            PROGRAM,
            "3: selector `knob`: an input of hardware.toml already has this name",
        ),
        (
            "group = { one = 1 }",
            "[[routes]]\nfrom = \"group\"\nto = \"synth\"\n",
            "4: input `in` of patch `thru` expects midi, but `group` is selector",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let dir = write(&format!("mistake_{i}"), &format!("[selectors]\n{group}\n{routes}"));
        let errors = config::load(&dir).unwrap_err();
        let found: Vec<String> = errors.iter().map(ToString::to_string).collect();
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].ends_with(expected), "{} / {expected}", found[0]);
    }
}

#[test]
fn an_unused_group_is_a_warning() {
    let setup = "[selectors]\ngroup = { one = 1 }\n[[routes]]\nfrom = \"keys\"\nto = \"synth\"\n";
    let config = config::load(&write("unused", setup)).unwrap();
    let [warning] = &config.warnings[..] else {
        panic!("{:?}", config.warnings);
    };
    assert!(
        warning
            .to_string()
            .ends_with("2: selector `group` is never used")
    );
}
