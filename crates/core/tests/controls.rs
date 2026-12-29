//! MIDI messages and potentiometers used as named controls.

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
wheel = { type = "pitchbend", source = "desk", channel = 1 }
lever = { type = "pitchbend", source = "desk", channel = 1, as = "unipolar" }
thirds = { type = "pitchbend", source = "desk", channel = 1, as = "selector" }
pressure = { type = "aftertouch", source = "desk", channel = 1 }
squeeze = { type = "aftertouch", source = "desk", channel = 1, as = "on_off" }
bank = { type = "program", source = "desk", channel = 1 }
drum = { type = "note", source = "desk", channel = 1, note = 40 }
hit = { type = "note", source = "desk", channel = 1, note = 40, as = "unipolar" }
push = { type = "note", source = "desk", channel = 1, note = 40, as = "unipolar", release = "zero" }
turn = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 1 }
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
fn a_unipolar_cc_feeds_a_patch() {
    let setup = route("knob", "use = \"to_cc\"\nparams = { cc = 91, channel = 1 }");
    let mut router = Router::new(&load("unipolar", &setup, ""));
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

/// What the synth receives when the desk sends each message.
fn send(router: &mut Router, messages: &[Message]) -> Vec<Message> {
    let desk = router.input("desk").unwrap();
    let mut sent = Vec::new();
    for message in messages {
        router.handle(desk, message, |_, message| sent.push(message.clone()));
    }
    sent
}

fn bends(values: &[i16]) -> Vec<Message> {
    let bend = |&value| Message::PitchBend { channel: 1, value };
    values.iter().map(bend).collect()
}

fn pressures(values: &[u8]) -> Vec<Message> {
    let pressure = |&value| Message::ChannelPressure { channel: 1, value };
    values.iter().map(pressure).collect()
}

const PAN: &str = "[inputs]\nin = \"bipolar\"\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{ node = \"to_cc\", cc = 10, channel = 1 }]\nto = \"out\"\n";

#[test]
fn a_pitch_bend_keeps_its_centre() {
    let mut router = Router::new(&load("bend", &route("wheel", "use = \"test\""), PAN));
    let sent = send(&mut router, &bends(&[-8192, 0, 8191, 0]));
    assert_eq!(sent, [0, 64, 127, 64].map(|value| cc(10, value)));
    let other = Message::PitchBend {
        channel: 2,
        value: 5000,
    };
    assert!(send(&mut router, &[other]).is_empty());
}

#[test]
fn a_range_keeps_the_centre_of_a_bipolar_value() {
    // The CCs for the wheel at both ends, halfway and at rest.
    for (i, (out, expected)) in [
        ("[-1, 1]", [0, 32, 64, 96, 127]),
        ("[-0.5, 0.5]", [32, 48, 64, 80, 96]),
        ("[1, -1]", [127, 96, 64, 32, 0]),
        ("[-0.25, 1]", [48, 56, 64, 96, 127]),
        ("[0, 1]", [64, 64, 64, 96, 127]),
    ]
    .into_iter()
    .enumerate()
    {
        let patch = PAN.replace(
            "[{ node",
            &format!("[{{ node = \"range\", out = {out} }}, {{ node"),
        );
        let config = load(
            &format!("range_{i}"),
            &route("wheel", "use = \"test\""),
            &patch,
        );
        for (bend, value) in [-8192, -4096, 0, 4096, 8191].into_iter().zip(expected) {
            // A new router, so that a value sent twice is not left out.
            let sent = send(&mut Router::new(&config), &bends(&[bend]));
            assert_eq!(sent, [cc(10, value)], "{out}, {bend}");
        }
    }
}

#[test]
fn a_pitch_bend_does_not_repeat_the_same_cc() {
    let mut router = Router::new(&load("fine", &route("wheel", "use = \"test\""), PAN));
    let sweep: Vec<i16> = (-8192..=8191).collect();
    let expected: Vec<Message> = (0..=127).map(|value| cc(10, value)).collect();
    assert_eq!(send(&mut router, &bends(&sweep)), expected);
}

#[test]
fn a_pitch_bend_can_be_a_number_or_a_selector() {
    let setup = route(
        "lever",
        "use = \"to_cc\"\nparams = { cc = 91, channel = 1 }",
    );
    let mut router = Router::new(&load("bend_number", &setup, ""));
    let sent = send(&mut router, &bends(&[-8192, 0, 8191]));
    assert_eq!(sent, [0, 64, 127].map(|value| cc(91, value)));

    let setup = route("thirds", "use = \"test\"");
    let mut router = Router::new(&load("bend_selector", &setup, &programs(3)));
    let sent = send(&mut router, &bends(&[-8192, -8000, 0, 100, 8191]));
    assert_eq!(sent, [0, 1, 2].map(program));
}

#[test]
fn an_aftertouch_is_the_pressure_of_the_channel() {
    let setup = route(
        "pressure",
        "use = \"to_cc\"\nparams = { cc = 74, channel = 1 }",
    );
    let mut router = Router::new(&load("pressure", &setup, ""));
    let sent = send(&mut router, &pressures(&[0, 64, 127]));
    assert_eq!(sent, [0, 64, 127].map(|value| cc(74, value)));
    let key = Message::PolyPressure {
        channel: 1,
        note: 60,
        value: 90,
    };
    assert!(send(&mut router, &[key]).is_empty());

    let setup = route(
        "squeeze",
        "use = \"to_note\"\nparams = { note = 36, channel = 1 }",
    );
    let mut router = Router::new(&load("squeeze", &setup, ""));
    let sent = send(&mut router, &pressures(&[64, 100, 20, 0]));
    assert!(
        matches!(
            sent[..],
            [
                Message::NoteOn { note: 36, .. },
                Message::NoteOff { note: 36, .. }
            ]
        ),
        "{sent:?}"
    );
}

#[test]
fn a_program_is_a_position() {
    // Not a zone: with 4 positions, program 1 is position 1, and 4 is nothing.
    let config = load("program", &route("bank", "use = \"test\""), &programs(4));
    let mut router = Router::new(&config);
    let sent = send(&mut router, &[0, 1, 1, 4, 127, 1, 3].map(program));
    assert_eq!(sent, [0, 1, 3].map(program));
}

#[test]
fn a_program_chooses_the_scene() {
    let scenes =
        "start = \"a\"\n[controls]\nscene = { from = \"bank\", scenes = [\"a\", \"b\"] }\n";
    let routes = ["a", "b"].map(|scene| {
        route(
            "knob",
            &format!(
                "use = \"to_cc\"\nparams = {{ cc = {}, channel = 1 }}",
                if scene == "a" { 20 } else { 21 }
            ),
        )
        .replace("[[routes]]", &format!("[[scenes.{scene}.routes]]"))
    });
    let setup = format!("{scenes}{}", routes.concat());
    let mut router = Router::new(&load("program_scene", &setup, ""));
    let messages = [
        cc(16, 1),
        program(1),
        cc(16, 2),
        program(9),
        cc(16, 3),
        program(0),
        cc(16, 4),
    ];
    assert_eq!(
        send(&mut router, &messages),
        [cc(20, 1), cc(21, 2), cc(21, 3), cc(20, 4)]
    );
}

#[test]
fn as_is_suggested_only_if_it_helps() {
    let error = |name: &str, from: &str| {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("controls_{name}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
        let setup = route(from, "use = \"to_cc\"\nparams = { cc = 1, channel = 1 }");
        fs::write(dir.join("setup.toml"), setup).unwrap();
        config::load(&dir).unwrap_err()[0].reason.clone()
    };
    assert_eq!(
        error("as_wheel", "wheel"),
        "input `in` of patch `to_cc` expects unipolar, but `wheel` is bipolar: `as` in hardware.toml changes it"
    );
    assert_eq!(
        error("as_program", "bank"),
        "input `in` of patch `to_cc` expects unipolar, but `bank` is selector"
    );
}

#[test]
fn a_curve_joins_its_points() {
    // What CC each value of the knob gives.
    for (i, (from, curve, expected)) in [
        (
            "knob",
            "in = [0, 1], out = [0, 1]",
            [(0, 0), (100, 100), (127, 127)],
        ),
        // MIDI 64 is just past the middle.
        (
            "knob",
            "in = [0, 0.5, 1], out = [0, 0.2, 1]",
            [(0, 0), (32, 13), (127, 127)],
        ),
        (
            "knob",
            "in = [0, 1], out = [1, 0]",
            [(0, 127), (100, 27), (127, 0)],
        ),
        // On a plateau.
        (
            "knob",
            "in = [0, 0.4, 0.6, 1], out = [0, 0.5, 0.5, 1]",
            [(52, 64), (70, 64), (127, 127)],
        ),
        // To bipolar, with a neutral zone.
        (
            "knob",
            "in = [0, 0.48, 0.52, 1], out = [-1, 0, 0, 1], as = \"bipolar\"",
            [(0, 0), (62, 64), (65, 64)],
        ),
        // From bipolar: the centre goes where the points say.
        (
            "pan",
            "in = [-1, 1], out = [0, 1], as = \"unipolar\"",
            [(0, 0), (64, 64), (127, 127)],
        ),
        (
            "pan",
            "in = [-1, 0, 1], out = [0, 0.2, 1], as = \"unipolar\"",
            [(0, 0), (64, 25), (127, 127)],
        ),
        // Still bipolar.
        (
            "pan",
            "in = [-1, 0, 1], out = [0, 0, 1]",
            [(0, 64), (64, 64), (127, 127)],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let kind = if from == "pan" { "bipolar" } else { "unipolar" };
        let patch = PAN.replace("\"bipolar\"", &format!("\"{kind}\"")).replace(
            "[{ node",
            &format!("[{{ node = \"curve\", {curve} }}, {{ node"),
        );
        let setup = route(from, "use = \"test\"");
        let mut router = Router::new(&load(&format!("curve_{i}"), &setup, &patch));
        let number = if from == "pan" { 17 } else { 16 };
        for (value, result) in expected {
            let sent = play(&mut router, number, &[value]);
            assert_eq!(sent, [cc(10, result)], "{curve}: {value}");
        }
    }
}

#[test]
fn values_are_limited_only_when_they_become_midi() {
    let range = |out: &str| format!("{{ node = \"range\", out = {out} }}");
    for (i, (from, nodes, expected)) in [
        // The maximum is reached halfway, the minimum left after a third.
        (
            "knob",
            range("[0, 2]"),
            [(0, 0), (32, 64), (64, 127), (127, 127)],
        ),
        (
            "knob",
            range("[-0.5, 1]"),
            [(0, 0), (42, 0), (64, 33), (127, 127)],
        ),
        // What is beyond comes back: nothing is lost between two nodes.
        (
            "knob",
            format!("{}, {}", range("[0, 4]"), range("[0, 0.25]")),
            [(0, 0), (32, 32), (64, 64), (127, 127)],
        ),
        // A curve is level beyond its ends.
        (
            "knob",
            format!(
                "{}, {{ node = \"curve\", in = [0, 1], out = [1, 0.5] }}",
                range("[-1, 2]")
            ),
            [(0, 127), (42, 127), (100, 64), (127, 64)],
        ),
        (
            "pan",
            range("[-2, 2]"),
            [(0, 0), (32, 0), (64, 64), (127, 127)],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let kind = if from == "pan" { "bipolar" } else { "unipolar" };
        let patch = PAN
            .replace("\"bipolar\"", &format!("\"{kind}\""))
            .replace("[{ node", &format!("[{nodes}, {{ node"));
        let setup = route(from, "use = \"test\"");
        let config = load(&format!("beyond_{i}"), &setup, &patch);
        assert!(config.warnings.is_empty());
        let mut router = Router::new(&config);
        let number = if from == "pan" { 17 } else { 16 };
        for (value, result) in expected {
            let sent = play(&mut router, number, &[value]);
            assert_eq!(sent, [cc(10, result)], "{nodes}: {value}");
        }
    }
}

/// A patch that ends with `node` on channel 1.
fn patch(kind: &str, before: &str, node: &str) -> String {
    format!(
        "[inputs]\nin = \"{kind}\"\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{before} {{ node = \"{node}\", channel = 1 }}]\nto = \"out\"\n"
    )
}

#[test]
fn a_pitch_bend_comes_out_as_it_went_in() {
    let patch = patch("bipolar", "", "to_pitchbend");
    let mut router = Router::new(&load("bend_out", &route("wheel", "use = \"test\""), &patch));
    let sweep: Vec<i16> = (-8192..=8191).collect();
    assert_eq!(send(&mut router, &bends(&sweep)), bends(&sweep));
    // Nothing to say again.
    assert!(send(&mut router, &bends(&[8191])).is_empty());
}

#[test]
fn any_control_can_bend_the_pitch() {
    for (i, (from, kind, before, control, values, expected)) in [
        (
            "pan",
            "bipolar",
            "",
            17,
            vec![0, 64, 127],
            vec![-8192, 0, 8191],
        ),
        // 0 is always the centre.
        ("knob", "unipolar", "", 16, vec![0, 127], vec![0, 8191]),
        ("pad", "on_off", "", 18, vec![127, 0], vec![8191, 0]),
        (
            "knob",
            "unipolar",
            "{ node = \"range\", out = [0, -1] },",
            16,
            vec![0, 127],
            vec![0, -8192],
        ),
        // Limited to the scale.
        (
            "pan",
            "bipolar",
            "{ node = \"range\", out = [-9, 9] },",
            17,
            vec![0, 127],
            vec![-8192, 8191],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let patch = patch(kind, before, "to_pitchbend");
        let config = load(
            &format!("bend_from_{i}"),
            &route(from, "use = \"test\""),
            &patch,
        );
        let sent = play(&mut Router::new(&config), control, &values);
        assert_eq!(sent, bends(&expected), "{from}");
    }
}

#[test]
fn any_control_can_make_an_aftertouch() {
    for (from, kind, control, values, expected) in [
        (
            "knob",
            "unipolar",
            16,
            0..=127,
            (0..=127).collect::<Vec<_>>(),
        ),
        ("pad", "on_off", 18, 63..=64, vec![0, 127]),
    ] {
        let patch = patch(kind, "", "to_aftertouch");
        let config = load(
            &format!("pressure_from_{kind}"),
            &route(from, "use = \"test\""),
            &patch,
        );
        let values: Vec<u8> = values.collect();
        let sent = play(&mut Router::new(&config), control, &values);
        assert_eq!(sent, pressures(&expected), "{from}");
    }
}

#[test]
fn a_potentiometer_can_replace_a_pitch_wheel() {
    let zone =
        "{ node = \"curve\", in = [0, 0.48, 0.52, 1], out = [-1, 0, 0, 1], as = \"bipolar\" },";
    let patch = patch("unipolar", zone, "to_pitchbend");
    let mut router = Router::new(&load("pot_bend", &route("turn", "use = \"test\""), &patch));
    let pot = router.input("turn").unwrap();
    let mut turn = |raw| {
        let mut sent = Vec::new();
        router.adc(pot, raw, |_, message| sent.push(message.clone()));
        sent
    };
    assert_eq!(turn(512), bends(&[0]));
    // The neutral zone.
    assert!(turn(500).is_empty());
    assert_eq!(turn(480).len(), 1);
    // Noise.
    assert!(turn(482).is_empty());
    assert_eq!(turn(489).len(), 1);
    // The centre and the ends are reached by less than the deadband.
    assert_eq!(turn(492), bends(&[0]));
    assert_eq!(turn(1021).len(), 1);
    assert_eq!(turn(1023), bends(&[8191]));
    assert_eq!(turn(0), bends(&[-8192]));
}

#[test]
fn a_potentiometer_can_make_an_aftertouch() {
    let patch = patch("unipolar", "", "to_aftertouch");
    let config = load("pot_pressure", &route("turn", "use = \"test\""), &patch);
    let mut router = Router::new(&config);
    let pot = router.input("turn").unwrap();
    let mut sent = Vec::new();
    for raw in [0, 3, 512, 510, 1022, 1023] {
        router.adc(pot, raw, |_, message| sent.push(message.clone()));
    }
    assert_eq!(sent, pressures(&[0, 64, 127]));
}

fn note_on(channel: u8, note: u8, velocity: u8) -> Message {
    Message::NoteOn {
        channel,
        note,
        velocity,
    }
}

fn note_off(channel: u8, note: u8) -> Message {
    Message::NoteOff {
        channel,
        note,
        velocity: 0,
    }
}

#[test]
fn a_pad_is_a_button() {
    let setup = route(
        "drum",
        "use = \"to_note\"\nparams = { note = 36, channel = 2 }",
    );
    let mut router = Router::new(&load("note", &setup, ""));
    // However hard it is hit.
    assert_eq!(
        send(&mut router, &[note_on(1, 40, 1)]),
        [note_on(2, 36, 100)]
    );
    assert!(send(&mut router, &[note_on(1, 40, 127)]).is_empty());
    // Another key, another channel, and a CC with the same number.
    let others = [note_off(1, 41), note_off(2, 40), cc(40, 0)];
    assert!(send(&mut router, &others).is_empty());
    assert_eq!(send(&mut router, &[note_off(1, 40)]), [note_off(2, 36)]);
    assert!(send(&mut router, &[note_off(1, 40)]).is_empty());

    // Velocity 0 is a release.
    let sent = send(&mut router, &[note_on(1, 40, 9), note_on(1, 40, 0)]);
    assert_eq!(sent, [note_on(2, 36, 100), note_off(2, 36)]);

    // Unplugged while pressed: released, and ready to be pressed again.
    send(&mut router, &[note_on(1, 40, 9)]);
    let desk = router.input("desk").unwrap();
    let mut sent = Vec::new();
    router.unplug(desk, |_, message| sent.push(message.clone()));
    assert_eq!(sent, [note_off(2, 36)]);
    assert_eq!(
        send(&mut router, &[note_on(1, 40, 9)]),
        [note_on(2, 36, 100)]
    );
}

#[test]
fn the_velocity_of_a_pad_is_a_number() {
    let hits = [
        note_on(1, 40, 90),
        note_off(1, 40),
        note_on(1, 40, 20),
        note_on(1, 40, 0),
    ];
    for (input, expected) in [("hit", &[90, 20][..]), ("push", &[90, 0, 20, 0])] {
        let setup = route(input, "use = \"to_cc\"\nparams = { cc = 7, channel = 1 }");
        let mut router = Router::new(&load(input, &setup, ""));
        let expected: Vec<_> = expected.iter().map(|value| cc(7, *value)).collect();
        assert_eq!(send(&mut router, &hits), expected);
    }
}

#[test]
fn the_velocity_of_a_pad_sets_a_parameter() {
    let play = |input: &str| {
        let params = format!(
            "use = \"to_note\"\nparams = {{ note = 36, channel = 1, velocity = \"{input}\" }}"
        );
        let config = load(&format!("velocity_{input}"), &route("pad", &params), "");
        let mut router = Router::new(&config);
        // The pad sends nothing by itself.
        let sent = send(&mut router, &[note_on(1, 40, 30), note_off(1, 40)]);
        assert!(sent.is_empty(), "{sent:?}");
        send(&mut router, &[cc(18, 127)])
    };
    assert_eq!(play("hit"), [note_on(1, 36, 30)]);
    // A note on has velocity 1 or more.
    assert_eq!(play("push"), [note_on(1, 36, 1)]);
}

#[test]
fn a_pad_still_plays_in_the_routes_of_its_device() {
    let setup = route(
        "drum",
        "use = \"to_note\"\nparams = { note = 36, channel = 2 }",
    ) + &route("desk", "");
    let mut router = Router::new(&load("note_both", &setup, ""));
    let sent = send(&mut router, &[note_on(1, 40, 90), note_off(1, 40)]);
    assert_eq!(
        sent,
        [
            note_on(2, 36, 100),
            note_on(1, 40, 90),
            note_off(2, 36),
            note_off(1, 40)
        ]
    );
}
