//! Nodes that calculate with several inputs.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use midiweaver_core::config;
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;
use proptest::prelude::*;

/// CC 1 to 3 are `a`, `b` and `c`, CC 10 and 11 are the bipolar `x` and `y`.
const HARDWARE: &str = r#"
[inputs]
desk = { type = "midi", device = "a" }
a = { type = "cc", source = "desk", channel = 1, cc = 1 }
b = { type = "cc", source = "desk", channel = 1, cc = 2 }
c = { type = "cc", source = "desk", channel = 1, cc = 3 }
x = { type = "cc", source = "desk", channel = 1, cc = 10 }
y = { type = "cc", source = "desk", channel = 1, cc = 11, as = "bipolar" }
sound = { type = "cc", source = "desk", channel = 1, cc = 20, as = "selector" }
hold = { type = "cc", source = "desk", channel = 1, cc = 64 }
verse = { type = "cc", source = "desk", channel = 1, cc = 30, as = "on_off" }
chorus = { type = "cc", source = "desk", channel = 1, cc = 31, as = "on_off" }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0 }
pot2 = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 1 }
button = { type = "switch", chip = "mcp23017", bus = "i2c-1", pin = "GPA0", interrupt = "GPIO17" }
[outputs]
synth = { type = "midi", device = "b" }
"#;

/// The result goes to this CC.
const OUT: u8 = 7;

/// `name` must be unique, because tests run in parallel.
fn write(name: &str, setup: &str, patch: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("combine_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    dir
}

/// A patch with these inputs, whose flow starts at the first one.
fn patch(inputs: &[(&str, &str)], through: &str, cc: u8) -> String {
    let ports: Vec<String> = inputs
        .iter()
        .map(|(name, kind)| format!("{name} = {kind}\n"))
        .collect();
    format!(
        "[inputs]\n{}[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"{}\"\nthrough = [{through}, {{ node = \"to_cc\", cc = {cc}, channel = 1 }}]\nto = \"out\"\n",
        ports.concat(),
        inputs[0].0
    )
}

fn route(inputs: &str) -> String {
    format!("[[routes]]\nuse = \"test\"\ninputs = {{ {inputs} }}\nto = \"synth\"\n")
}

fn kind(input: &str) -> &'static str {
    match input {
        "x" | "y" => "\"bipolar\"",
        _ => "\"unipolar\"",
    }
}

/// Each input of the patch is the control with the same name.
fn router(name: &str, inputs: &[&str], through: &str) -> Router {
    let ports: Vec<_> = inputs.iter().map(|input| (*input, kind(input))).collect();
    let links: Vec<_> = inputs.iter().map(|i| format!("{i} = \"{i}\"")).collect();
    let dir = write(
        name,
        &route(&links.join(", ")),
        &patch(&ports, through, OUT),
    );
    Router::new(&config::load(&dir).unwrap())
}

fn cc(number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel: 1,
        number,
        value,
    }
}

fn send(router: &mut Router, number: u8, value: u8) -> Vec<Message> {
    let desk = router.input("desk").unwrap();
    let mut sent = Vec::new();
    router.handle(desk, &cc(number, value), |_, message| {
        sent.push(message.clone());
    });
    sent
}

/// The value sent when a CC arrives, `None` if nothing is.
fn turn(router: &mut Router, number: u8, value: u8) -> Option<u8> {
    match send(router, number, value).as_slice() {
        [] => None,
        [
            Message::ControlChange {
                channel: 1,
                number: OUT,
                value,
            },
        ] => Some(*value),
        other => panic!("{other:?}"),
    }
}

fn adc(router: &mut Router, name: &str, raw: u16) -> Vec<Message> {
    let input = router.input(name).unwrap();
    let mut sent = Vec::new();
    router.adc(input, raw, |_, message| sent.push(message.clone()));
    sent
}

#[test]
fn each_operation() {
    // (node, with a = 100 alone, then b = 40, then c = 20)
    let cases = [
        ("sum", 100, Some(127), None),
        ("diff", 100, Some(60), Some(40)),
        ("avg", 100, Some(70), Some(53)),
        ("mul", 100, Some(31), Some(5)),
        ("min", 100, Some(40), Some(20)),
        ("max", 100, None, None),
    ];
    for (node, alone, two, three) in cases {
        let through = format!("{{ node = \"{node}\", with = [\"b\", \"c\"] }}");
        let mut router = router(&format!("each_{node}"), &["a", "b", "c"], &through);
        assert_eq!(turn(&mut router, 1, 100), Some(alone), "{node}");
        assert_eq!(turn(&mut router, 2, 40), two, "{node}");
        assert_eq!(turn(&mut router, 3, 20), three, "{node}");
    }
}

#[test]
fn an_unknown_input_is_left_out() {
    for (node, b, a) in [
        ("sum", Some(40), Some(50)),
        ("avg", Some(40), Some(25)),
        ("mul", Some(40), Some(3)),
        ("min", Some(40), Some(10)),
        ("max", Some(40), None),
        // Nothing to subtract from.
        ("diff", None, Some(0)),
    ] {
        let through = format!("{{ node = \"{node}\", with = \"b\" }}");
        let mut router = router(&format!("unknown_{node}"), &["a", "b"], &through);
        assert_eq!(turn(&mut router, 2, 40), b, "{node}");
        assert_eq!(turn(&mut router, 1, 10), a, "{node}");
    }
}

#[test]
fn a_bipolar_input_makes_a_bipolar_result() {
    // The result is bipolar even when the only value known is not.
    let mut mixed = router("mixed", &["a", "x"], r#"{ node = "sum", with = "x" }"#);
    assert_eq!(turn(&mut mixed, 1, 0), Some(64));
    assert_eq!(turn(&mut mixed, 10, 0), Some(0));
    assert_eq!(turn(&mut mixed, 1, 127), Some(64));

    let mut second = router("second", &["a", "x"], r#"{ node = "sum", with = "x" }"#);
    assert_eq!(turn(&mut second, 10, 32), Some(32));

    let mut both = router("both", &["x", "y"], r#"{ node = "diff", with = "y" }"#);
    assert_eq!(turn(&mut both, 10, 127), Some(127));
    assert_eq!(turn(&mut both, 11, 127), Some(64));

    // The depth of a pitch wheel or of a pan.
    let mut depth = router("depth", &["a", "x"], r#"{ node = "mul", with = "x" }"#);
    turn(&mut depth, 1, 0);
    assert_eq!(turn(&mut depth, 10, 0), None);
    assert_eq!(turn(&mut depth, 1, 127), Some(0));

    // Still true after another calculation.
    let through = r#"{ node = "mul", with = "b" }, { node = "sum", with = "x" }, { node = "mul", with = "b" }"#;
    let mut chain = router("bipolar_chain", &["a", "b", "x"], through);
    assert_eq!(turn(&mut chain, 2, 0), Some(64));
}

#[test]
fn abs_makes_a_value_positive() {
    let mut wheel = router("abs", &["x"], r#"{ node = "abs" }"#);
    let results: Vec<_> = [0, 32, 64, 96, 127]
        .into_iter()
        .map(|value| turn(&mut wheel, 10, value).unwrap())
        .collect();
    // There is one step less above the centre than below.
    assert_eq!(results, [127, 64, 0, 65, 127]);

    // The distance between two knobs.
    let through = r#"{ node = "diff", with = "b" }, { node = "abs" }"#;
    let mut distance = router("distance", &["a", "b"], through);
    turn(&mut distance, 1, 30);
    assert_eq!(turn(&mut distance, 2, 100), Some(70));
    assert_eq!(turn(&mut distance, 1, 127), Some(27));
}

#[test]
fn operations_follow_one_another() {
    // A tenth of `b` is added, then `c` takes a part of the whole.
    let through = r#"{ node = "range", out = [0, 0.1] }, { node = "sum", with = "a" }, { node = "mul", with = "c" }"#;
    let mut chain = router("chain", &["b", "a", "c"], through);
    // `b` is unknown: `a` starts at the `sum`, after the `range`.
    assert_eq!(turn(&mut chain, 1, 100), Some(100));
    assert_eq!(turn(&mut chain, 2, 127), Some(113));
    assert_eq!(turn(&mut chain, 3, 0), Some(0));
    assert_eq!(turn(&mut chain, 1, 0), None);
    assert_eq!(turn(&mut chain, 3, 127), Some(13));

    // Only the last calculation knows a value.
    let mut late = router("late", &["b", "a", "c"], through);
    assert_eq!(turn(&mut late, 3, 50), Some(50));

    // Nothing to subtract from, so nothing goes on.
    let through = r#"{ node = "diff", with = "b" }, { node = "mul", with = "c" }"#;
    let mut stopped = router("stopped", &["a", "b", "c"], through);
    assert_eq!(turn(&mut stopped, 3, 50), None);
}

#[test]
fn one_control_may_have_two_roles() {
    let mut router = router("square", &["a"], r#"{ node = "mul", with = "a" }"#);
    // Sent once, with the new value on both sides.
    assert_eq!(turn(&mut router, 1, 127), Some(127));
    assert_eq!(turn(&mut router, 1, 64), Some(32));
}

#[test]
fn the_noise_of_potentiometers_sends_nothing() {
    let mut router = router(
        "noise",
        &["pot", "pot2"],
        r#"{ node = "sum", with = "pot2" }"#,
    );
    adc(&mut router, "pot", 300);
    adc(&mut router, "pot2", 300);
    for raw in [298, 301, 303, 297, 300] {
        assert!(adc(&mut router, "pot", raw).is_empty());
        assert!(adc(&mut router, "pot2", raw).is_empty());
    }
    assert_eq!(adc(&mut router, "pot2", 320), [cc(OUT, 77)]);
    // The ends are reached, even by less than the deadband.
    adc(&mut router, "pot", 0);
    adc(&mut router, "pot2", 1021);
    adc(&mut router, "pot", 2);
    assert_eq!(adc(&mut router, "pot2", 1023), []);
    adc(&mut router, "pot2", 3);
    assert_eq!(adc(&mut router, "pot2", 0), []);
    assert_eq!(adc(&mut router, "pot", 1023), [cc(OUT, 127)]);
}

#[test]
fn a_switch_counts_from_the_start() {
    let mut router = router(
        "switch",
        &["a", "button"],
        r#"{ node = "mul", with = "button" }"#,
    );
    let button = router.input("button").unwrap();
    router.init_switch(button, false);
    // Open: 0. Without its state, 100 would be sent.
    assert_eq!(turn(&mut router, 1, 100), Some(0));
    let mut sent = Vec::new();
    router.switch(button, true, Duration::from_secs(1), |_, message| {
        sent.push(message.clone());
    });
    assert_eq!(sent, [cc(OUT, 100)]);
}

#[test]
fn an_optional_input_can_be_left_out() {
    let ports = [
        ("a", "\"unipolar\""),
        ("b", "{ type = \"unipolar\", optional = true }"),
    ];
    let patch = patch(&ports, r#"{ node = "mul", with = "b" }"#, OUT);
    let dir = write("optional", &route("a = \"a\""), &patch);
    let mut router = Router::new(&config::load(&dir).unwrap());
    assert_eq!(turn(&mut router, 1, 100), Some(100));
}

#[test]
fn an_inactive_scene_keeps_up_without_sending() {
    let setup = "start = \"verse\"\n[controls]\nscene = { verse = \"verse\", chorus = \"chorus\" }\n\
        [[scenes.verse.routes]]\nfrom = \"desk\"\nto = \"synth\"\n\
        [[scenes.chorus.routes]]\nuse = \"test\"\ninputs = { a = \"a\", b = \"b\" }\nto = \"synth\"\n";
    let ports = [("a", "\"unipolar\""), ("b", "\"unipolar\"")];
    let patch = patch(&ports, r#"{ node = "mul", with = "b" }"#, OUT);
    let dir = write("scenes", setup, &patch);
    let mut router = Router::new(&config::load(&dir).unwrap());
    assert_eq!(send(&mut router, 1, 100), [cc(1, 100)]);
    assert_eq!(send(&mut router, 2, 64), [cc(2, 64)]);
    send(&mut router, 31, 127);
    // Both positions are known.
    assert_eq!(send(&mut router, 1, 127), [cc(OUT, 64)]);
}

#[test]
fn a_pedal_is_released_whichever_input_moves() {
    let ports = [("hold", "\"unipolar\""), ("b", "\"unipolar\"")];
    let patch = patch(&ports, r#"{ node = "mul", with = "b" }"#, 64);
    let setup = route("hold = \"hold\", b = \"b\"");
    let mut router = Router::new(&config::load(&write("pedal", &setup, &patch)).unwrap());
    let desk = router.input("desk").unwrap();
    let unplug = |router: &mut Router| {
        let mut sent = Vec::new();
        router.unplug(desk, |_, message| sent.push(message.clone()));
        sent
    };

    assert_eq!(send(&mut router, 64, 127), [cc(64, 127)]);
    assert_eq!(send(&mut router, 2, 0), [cc(64, 0)]);
    assert!(unplug(&mut router).is_empty());
    assert_eq!(send(&mut router, 2, 127), [cc(64, 127)]);
    // Unplugged while down: released, and able to go down again.
    assert_eq!(unplug(&mut router), [cc(64, 0)]);
    assert_eq!(send(&mut router, 64, 127), [cc(64, 127)]);
}

#[test]
fn constants() {
    // (nodes, with a = 100 alone)
    let cases = [
        (r#"{ node = "sum", with = 0.1 }"#, 113),
        (r#"{ node = "diff", with = 0.1 }"#, 87),
        (r#"{ node = "avg", with = [0, 0.6] }"#, 59),
        (r#"{ node = "mul", with = 0.5 }"#, 50),
        (r#"{ node = "min", with = 0.5 }"#, 64),
        (r#"{ node = "max", with = 1 }"#, 127),
        // The limit comes last, wherever the constants are.
        (
            r#"{ node = "mul", with = 2 }, { node = "min", with = 0.5 }"#,
            64,
        ),
    ];
    for (i, (through, expected)) in cases.into_iter().enumerate() {
        let mut router = router(&format!("constant_{i}"), &["a"], through);
        assert_eq!(turn(&mut router, 1, 100), Some(expected), "{through}");
    }
}

/// The order in the list does not matter, and a constant alone sends nothing.
#[test]
fn constants_and_inputs() {
    for (i, with) in [r#"["b", 0.1]"#, r#"[0.1, "b"]"#].iter().enumerate() {
        let through = format!(r#"{{ node = "sum", with = {with} }}"#);
        let mut router = router(&format!("mixed_{i}"), &["a", "b", "c"], &through);
        assert_eq!(turn(&mut router, 3, 50), None);
        assert_eq!(turn(&mut router, 2, 20), Some(33));
        assert_eq!(turn(&mut router, 1, 50), Some(83));
        assert_eq!(turn(&mut router, 2, 0), Some(63));
    }
}

/// With constants only, a flow has nothing to wait for: `pickup` and the
/// deadband work as after `range`.
#[test]
fn constants_leave_a_control_alone() {
    let hardware = HARDWARE.replace("cc = 1 }", "cc = 1, pickup = true }");
    let dir = write(
        "alone",
        &(route("a = \"a\"") + "[[routes]]\nfrom = \"desk\"\nto = \"synth\"\n"),
        &patch(
            &[("a", "\"unipolar\"")],
            r#"{ node = "mul", with = 0.5 }"#,
            OUT,
        ),
    );
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    let config = config::load(&dir).unwrap();
    assert_eq!(config.warnings, []);
    let mut router = Router::new(&config);
    assert_eq!(send(&mut router, OUT, 30), [cc(OUT, 30)]);
    // Only the route to the synth: 20 is still below 30.
    assert_eq!(send(&mut router, 1, 40), [cc(1, 40)]);
    assert_eq!(send(&mut router, 1, 70), [cc(OUT, 35), cc(1, 70)]);
}

#[test]
fn a_large_constant_gives_a_warning() {
    let dir = write(
        "large",
        &route("a = \"a\""),
        &patch(
            &[("a", "\"unipolar\"")],
            r#"{ node = "min", with = 100 }"#,
            OUT,
        ),
    );
    let warnings = config::load(&dir).unwrap().warnings;
    assert_eq!(
        warnings[0].reason,
        "node `min`: `with` has a number beyond 10: the usual values go up to 1, not 127"
    );
}

#[test]
fn mistakes() {
    let two = [("a", "\"unipolar\""), ("b", "\"unipolar\"")];
    let both = "a = \"a\", b = \"b\"";
    let sound = [
        ("a", "\"unipolar\""),
        ("b", "{ type = \"selector\", positions = 4 }"),
    ];
    let keys = [("a", "\"midi\""), ("b", "\"unipolar\"")];
    let cases: [(&[_], &str, &str, &str); 9] = [
        (
            &two,
            both,
            r#"{ node = "mul" }"#,
            "patches/test.toml:8: node `mul`: missing key `with`",
        ),
        (
            &two,
            both,
            r#"{ node = "mul", with = ["b", true] }"#,
            "patches/test.toml:8: node `mul`: `with` must be the name of an input, a number, or a list of them",
        ),
        (
            &two,
            both,
            r#"{ node = "mul", with = ["b", "b"] }"#,
            "patches/test.toml:8: node `mul`: `with` contains `b` twice",
        ),
        (
            &two,
            both,
            r#"{ node = "mul", with = "fader" }"#,
            "patches/test.toml:8: node `mul`: `with`: unknown input `fader`",
        ),
        (
            &sound,
            "a = \"a\", b = \"sound\"",
            r#"{ node = "mul", with = "b" }"#,
            "patches/test.toml:8: node `mul`: `with`: input `b` is selector (expected unipolar, bipolar or on_off)",
        ),
        (
            &keys,
            "a = \"desk\", b = \"b\"",
            r#"{ node = "mul", with = "b" }"#,
            "patches/test.toml:8: node `mul` expects on/off or unipolar 0..1 or bipolar -1..1 but receives note or other MIDI",
        ),
        (
            &two,
            both,
            // It gives a bipolar value.
            r#"{ node = "curve", in = [0, 1], out = [-1, 1], as = "bipolar" }, { node = "sum", with = "b" }, { node = "curve", in = [0, 1], out = [0, 1] }"#,
            "patches/test.toml:8: node `curve`: `in` must start with -1, because it receives bipolar -1..1",
        ),
        (
            &two,
            "a = [\"a\", \"c\"], b = \"b\"",
            r#"{ node = "mul", with = "b" }"#,
            "setup.toml:1: input `a` of patch `test` is combined with others: it can only be connected to one control",
        ),
        (
            &two,
            "a = \"a\", b = [\"b\", \"c\"]",
            r#"{ node = "mul", with = "b" }"#,
            "setup.toml:1: input `b` of patch `test` is combined with others: it can only be connected to one control",
        ),
    ];
    for (i, (ports, links, through, expected)) in cases.into_iter().enumerate() {
        let name = format!("mistake_{i}");
        let dir = write(&name, &route(links), &patch(ports, through, OUT));
        let errors: Vec<String> = config::load(&dir)
            .expect_err(expected)
            .iter()
            .map(|error| {
                error
                    .to_string()
                    .replace(&format!("{}/", dir.display()), "")
            })
            .collect();
        assert_eq!(errors, [expected]);
    }
}

proptest! {
    /// Only the last positions count, and the same CC is never sent twice in a
    /// row.
    #[test]
    fn the_order_of_the_moves_does_not_matter(
        moves in proptest::collection::vec((1..=3u8, 0..=127u8), 1..60),
    ) {
        let through = r#"{ node = "sum", with = "b" }, { node = "mul", with = "c" }"#;
        let mut router = router("order", &["a", "b", "c"], through);
        let (mut positions, mut last) = ([None; 3], None);
        for (number, value) in moves {
            positions[usize::from(number) - 1] = Some(f64::from(value) / 127.0);
            if let Some(sent) = turn(&mut router, number, value) {
                prop_assert_ne!(last, Some(sent));
                last = Some(sent);
            }
            let sum = match (positions[0], positions[1]) {
                (None, None) => None,
                (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
            };
            let result = match (sum, positions[2]) {
                (Some(sum), c) => sum * c.unwrap_or(1.0),
                (None, c) => c.unwrap(),
            };
            let expected = (result * 127.0).round().clamp(0.0, 127.0);
            prop_assert_eq!(last.map(f64::from), Some(expected));
        }
    }
}
