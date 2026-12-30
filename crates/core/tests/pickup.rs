//! Controls that wait until they reach the value in use.

use std::fs;
use std::path::Path;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;
use proptest::prelude::*;

/// CC 16 is `knob`, CC 17 `other` and CC 18 `size`.
const HARDWARE: &str = r#"
[inputs]
desk = { type = "midi", device = "a" }
other = { type = "cc", source = "desk", channel = 1, cc = 17 }
size = { type = "cc", source = "desk", channel = 1, cc = 18 }
button = { type = "switch", chip = "mcp23017", bus = "i2c-1", pin = "GPA0", interrupt = "GPIO17" }
[inputs.knob]
type = "cc"
source = "desk"
channel = 1
cc = 16
pickup = true
[inputs.pan]
type = "cc"
source = "desk"
channel = 1
cc = 10
pickup = true
[inputs.pot]
type = "adc"
chip = "mcp3008"
bus = "spi0.0"
channel = 0
pickup = true
[outputs]
synth = { type = "midi", device = "b" }
"#;

const PATCH: &str = r#"
[inputs]
control = "TYPE"
[outputs]
out = "midi"
[params]
top = { type = "unipolar", default = 1.0 }
[[flows]]
from = "control"
through = [NODES, { node = "to_cc", cc = 74, channel = 1 }]
to = "out"
"#;

/// `other` sends its value as it is.
const OTHER: &str = "[[routes]]\nfrom = \"other\"\nuse = \"to_cc\"\nparams = { cc = 74, channel = 1 }\nto = \"synth\"\n";

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, hardware: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pickup_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).map_err(|errors| errors.into_iter().map(|error| error.reason).collect())
}

/// `from` goes through `nodes`, and `other` to the same CC.
fn router(name: &str, from: &str, kind: &str, nodes: &str) -> Router {
    let patch = PATCH.replace("TYPE", kind).replace("NODES", nodes);
    let params = if nodes.contains("$top") {
        "params = { top = \"size\" }\n"
    } else {
        ""
    };
    let setup =
        format!("{OTHER}[[routes]]\nfrom = \"{from}\"\nuse = \"test\"\n{params}to = \"synth\"\n");
    Router::new(&load(name, HARDWARE, &setup, &patch).unwrap())
}

/// The values sent when this CC of the desk is received.
fn turn(router: &mut Router, number: u8, value: u8) -> Vec<u8> {
    let message = Message::ControlChange {
        channel: 1,
        number,
        value,
    };
    let mut sent = Vec::new();
    let desk = router.input("desk").unwrap();
    router.handle(desk, &message, |_, message| sent.push(cc_value(message)));
    sent
}

fn read(router: &mut Router, raw: u16) -> Vec<u8> {
    let mut sent = Vec::new();
    let pot = router.input("pot").unwrap();
    router.adc(pot, raw, |_, message| sent.push(cc_value(message)));
    sent
}

fn cc_value(message: &Message) -> u8 {
    match message {
        Message::ControlChange { value, .. } => *value,
        _ => panic!("unexpected {message:?}"),
    }
}

const PLAIN: &str = "{ node = \"range\", out = [0, 1] }";

#[test]
fn it_waits_again_when_another_control_moves_the_value() {
    let mut router = router("again", "knob", "unipolar", PLAIN);
    assert_eq!(turn(&mut router, 16, 20), [20]);
    assert_eq!(turn(&mut router, 17, 80), [80]);
    assert_eq!(turn(&mut router, 16, 21), []);
    assert_eq!(turn(&mut router, 16, 81), [81]);
    assert_eq!(turn(&mut router, 16, 60), [60]);
}

#[test]
fn it_waits_even_if_it_has_never_moved() {
    let mut router = router("first", "knob", "unipolar", PLAIN);
    assert_eq!(turn(&mut router, 17, 80), [80]);
    // Its position before is not known: it cannot have passed 80.
    assert_eq!(turn(&mut router, 16, 100), []);
    assert_eq!(turn(&mut router, 16, 80), [80]);
}

#[test]
fn a_potentiometer_waits_from_its_first_reading() {
    let mut router = router("pot", "pot", "unipolar", PLAIN);
    assert_eq!(turn(&mut router, 17, 64), [64]);
    assert_eq!(read(&mut router, 200), []);
    assert_eq!(read(&mut router, 500), []);
    // Noise around the position does not take it past the value.
    assert_eq!(read(&mut router, 502), []);
    assert_eq!(read(&mut router, 530), [66]);
    assert_eq!(read(&mut router, 540), [67]);
}

#[test]
fn a_value_out_of_reach_is_taken_over_at_the_end() {
    let half = "{ node = \"range\", out = [0.2, 0.5] }";
    let mut router = router("reach", "knob", "unipolar", half);
    assert_eq!(turn(&mut router, 17, 100), [100]);
    assert_eq!(turn(&mut router, 16, 100), []);
    // The wrong end.
    assert_eq!(turn(&mut router, 16, 0), []);
    assert_eq!(turn(&mut router, 16, 127), [64]);
    assert_eq!(turn(&mut router, 17, 3), [3]);
    assert_eq!(turn(&mut router, 16, 60), []);
    assert_eq!(turn(&mut router, 16, 127), []);
    assert_eq!(turn(&mut router, 16, 0), [25]);
}

/// The highest value is in the middle of the travel, so no end gives it.
#[test]
fn a_curve_is_taken_over_at_its_highest_value() {
    let hill = "{ node = \"curve\", in = [0, 0.5, 1], out = [0, 0.5, 0] }";
    let mut router = router("hill", "knob", "unipolar", hill);
    assert_eq!(turn(&mut router, 17, 100), [100]);
    assert_eq!(turn(&mut router, 16, 127), []);
    assert_eq!(turn(&mut router, 16, 64).len(), 1);
}

#[test]
fn the_reach_follows_a_live_setting() {
    let top = "{ node = \"range\", out = [0.0, \"$top\"] }";
    let mut router = router("live", "knob", "unipolar", top);
    assert_eq!(turn(&mut router, 17, 100), [100]);
    assert_eq!(turn(&mut router, 18, 64), []);
    assert_eq!(turn(&mut router, 16, 120), []);
    assert_eq!(turn(&mut router, 16, 127), [64]);
}

#[test]
fn a_bipolar_control_waits_too() {
    let mut router = router("bipolar", "pan", "bipolar", PLAIN_BIPOLAR);
    assert_eq!(turn(&mut router, 17, 10), [10]);
    assert_eq!(turn(&mut router, 10, 64), []);
    // Limited to the left half, it reaches 32 at the lowest.
    assert_eq!(turn(&mut router, 10, 1), []);
    assert_eq!(turn(&mut router, 10, 0), [32]);
}

const PLAIN_BIPOLAR: &str = "{ node = \"range\", out = [-0.5, 0.5] }";

#[test]
fn an_unplugged_controller_has_an_unknown_position() {
    let mut router = router("unplug", "knob", "unipolar", PLAIN);
    assert_eq!(turn(&mut router, 16, 50), [50]);
    let desk = router.input("desk").unwrap();
    router.unplug(desk, |_, message| panic!("unexpected {message:?}"));
    assert_eq!(turn(&mut router, 16, 90), []);
    assert_eq!(turn(&mut router, 16, 49), [49]);
}

#[test]
fn the_wait_is_reported_once() {
    let mut router = router("report", "knob", "unipolar", PLAIN);
    let mut waiting = |number, value| {
        turn(&mut router, number, value);
        let knob = router.input("knob");
        let list: Vec<_> = router.take_waiting().collect();
        assert!(list.iter().all(|w| Some(w.input) == knob));
        list.iter()
            .map(|w| (cc_value(&w.target), w.value))
            .collect::<Vec<_>>()
    };
    assert_eq!(waiting(17, 80), []);
    assert_eq!(waiting(16, 20), [(80, 20)]);
    assert_eq!(waiting(16, 30), []);
    // Another value to reach.
    assert_eq!(waiting(17, 70), []);
    assert_eq!(waiting(16, 31), [(70, 31)]);
    assert_eq!(waiting(16, 75), []);
    assert_eq!(waiting(17, 70), []);
    assert_eq!(waiting(16, 76), [(70, 76)]);
}

#[test]
fn mistakes() {
    let route = "[[routes]]\nfrom = \"knob\"\nuse = \"to_cc\"\nparams = { cc = 74, channel = 1 }\nto = \"synth\"\n";
    let cases = [
        (
            "cc = 16\npickup = true",
            "cc = 16\npickup = 1",
            "input `knob`: `pickup` must be true or false",
        ),
        (
            "cc = 16\npickup = true",
            "cc = 16\nas = \"selector\"\npickup = true",
            "input `knob`: `pickup` is for unipolar and bipolar controls, but this one is selector",
        ),
        (
            "cc = 10\npickup = true",
            "cc = 64\npickup = true",
            "input `pan`: `pickup` is for unipolar and bipolar controls, but this one is on_off",
        ),
        (
            "channel = 0\npickup = true",
            "channel = 0\nas = \"selector\"\npickup = true",
            "input `pot`: `pickup` is for unipolar and bipolar controls, but this one is selector",
        ),
        (
            "interrupt = \"GPIO17\" }",
            "interrupt = \"GPIO17\", pickup = true }",
            "input `button`: unknown key `pickup`",
        ),
    ];
    for (i, (old, new, expected)) in cases.into_iter().enumerate() {
        assert!(HARDWARE.contains(old), "{old}");
        let hardware = HARDWARE.replacen(old, new, 1);
        let errors = load(&format!("mistake_{i}"), &hardware, route, "").unwrap_err();
        assert_eq!(errors[0], expected);
    }
}

#[test]
fn a_useless_pickup_gives_a_warning() {
    let patch = PATCH
        .replace("TYPE", "unipolar")
        .replace("NODES", "{ node = \"mul\", with = [\"second\"] }");
    let patch = patch.replace("[outputs]", "second = \"unipolar\"\n[outputs]");
    let setup = "[[routes]]\nfrom = \"pot\"\nuse = \"to_cc\"\nparams = { cc = 7, channel = 1 }\nto = \"synth\"\n\
        [[routes]]\ninputs = { control = \"knob\", second = \"other\" }\nuse = \"test\"\nto = \"synth\"\n";
    let config = load("useless", HARDWARE, setup, &patch).unwrap();
    let mut warnings: Vec<_> = config.warnings.iter().map(ToString::to_string).collect();
    warnings.retain(|warning| warning.contains("pickup` has"));
    let reason = "`pickup` has no effect: no route turns this control alone into a CC";
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].ends_with(&format!("hardware.toml:12: input `knob`: {reason}")));
    assert!(warnings[1].ends_with(&format!("hardware.toml:18: input `pan`: {reason}")));
}

proptest! {
    /// Whatever the order of the movements, the value never jumps because of
    /// the knob by more than the knob itself has moved.
    #[test]
    fn it_never_jumps(movements in prop::collection::vec((any::<bool>(), 0_u8..=127), 1..60)) {
        let mut router = router("property", "knob", "unipolar", PLAIN);
        let (mut current, mut position) = (None::<u8>, None::<u8>);
        for (is_knob, value) in movements {
            let sent = turn(&mut router, if is_knob { 16 } else { 17 }, value);
            if is_knob {
                if let (Some(current), Some(new)) = (current, sent.last()) {
                    let moved = position.map_or(0, |position| position.abs_diff(value));
                    prop_assert!(new.abs_diff(current) <= moved);
                }
                position = Some(value);
            }
            current = sent.last().copied().or(current);
        }
    }
}
