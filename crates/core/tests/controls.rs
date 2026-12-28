//! CCs and potentiometers used as named controls.

use std::fs;
use std::path::Path;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;

const HARDWARE: &str = r#"
[inputs]
desk = { type = "midi", device = "a" }
knob = { type = "cc", source = "desk", channel = 1, cc = 16 }
pan = { type = "cc", source = "desk", channel = 1, cc = 17, as = "bipolar" }
pad = { type = "cc", source = "desk", channel = 1, cc = 18, as = "on_off" }
sound = { type = "cc", source = "desk", channel = 1, cc = 19, as = "selector" }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0, as = "selector" }
[outputs]
synth = { type = "midi", device = "b" }
"#;

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str, patch: &str) -> Config {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("controls_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).unwrap()
}

fn route(from: &str, rest: &str) -> String {
    format!("[[routes]]\nfrom = \"{from}\"\nto = \"synth\"\n{rest}\n")
}

fn cc(number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel: 1,
        number,
        value,
    }
}

fn programs(positions: u8) -> String {
    format!(
        "[inputs]\nsound = {{ type = \"selector\", positions = {positions} }}\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"sound\"\nthrough = [{{ node = \"to_program\", channel = 1 }}]\nto = \"out\"\n"
    )
}

/// What the synth receives when the desk sends each CC.
fn play(router: &mut Router, number: u8, values: &[u8]) -> Vec<Message> {
    let desk = router.input("desk").unwrap();
    let mut sent = Vec::new();
    for &value in values {
        router.handle(desk, &cc(number, value), |_, message| {
            sent.push(message.clone());
        });
    }
    sent
}

fn program(number: u8) -> Message {
    Message::ProgramChange { channel: 1, number }
}

#[test]
fn a_numeric_cc_feeds_a_patch() {
    let setup = route("knob", "use = \"to_cc\"\nparams = { cc = 91, channel = 1 }");
    let mut router = Router::new(&load("numeric", &setup, ""));
    assert_eq!(
        play(&mut router, 16, &[0, 1, 64, 127]),
        [0, 1, 64, 127].map(|value| cc(91, value))
    );
    // Another number, then another channel.
    assert!(play(&mut router, 17, &[5]).is_empty());
    let desk = router.input("desk").unwrap();
    let other = Message::ControlChange {
        channel: 2,
        number: 16,
        value: 5,
    };
    router.handle(desk, &other, |_, message| panic!("{message:?}"));
}

#[test]
fn a_bipolar_cc_keeps_its_centre() {
    let patch = "[inputs]\nin = \"bipolar\"\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{ node = \"to_cc\", cc = 10, channel = 1 }]\nto = \"out\"\n";
    let mut router = Router::new(&load("bipolar", &route("pan", "use = \"test\""), patch));
    assert_eq!(
        play(&mut router, 17, &[0, 63, 64, 65, 127]),
        [0, 63, 64, 65, 127].map(|value| cc(10, value))
    );
}

#[test]
fn an_on_off_cc_reports_changes_only() {
    let setup = route(
        "pad",
        "use = \"to_note\"\nparams = { note = 36, channel = 1 }",
    );
    let mut router = Router::new(&load("on_off", &setup, ""));
    let on = Message::NoteOn {
        channel: 1,
        note: 36,
        velocity: 100,
    };
    let off = Message::NoteOff {
        channel: 1,
        note: 36,
        velocity: 0,
    };
    let sent = play(&mut router, 18, &[64, 127, 90, 63, 0]);
    assert_eq!(sent, [on.clone(), off.clone()]);

    // Unplugged while pressed: released, and ready to be pressed again.
    assert_eq!(play(&mut router, 18, &[127]), std::slice::from_ref(&on));
    let desk = router.input("desk").unwrap();
    let mut sent = Vec::new();
    router.unplug(desk, |_, message| sent.push(message.clone()));
    assert_eq!(sent, [off]);
    assert_eq!(play(&mut router, 18, &[127]), [on]);
}

#[test]
fn a_cc_selector_divides_the_travel() {
    let setup = route("sound", "use = \"test\"");
    let mut router = Router::new(&load("selector", &setup, &programs(4)));
    let sent = play(&mut router, 19, &[0, 31, 32, 63, 64, 95, 96, 127]);
    assert_eq!(sent, [0, 1, 2, 3].map(program));

    let mut router = Router::new(&load("selector_128", &setup, &programs(128)));
    let all: Vec<u8> = (0..=127).collect();
    let expected: Vec<Message> = all.iter().copied().map(program).collect();
    assert_eq!(play(&mut router, 19, &all), expected);
}

#[test]
fn a_potentiometer_selector_does_not_hesitate() {
    let config = load("pot", &route("pot", "use = \"test\""), &programs(4));
    assert!(config.warnings.is_empty());
    let mut router = Router::new(&config);
    let pot = router.input("pot").unwrap();
    // The border between positions 0 and 1 is at 256, the deadband is 4.
    for (raw, expected) in [
        (100, Some(0)),
        (256, None),
        (259, None),
        (260, Some(1)),
        (255, None),
        (252, None),
        (251, Some(0)),
        (1023, Some(3)),
        (0, Some(0)),
    ] {
        let mut sent = None;
        router.adc(pot, raw, |_, message| sent = Some(message.clone()));
        assert_eq!(sent, expected.map(program), "{raw}");
    }
}

#[test]
fn too_many_positions_for_a_potentiometer_is_a_warning() {
    let config = load("warning", &route("pot", "use = \"test\""), &programs(17));
    let [warning] = &config.warnings[..] else {
        panic!("{:?}", config.warnings);
    };
    assert_eq!(warning.line, Some(2));
    assert_eq!(
        warning.reason,
        "input `sound` of patch `test` has 17 positions: more than 16 are hard to reach with the potentiometer `pot`"
    );
    let config = load(
        "no_warning",
        &route("sound", "use = \"test\""),
        &programs(128),
    );
    assert!(config.warnings.is_empty());
}

#[test]
fn a_named_cc_still_reaches_the_routes_of_its_device() {
    // Flows run in the order of the file, whatever they start from.
    let setup =
        route("knob", "use = \"to_cc\"\nparams = { cc = 91, channel = 1 }") + &route("desk", "");
    let mut router = Router::new(&load("both", &setup, ""));
    assert_eq!(play(&mut router, 16, &[5]), [cc(91, 5), cc(16, 5)]);
}
