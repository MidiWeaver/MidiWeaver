//! `exclusive`: a control whose message leaves those of its device.

use std::fs;
use std::path::Path;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;

const HARDWARE: &str = r#"
[inputs]
desk = { type = "midi", device = "a" }
knob = { type = "cc", source = "desk", channel = 1, cc = 16, exclusive = true }
same_knob = { type = "cc", source = "desk", channel = 1, cc = 16 }
shared = { type = "cc", source = "desk", channel = 1, cc = 17 }
encoder = { type = "cc", source = "desk", channel = 1, cc = 18, as = "unipolar", right = 1, left = 127, exclusive = true }
pad = { type = "note", source = "desk", channel = 10, note = 36, exclusive = true }
bend = { type = "pitchbend", source = "desk", channel = 2, exclusive = true }
pressure = { type = "aftertouch", source = "desk", channel = 2, exclusive = true }
sound = { type = "program", source = "desk", channel = 2, exclusive = true }
[outputs]
synth = { type = "midi", device = "b" }
"#;
const ALL: &str = "[[routes]]\nfrom = \"desk\"\nto = \"synth\"\n";

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, hardware: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("exclusive_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    if !patch.is_empty() {
        fs::write(dir.join("patches/test.toml"), patch).unwrap();
    }
    let folder = format!("{}/", dir.display());
    config::load(&dir).map_err(|errors| {
        let errors = errors.iter().map(ToString::to_string);
        errors.map(|error| error.replace(&folder, "")).collect()
    })
}

struct Rig(Router);

impl Rig {
    fn new(name: &str, setup: &str, patch: &str) -> Self {
        Self(Router::new(&load(name, HARDWARE, setup, patch).unwrap()))
    }

    fn send(&mut self, message: &Message) -> Vec<Message> {
        let input = self.0.input("desk").unwrap();
        let mut sent = Vec::new();
        self.0
            .handle(input, message, |_, message| sent.push(message.clone()));
        sent
    }
}

fn cc(channel: u8, number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel,
        number,
        value,
    }
}

fn pad(note: u8) -> [Message; 3] {
    let channel = 10;
    [
        Message::NoteOn {
            channel,
            note,
            velocity: 100,
        },
        Message::PolyPressure {
            channel,
            note,
            value: 50,
        },
        Message::NoteOff {
            channel,
            note,
            velocity: 0,
        },
    ]
}

/// The messages of `channel` that belong to no key.
fn of_channel(channel: u8) -> [Message; 3] {
    [
        Message::PitchBend { channel, value: 9 },
        Message::ChannelPressure { channel, value: 9 },
        Message::ProgramChange { channel, number: 9 },
    ]
}

#[test]
fn only_the_message_of_the_control_is_left_out() {
    // Nothing uses the controls.
    let mut rig = Rig::new("left_out", ALL, "");
    let gone = [cc(1, 16, 64), cc(1, 18, 1)];
    for message in gone.iter().chain(&pad(36)).chain(&of_channel(2)) {
        assert_eq!(rig.send(message), [], "{message:?}");
    }
    let kept = [cc(2, 16, 64), cc(1, 17, 64), cc(1, 74, 64)];
    for message in kept.iter().chain(&pad(37)).chain(&of_channel(1)) {
        assert_eq!(rig.send(message), std::slice::from_ref(message));
    }
    // The same key on another channel.
    let note = Message::NoteOn {
        channel: 1,
        note: 36,
        velocity: 100,
    };
    assert_eq!(rig.send(&note), [note]);
}

#[test]
fn every_control_that_reads_the_message_receives_it() {
    let to_cc = |from: &str, cc: u8| {
        format!(
            "[[routes]]\nfrom = \"{from}\"\nuse = \"to_cc\"\nparams = {{ cc = {cc}, channel = 1 }}\nto = \"synth\"\n"
        )
    };
    let setup = format!(
        "{ALL}{}{}{}{}[[routes]]\nfrom = \"pad\"\nuse = \"to_note\"\nparams = {{ note = 60, channel = 1 }}\nto = \"synth\"\n",
        to_cc("knob", 80),
        to_cc("same_knob", 81),
        to_cc("shared", 82),
        to_cc("encoder", 83),
    );
    let mut rig = Rig::new("controls", &setup, "");
    assert_eq!(rig.send(&cc(1, 16, 127)), [cc(1, 80, 127), cc(1, 81, 127)]);
    assert_eq!(rig.send(&cc(1, 17, 127)), [cc(1, 17, 127), cc(1, 82, 127)]);
    assert_eq!(rig.send(&cc(1, 18, 64)).len(), 1);
    let [on, pressure, off] = pad(36);
    let note = 60;
    let played = Message::NoteOn {
        channel: 1,
        note,
        velocity: 100,
    };
    let released = Message::NoteOff {
        channel: 1,
        note,
        velocity: 0,
    };
    assert_eq!(rig.send(&on), [played]);
    assert_eq!(rig.send(&pressure), []);
    assert_eq!(rig.send(&off), [released]);
}

#[test]
fn it_does_not_depend_on_the_scene() {
    let setup = r#"
start = "verse"
[controls]
scene = { verse = "pad", chorus = "button" }
[[routes]]
from = "desk"
to = "synth"
[[scenes.verse.routes]]
from = "knob"
use = "to_cc"
params = { cc = 80, channel = 1 }
to = "synth"
[[scenes.chorus.routes]]
from = "shared"
use = "to_cc"
params = { cc = 81, channel = 1 }
to = "synth"
"#;
    let hardware = format!(
        "{HARDWARE}[inputs.button]\ntype = \"cc\"\nsource = \"desk\"\nchannel = 1\ncc = 20\nas = \"on_off\"\nexclusive = true\n"
    );
    let mut rig = Rig(Router::new(&load("scene", &hardware, setup, "").unwrap()));
    assert_eq!(rig.send(&cc(1, 16, 127)), [cc(1, 80, 127)]);
    assert_eq!(rig.send(&cc(1, 20, 127)), []);
    assert_eq!(rig.0.scene(), Some(1));
    assert_eq!(rig.send(&cc(1, 16, 0)), []);
}

#[test]
fn signals_and_envelopes_do_not_receive_it() {
    let patch = r#"
[inputs]
keys = "midi"
[outputs]
out = "midi"
[signals]
same = "midi"
sweep = "unipolar"
[[flows]]
from = "keys"
to = "same"
[[flows]]
from = "same"
to = "out"
[[flows]]
from = "keys"
through = [{ node = "envelope" }]
to = "sweep"
[[flows]]
from = "sweep"
through = [{ node = "to_cc", cc = 90, channel = 1 }]
to = "out"
[[flows]]
from = "keys"
through = [{ node = "envelope" }, { node = "to_cc", cc = 91, channel = 1 }]
to = "out"
"#;
    let setup = "[[routes]]\nfrom = \"desk\"\nuse = \"test\"\nto = \"synth\"\n";
    let mut rig = Rig::new("signals", setup, patch);
    for message in &pad(36) {
        assert_eq!(rig.send(message), []);
    }
    let [on, ..] = pad(37);
    assert!(rig.send(&on).contains(&on));
}

#[test]
fn mistakes() {
    let check = |name: &str, keys: &str| {
        let hardware = format!("{HARDWARE}[inputs.control]\n{keys}\n");
        load(name, &hardware, ALL, "").map(|_| ()).unwrap_err()
    };
    assert_eq!(
        check(
            "boolean",
            "type = \"cc\"\nsource = \"desk\"\nchannel = 1\ncc = 20\nexclusive = \"yes\""
        ),
        ["hardware.toml:19: input `control`: `exclusive` must be true or false"]
    );
    // It is already on its own.
    for (name, keys) in [
        ("switch", "type = \"switch\"\npin = \"GPIO5\""),
        ("device", "type = \"midi\"\ndevice = \"c\""),
    ] {
        assert_eq!(
            check(name, &format!("{keys}\nexclusive = true")),
            ["hardware.toml:17: input `control`: unknown key `exclusive`"]
        );
    }
}
