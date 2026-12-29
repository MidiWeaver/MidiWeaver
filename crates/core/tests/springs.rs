//! A pitch bend or an aftertouch must not stay where it is when its control can
//! no longer bring it back.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use midiweaver_core::config;
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;
use proptest::prelude::*;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
pads = { type = "midi", device = "b" }
desk = { type = "midi", device = "c" }
one = { type = "cc", source = "desk", channel = 1, cc = 1, as = "on_off" }
two = { type = "cc", source = "desk", channel = 1, cc = 2, as = "on_off" }
part = { type = "cc", source = "desk", channel = 1, cc = 3, as = "selector" }
wheel = { type = "pitchbend", source = "keys", channel = 1 }
depth = { type = "cc", source = "keys", channel = 1, cc = 4 }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0 }
[outputs]
synth = { type = "midi", device = "d" }
"#;

/// The channel follows a knob.
const PART: &str = r#"
[inputs]
keys = "midi"
[outputs]
out = "midi"
[params]
part = { type = "selector", options = [1, 2], default = 0 }
[[flows]]
from = "keys"
through = [{ node = "set_channel", channel = "$part" }]
to = "out"
"#;

/// A knob sets how far the wheel goes.
const DEPTH: &str = r#"
[inputs]
wheel = "bipolar"
depth = "unipolar"
[outputs]
out = "midi"
[[flows]]
from = "wheel"
through = [{ node = "mul", with = "depth" }, { node = "to_pitchbend", channel = 1 }]
to = "out"
"#;

const POT: &str = r#"
[inputs]
pot = "unipolar"
[outputs]
out = "midi"
[params]
channel = { type = "channel" }
[[flows]]
from = "pot"
through = [
  { node = "curve", in = [0, 0.4, 0.6, 1], out = [-1, 0, 0, 1], as = "bipolar" },
  { node = "to_pitchbend", channel = "$channel" },
]
to = "out"
"#;

const SCENES: &str = r#"
start = "a"
controls.scene = { a = "one", b = "two" }
[[scenes.a.routes]]
from = "keys"
to = "synth"
[[scenes.b.routes]]
from = "keys"
use = "set_channel"
params = { channel = 2 }
to = "synth"
"#;

const BOTH: &str = "[[routes]]\nfrom = [\"keys\", \"pads\"]\nto = \"synth\"\n";

/// `name` must be unique, because tests run in parallel.
fn router(name: &str, setup: &str) -> Router {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("springs_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    for (patch, text) in [("part", PART), ("depth", DEPTH), ("pot", POT)] {
        fs::write(dir.join(format!("patches/{patch}.toml")), text).unwrap();
    }
    Router::new(&config::load(&dir).unwrap())
}

fn handle(router: &mut Router, from: &str, message: &Message) -> Vec<Message> {
    let mut sent = Vec::new();
    let input = router.input(from).unwrap();
    router.handle(input, message, |_, message| sent.push(message.clone()));
    sent
}

fn adc(router: &mut Router, raw: u16) -> Vec<Message> {
    let mut sent = Vec::new();
    let input = router.input("pot").unwrap();
    router.adc(input, raw, |_, message| sent.push(message.clone()));
    sent
}

fn unplug(router: &mut Router, name: &str) -> Vec<Message> {
    let mut sent = Vec::new();
    let input = router.input(name).unwrap();
    router.unplug(input, |_, message| sent.push(message.clone()));
    sent
}

fn panic(router: &mut Router) -> Vec<Message> {
    let mut sent = Vec::new();
    router.panic(|_, message| sent.push(message.clone()));
    sent
}

fn bend(channel: u8, value: i16) -> Message {
    Message::PitchBend { channel, value }
}

fn pressure(channel: u8, value: u8) -> Message {
    Message::ChannelPressure { channel, value }
}

fn cc(number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel: 1,
        number,
        value,
    }
}

#[test]
fn unplugging_resets_what_the_device_moved() {
    let mut router = router("unplug", BOTH);
    handle(&mut router, "keys", &bend(1, 5000));
    handle(&mut router, "keys", &pressure(1, 90));
    handle(&mut router, "keys", &bend(3, -200));
    // The last one to move a channel holds it.
    handle(&mut router, "keys", &bend(4, 300));
    handle(&mut router, "pads", &bend(4, 400));
    // Already at rest.
    handle(&mut router, "keys", &bend(5, 300));
    handle(&mut router, "keys", &bend(5, 0));

    let expected = [bend(1, 0), pressure(1, 0), bend(3, 0)];
    assert_eq!(unplug(&mut router, "keys"), expected);
    assert!(unplug(&mut router, "keys").is_empty());
    assert_eq!(unplug(&mut router, "pads"), [bend(4, 0)]);
}

#[test]
fn panic_resets_everything_that_moved() {
    let mut router = router("panic", BOTH);
    handle(&mut router, "keys", &bend(1, 5000));
    handle(&mut router, "pads", &pressure(1, 90));
    let expected = [bend(1, 0), pressure(1, 0), cc(64, 0), cc(123, 0)];
    assert_eq!(panic(&mut router), expected);
    // Nothing to reset any more.
    assert_eq!(panic(&mut router), expected[2..]);
}

#[test]
fn a_wheel_back_at_rest_reaches_the_previous_scene() {
    let mut router = router("scene", SCENES);
    assert_eq!(handle(&mut router, "keys", &bend(1, 5000)), [bend(1, 5000)]);
    // The change itself sends nothing.
    assert!(handle(&mut router, "desk", &cc(2, 127)).is_empty());
    assert_eq!(handle(&mut router, "keys", &bend(1, 3000)), [bend(2, 3000)]);
    // The aftertouch does not release the wheel.
    assert_eq!(
        handle(&mut router, "keys", &pressure(1, 0)),
        [pressure(2, 0)]
    );
    let sent = handle(&mut router, "keys", &bend(1, 0));
    assert_eq!(sent, [bend(1, 0), bend(2, 0)]);
    // Once is enough.
    assert_eq!(handle(&mut router, "keys", &bend(1, 0)), [bend(2, 0)]);
}

#[test]
fn a_wheel_back_at_rest_reaches_the_previous_channel() {
    let setup = "[[routes]]\nfrom = \"keys\"\nuse = \"part\"\nparams = { part = \"part\" }\nto = \"synth\"\n";
    let mut router = router("part", setup);
    assert_eq!(
        handle(&mut router, "keys", &pressure(1, 90)),
        [pressure(1, 90)]
    );
    assert!(handle(&mut router, "desk", &cc(3, 127)).is_empty());
    assert_eq!(
        handle(&mut router, "keys", &pressure(1, 80)),
        [pressure(2, 80)]
    );
    let sent = handle(&mut router, "keys", &pressure(1, 0));
    assert_eq!(sent, [pressure(2, 0), pressure(1, 0)]);
}

#[test]
fn a_calculated_bend_is_reset_too() {
    let setup = "[[routes]]\nuse = \"depth\"\ninputs = { wheel = \"wheel\", depth = \"depth\" }\nto = \"synth\"\n";
    let mut router = router("depth", setup);
    assert_eq!(handle(&mut router, "keys", &bend(1, 8191)), [bend(1, 8191)]);
    assert_eq!(unplug(&mut router, "keys"), [bend(1, 0)]);
    // Plugged in again.
    assert_eq!(handle(&mut router, "keys", &bend(1, 8191)), [bend(1, 8191)]);
    // Brought back by the other control.
    assert_eq!(handle(&mut router, "keys", &cc(4, 0)), [bend(1, 0)]);
    assert!(unplug(&mut router, "keys").is_empty());
}

#[test]
fn a_potentiometer_releases_the_previous_scene_at_the_centre() {
    let scene = |name, channel| {
        format!(
            "[[scenes.{name}.routes]]\nfrom = \"pot\"\nuse = \"pot\"\nparams = {{ channel = {channel} }}\nto = \"synth\"\n"
        )
    };
    let setup = format!(
        "start = \"a\"\ncontrols.scene = {{ a = \"one\", b = \"two\" }}\n{}{}",
        scene("a", 1),
        scene("b", 2)
    );
    let mut router = router("pot", &setup);
    assert_eq!(adc(&mut router, 1023), [bend(1, 8191)]);
    assert!(handle(&mut router, "desk", &cc(2, 127)).is_empty());
    assert_eq!(adc(&mut router, 900).len(), 1);
    assert_eq!(adc(&mut router, 512), [bend(1, 0), bend(2, 0)]);
}

proptest! {
    /// Whatever happens, wheels at rest or unplugged leave nothing bent.
    #[test]
    fn nothing_stays_bent(
        moves in proptest::collection::vec((0..5usize, -8192..=8191i16), 1..60),
    ) {
        let mut router = router("random", SCENES);
        let mut synth: BTreeMap<u8, i16> = BTreeMap::new();
        for (action, value) in moves.into_iter().chain([(1, 0)]) {
            let sent = match action {
                0 | 1 => handle(&mut router, "keys", &bend(1, value)),
                2 | 3 => handle(&mut router, "desk", &cc(u8::try_from(action).unwrap() - 1, 127)),
                _ => unplug(&mut router, "keys"),
            };
            handle(&mut router, "desk", &cc(1, 0));
            handle(&mut router, "desk", &cc(2, 0));
            for message in sent {
                if let Message::PitchBend { channel, value } = message {
                    synth.insert(channel, value);
                }
            }
            if action == 4 || (action < 2 && value == 0) {
                prop_assert!(synth.values().all(|value| *value == 0), "{:?}", synth);
            }
        }
    }
}
