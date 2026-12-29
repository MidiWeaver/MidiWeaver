//! `to_program` with a bank, which must reach the synthesizer with its program.

use std::fs;
use std::path::Path;

use midiweaver_core::config;
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;

const HARDWARE: &str = r#"
[inputs]
desk = { type = "midi", device = "a" }
one = { type = "cc", source = "desk", channel = 1, cc = 20, as = "on_off" }
two = { type = "cc", source = "desk", channel = 1, cc = 21, as = "on_off" }
three = { type = "cc", source = "desk", channel = 1, cc = 22, as = "on_off" }
knob = { type = "cc", source = "desk", channel = 1, cc = 23, as = "selector" }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0, as = "selector" }
other = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 1, as = "selector" }
[outputs]
synth = { type = "midi", device = "b" }
"#;

const CHOICE: &str = r#"{ from = "bank", options = [[63, 0], 8066] }"#;

fn patch(bank: &str) -> String {
    format!(
        r#"
[inputs]
program = {{ type = "selector", positions = 4 }}
bank = {{ type = "selector", positions = 2, optional = true }}
[outputs]
out = "midi"
[params]
fixed = {{ type = "bank", default = [1, 2] }}
live = {{ type = "selector", options = [[0, 1], 128], default = 0 }}
[[flows]]
from = "program"
through = [{{ node = "to_program", channel = 1, bank = {bank} }}]
to = "out"
"#
    )
}

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, bank: &str, setup: &str) -> Result<Router, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("banks_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/sounds.toml"), patch(bank)).unwrap();
    config::load(&dir)
        .map(|config| Router::new(&config))
        .map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

/// Connects `program` and maybe other keys.
fn route(program: &str, more: &str) -> String {
    format!(
        "[[routes]]\nuse = \"sounds\"\ninputs = {{ program = \"{program}\"{more} }}\noutputs = {{ out = \"synth\" }}\n"
    )
}

fn turn(router: &mut Router, number: u8, value: u8) -> Vec<Message> {
    let mut sent = Vec::new();
    let input = router.input("desk").unwrap();
    router.handle(input, &cc(number, value), |_, m| sent.push(m.clone()));
    sent
}

fn adc(router: &mut Router, pot: &str, raw: u16) -> Vec<Message> {
    let mut sent = Vec::new();
    let input = router.input(pot).unwrap();
    router.adc(input, raw, |_, m| sent.push(m.clone()));
    sent
}

const fn cc(number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel: 1,
        number,
        value,
    }
}

const fn program(number: u8) -> Message {
    Message::ProgramChange { channel: 1, number }
}

fn sound(coarse: u8, fine: u8, number: u8) -> Vec<Message> {
    vec![cc(0, coarse), cc(32, fine), program(number)]
}

#[test]
fn a_bank_is_a_pair_or_a_number() {
    for (name, bank, expected) in [
        ("pair", "[63, 2]", [63, 2]),
        ("number", "8066", [63, 2]),
        ("small", "2", [0, 2]),
        ("largest", "16383", [127, 127]),
        ("param", "\"$fixed\"", [1, 2]),
    ] {
        let mut router = load(name, bank, &route("knob", "")).unwrap();
        let [coarse, fine] = expected;
        assert_eq!(turn(&mut router, 23, 127), sound(coarse, fine, 3), "{name}");
        // The same position.
        assert_eq!(turn(&mut router, 23, 126), [], "{name}");
    }
}

/// Two of the buttons only differ by their bank.
#[test]
fn a_button_chooses_a_bank_and_a_program() {
    let setup = format!(
        "[selectors]\nprograms = {{ one = 2, two = 3, three = 2 }}\nbanks = {{ one = 0, two = 0, three = 1 }}\n{}",
        route("programs", ", bank = \"banks\"")
    );
    let mut router = load("buttons", CHOICE, &setup).unwrap();
    assert_eq!(turn(&mut router, 20, 127), sound(63, 0, 2));
    assert_eq!(turn(&mut router, 20, 0), []);
    assert_eq!(turn(&mut router, 21, 127), sound(63, 0, 3));
    assert_eq!(turn(&mut router, 20, 127), sound(63, 0, 2));
    assert_eq!(turn(&mut router, 22, 127), sound(63, 2, 2));
    // The one of the active sound.
    turn(&mut router, 22, 0);
    assert_eq!(turn(&mut router, 22, 127), []);
}

#[test]
fn what_is_not_known_yet_is_left_out() {
    let setup = "[selectors]\nbanks = { one = 0, two = 1 }\n".to_owned()
        + &route("knob", ", bank = \"banks\"");
    let mut router = load("unknown_bank", CHOICE, &setup).unwrap();
    assert_eq!(turn(&mut router, 23, 127), [program(3)]);
    assert_eq!(turn(&mut router, 21, 127), sound(63, 2, 3));

    let mut router = load("unknown_program", CHOICE, &setup).unwrap();
    assert_eq!(turn(&mut router, 21, 127), []);
    assert_eq!(turn(&mut router, 23, 127), sound(63, 2, 3));

    let mut router = load("not_connected", CHOICE, &route("knob", "")).unwrap();
    assert_eq!(turn(&mut router, 23, 127), [program(3)]);
}

/// Their noise filter must not hold back a part of the message.
#[test]
fn potentiometers_choose_the_bank_and_the_program() {
    let setup = route("pot", ", bank = \"other\"");
    let mut router = load("pots", CHOICE, &setup).unwrap();
    assert_eq!(adc(&mut router, "other", 0), []);
    assert_eq!(adc(&mut router, "pot", 0), sound(63, 0, 0));
    assert_eq!(adc(&mut router, "pot", 1), []);
    assert_eq!(adc(&mut router, "other", 1023), sound(63, 2, 0));
    // One step at a time, each position is still reached once.
    let sent: Vec<Message> = (1..=1023)
        .flat_map(|raw| adc(&mut router, "pot", raw))
        .collect();
    assert_eq!(sent, [1, 2, 3].map(|n| sound(63, 2, n)).concat());

    let mut router = load("pot_fixed", "[63, 2]", &route("pot", "")).unwrap();
    assert_eq!(adc(&mut router, "pot", 1023), sound(63, 2, 3));
}

/// Like the other parameters.
#[test]
fn a_live_parameter_waits_for_the_program() {
    let setup = "[selectors]\nbanks = { one = 0, two = 1 }\n".to_owned()
        + &route("knob", "")
        + "params = { live = \"banks\" }\n";
    let mut router = load("live", "\"$live\"", &setup).unwrap();
    assert_eq!(turn(&mut router, 23, 127), sound(0, 1, 3));
    assert_eq!(turn(&mut router, 21, 127), []);
    assert_eq!(turn(&mut router, 23, 0), sound(1, 0, 0));
}

#[test]
fn an_inactive_scene_sends_nothing() {
    let setup = r#"
start = "a"
controls.scene = { a = "one", b = "two" }
[[scenes.a.routes]]
from = "desk"
to = "synth"
[[scenes.b.routes]]
use = "sounds"
inputs = { program = "pot", bank = "other" }
to = "synth"
"#;
    let mut router = load("scenes", CHOICE, setup).unwrap();
    assert_eq!(adc(&mut router, "pot", 1023), []);
    assert_eq!(adc(&mut router, "other", 1023), []);
    assert_eq!(turn(&mut router, 21, 127), []);
    assert_eq!(adc(&mut router, "other", 0), sound(63, 0, 3));
}

#[test]
fn mistakes() {
    let value = "`bank` must be a number from 0 to 16383, a pair such as [63, 2], or a table with `from` and `options`";
    let option =
        "`bank`: each of `options` must be a number from 0 to 16383 or a pair such as [63, 2]";
    for (name, bank, expected) in [
        ("large", "16384", value),
        ("negative", "-1", value),
        ("float", "0.5", value),
        ("single", "[63]", value),
        ("triple", "[63, 2, 1]", value),
        ("pair_large", "[0, 128]", value),
        ("text", "\"bank\"", value),
        ("option", r#"{ from = "bank", options = [0, 0.5] }"#, option),
        (
            "key",
            r#"{ from = "bank", option = [0, 1] }"#,
            "`bank`: unknown key `option` (expected from or options)",
        ),
        (
            "no_from",
            "{ options = [0, 1] }",
            "`bank`: `from` must be the name of an input",
        ),
        (
            "one_option",
            r#"{ from = "bank", options = [0] }"#,
            "`bank`: `options` must be a list of 2 to 128 banks",
        ),
        (
            "input",
            r#"{ from = "banks", options = [0, 1] }"#,
            "`bank`: unknown input `banks`",
        ),
        (
            "output",
            r#"{ from = "bank", options = [0, 1, 2] }"#,
            "`bank`: input `bank` has 2 positions, but `options` has 3 banks",
        ),
    ] {
        let found = load(&format!("error_{name}"), bank, &route("knob", "")).unwrap_err();
        let expected = format!("patches/sounds.toml:12: node `to_program`: {expected}");
        assert_eq!(found.len(), 1, "{name}");
        assert!(found[0].ends_with(&expected), "{name}: {}", found[0]);
    }
}
