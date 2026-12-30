//! Flows that set a parameter instead of sending.

use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
desk = { type = "midi", device = "b" }
knob = { type = "cc", source = "desk", channel = 1, cc = 1 }
other = { type = "cc", source = "desk", channel = 1, cc = 2 }
pan = { type = "cc", source = "desk", channel = 1, cc = 10 }
kind = { type = "cc", source = "desk", channel = 1, cc = 3, as = "selector" }
go = { type = "cc", source = "desk", channel = 1, cc = 4, as = "on_off" }
enc = { type = "cc", source = "desk", channel = 1, cc = 20, right = 1, left = 127 }
button = { type = "switch", pin = "GPIO5" }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0 }
[outputs]
synth = { type = "midi", device = "c" }
"#;

/// A patch whose notes all have the velocity `$level`, set by `flows`.
fn patch(flows: &str) -> String {
    format!(
        r#"
[inputs]
keys = "midi"
a = {{ type = "unipolar", optional = true }}
b = {{ type = "unipolar", optional = true }}
[outputs]
out = "midi"
[params]
level = {{ type = "unipolar", default = 0.5 }}
top = {{ type = "unipolar", default = 1 }}
{flows}
[[flows]]
from = "keys"
through = [{{ node = "velocity", out = ["$level", "$level"] }}, {{ node = "velocity", out = [0, "$top"] }}]
to = "out"
"#
    )
}

fn flow(from: &str, through: &str, to: &str) -> String {
    format!("[[flows]]\nfrom = \"{from}\"\nthrough = [{through}]\nto = \"{to}\"\n")
}

fn route(inputs: &str) -> String {
    format!(
        "[[routes]]\nuse = \"test\"\ninputs = {{ keys = \"keys\", {inputs} }}\nto = \"synth\"\n"
    )
}

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("setters_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

fn router(name: &str, setup: &str, patch: &str) -> Router {
    Router::new(&load(name, setup, patch).unwrap())
}

fn handle(router: &mut Router, from: &str, message: &Message) -> Vec<Message> {
    let mut sent = Vec::new();
    let input = router.input(from).unwrap();
    router.handle(input, message, |_, message| sent.push(message.clone()));
    sent
}

/// Setting a parameter sends nothing.
fn turn(router: &mut Router, number: u8, value: u8) {
    let message = Message::ControlChange {
        channel: 1,
        number,
        value,
    };
    assert_eq!(handle(router, "desk", &message), []);
}

/// The velocity of a new note.
fn level(router: &mut Router) -> u8 {
    let (channel, note) = (1, 60);
    let sent = handle(
        router,
        "keys",
        &Message::NoteOn {
            channel,
            note,
            velocity: 100,
        },
    );
    let [Message::NoteOn { velocity, .. }] = sent[..] else {
        panic!("{sent:?}");
    };
    let release = Message::NoteOff {
        channel,
        note,
        velocity: 0,
    };
    assert_eq!(handle(router, "keys", &release).len(), 1);
    velocity
}

const HALF: &str = r#"{ node = "range", out = [0, 0.5] }"#;

#[test]
fn a_control_goes_through_nodes_before_the_parameter() {
    let patch = patch(&flow("a", HALF, "$level"));
    let mut router = router("nodes", &route("a = \"knob\""), &patch);
    assert_eq!(level(&mut router), 64);
    turn(&mut router, 1, 127);
    assert_eq!(level(&mut router), 64);
    turn(&mut router, 1, 64);
    assert_eq!(level(&mut router), 32);
}

#[test]
fn without_its_control_the_parameter_keeps_the_value_of_the_route() {
    let patch = patch(&flow("a", HALF, "$level"));
    let setup = route("") + "params = { level = 1 }\n";
    assert_eq!(level(&mut router("alone", &setup, &patch)), 127);
    // It can then follow a control directly.
    let setup = route("") + "params = { level = \"knob\" }\n";
    let mut free = router("free", &setup, &patch);
    turn(&mut free, 1, 127);
    assert_eq!(level(&mut free), 127);

    // Connected, it starts from there too.
    let setup = route("a = \"knob\"") + "params = { level = 1 }\n";
    let mut connected = router("connected", &setup, &patch);
    assert_eq!(level(&mut connected), 127);
    turn(&mut connected, 1, 0);
    assert_eq!(level(&mut connected), 1);

    let setup = route("a = \"knob\"") + "params = { level = \"other\" }\n";
    let errors = load("both", &setup, &patch).unwrap_err();
    assert!(
        errors[0].ends_with(
            "setup.toml:1: parameter `level` of patch `test` is set by a flow: it cannot also follow a control"
        ),
        "{errors:?}"
    );
}

#[test]
fn several_controls_make_one_parameter() {
    let patch = patch(&flow("a", r#"{ node = "mul", with = "b" }"#, "$level"));
    let setup = route("a = \"knob\", b = \"other\"");
    let mut router = router("mul", &setup, &patch);
    turn(&mut router, 1, 127);
    assert_eq!(level(&mut router), 127);
    turn(&mut router, 2, 64);
    assert_eq!(level(&mut router), 64);
    turn(&mut router, 1, 64);
    assert_eq!(level(&mut router), 32);
}

#[test]
fn the_last_control_that_moves_decides() {
    let both = flow("a", "", "$level") + &flow("b", HALF, "$level");
    let setups = [
        ("flows", route("a = \"knob\", b = \"other\""), patch(&both)),
        (
            "list",
            route("b = [\"knob\", \"other\"]"),
            patch(&flow("b", "", "$level")),
        ),
    ];
    for (name, setup, patch) in setups {
        let mut router = router(name, &setup, &patch);
        turn(&mut router, 1, 127);
        assert_eq!(level(&mut router), 127);
        turn(&mut router, 2, 0);
        assert_eq!(level(&mut router), 1);
        turn(&mut router, 1, 127);
        assert_eq!(level(&mut router), 127);
    }
}

#[test]
fn a_parameter_is_limited_to_its_type() {
    let patch = patch(&flow("a", r#"{ node = "range", out = [-3, 3] }"#, "$level"));
    let mut router = router("limited", &route("a = \"knob\""), &patch);
    turn(&mut router, 1, 127);
    assert_eq!(level(&mut router), 127);
    turn(&mut router, 1, 0);
    assert_eq!(level(&mut router), 1);
}

/// The same knob sets `top`, which the flow that sets `level` reads.
#[test]
fn the_order_in_the_file_does_not_matter() {
    let level_flow = flow("a", r#"{ node = "range", out = [0, "$top"] }"#, "$level");
    let top_flow = flow("a", HALF, "$top");
    for (name, flows) in [
        ("before", top_flow.clone() + &level_flow),
        ("after", level_flow + &top_flow),
    ] {
        let mut patch = patch(&flows);
        // Without the second use of `top`.
        patch = patch.replace(", { node = \"velocity\", out = [0, \"$top\"] }", "");
        let mut router = router(name, &route("a = \"knob\""), &patch);
        turn(&mut router, 1, 127);
        assert_eq!(level(&mut router), 64);
    }
}

/// `top` changes what the control that moved `level` last gives.
#[test]
fn a_setting_does_not_take_a_parameter_back() {
    let flows =
        flow("a", r#"{ node = "range", out = [0, "$top"] }"#, "$level") + &flow("b", "", "$level");
    let patch = patch(&flows).replace(", { node = \"velocity\", out = [0, \"$top\"] }", "");
    let setup = route("a = \"knob\", b = \"other\"") + "params = { top = \"pot\" }\n";
    let mut router = router("setting", &setup, &patch);
    let pot = router.input("pot").unwrap();
    let top = |router: &mut Router, raw| {
        router.adc(pot, raw, |_, message| panic!("{message:?}"));
    };
    // No control has moved `level` yet.
    top(&mut router, 1023);
    assert_eq!(level(&mut router), 64);
    turn(&mut router, 1, 127);
    assert_eq!(level(&mut router), 127);
    top(&mut router, 0);
    assert_eq!(level(&mut router), 1);
    turn(&mut router, 2, 64);
    assert_eq!(level(&mut router), 64);
    top(&mut router, 1023);
    assert_eq!(level(&mut router), 64);
}

#[test]
fn the_flows_that_send_keep_their_order() {
    let patch = r#"
[inputs]
keys = "midi"
knob = "unipolar"
[outputs]
out = "midi"
[params]
level = { type = "unipolar", default = 1 }
[[flows]]
from = "keys"
through = [{ node = "velocity", out = ["$level", "$level"] }]
to = "out"
[[flows]]
from = "keys"
through = [{ node = "transpose", semitones = 12 }]
to = "out"
[[flows]]
from = "knob"
to = "$level"
"#;
    let mut router = router("sending", &route("knob = \"knob\""), patch);
    let note = Message::NoteOn {
        channel: 1,
        note: 60,
        velocity: 1,
    };
    let sent = handle(&mut router, "keys", &note);
    assert!(matches!(
        sent[..],
        [
            Message::NoteOn { note: 60, .. },
            Message::NoteOn { note: 72, .. }
        ]
    ));
}

#[test]
fn an_encoder_starts_from_the_parameter() {
    let patch = patch(&flow("a", HALF, "$level"));
    let setup = route("a = \"enc\"") + "params = { level = 0.25 }\n";
    let mut router = router("encoder", &setup, &patch);
    assert_eq!(level(&mut router), 32);
    // Four clicks are a 16th of the travel, which is half as long here.
    for _ in 0..4 {
        turn(&mut router, 20, 1);
    }
    assert_eq!(level(&mut router), 35);
    for _ in 0..4 {
        turn(&mut router, 20, 127);
    }
    assert_eq!(level(&mut router), 32);
    for _ in 0..70 {
        turn(&mut router, 20, 1);
    }
    assert_eq!(level(&mut router), 64);
    turn(&mut router, 20, 127);
    assert_eq!(level(&mut router), 63);
}

#[test]
fn a_wired_switch_counts_from_the_start() {
    let patch = patch(&flow(
        "a",
        r#"{ node = "range", out = [0.25, 1] }"#,
        "$level",
    ));
    let mut router = router("switch", &route("a = \"button\""), &patch);
    let button = router.input("button").unwrap();
    router.init_switch(button, true);
    assert_eq!(level(&mut router), 127);
    router.switch(button, false, Duration::from_secs(1), |_, message| {
        panic!("{message:?}")
    });
    assert_eq!(level(&mut router), 32);
}

#[test]
fn a_potentiometer_ignores_its_noise() {
    let patch = patch(&flow("a", "", "$level"));
    let mut router = router("pot", &route("a = \"pot\""), &patch);
    let pot = router.input("pot").unwrap();
    // 508 / 1023 gives 63, and 510 would give 63.3.
    for (raw, expected) in [(508, 63), (505, 63), (500, 62), (1023, 127)] {
        router.adc(pot, raw, |_, message| panic!("{message:?}"));
        assert_eq!(level(&mut router), expected, "{raw}");
    }
}

/// The parameters of the other scenes keep up with their controls.
#[test]
fn a_scene_that_is_not_active_is_up_to_date() {
    let patch = patch(&flow("a", HALF, "$level"));
    let route = route("a = \"knob\"");
    let scene = |name| route.replace("[[routes]]", &format!("[[scenes.{name}.routes]]"));
    let setup = format!(
        "start = \"one\"\n[controls]\nscene = {{ two = \"go\" }}\n{}{}params = {{ top = 0.5 }}\n",
        scene("one"),
        scene("two")
    );
    let mut router = router("scenes", &setup, &patch);
    turn(&mut router, 1, 64);
    assert_eq!(level(&mut router), 32);
    turn(&mut router, 4, 127);
    assert_eq!(level(&mut router), 16);
}

#[test]
fn a_flow_can_set_a_selector_or_a_bipolar() {
    let patch = r#"
[inputs]
keys = "midi"
kind = { type = "selector", positions = 3 }
pan = "bipolar"
send = "unipolar"
[outputs]
out = "midi"
[params]
octave = { type = "selector", options = [-12, 0, 12], default = 1 }
low = { type = "bipolar", default = 0 }
[[flows]]
from = "kind"
to = "$octave"
[[flows]]
from = "pan"
through = [{ node = "range", out = [-0.5, 0.5] }]
to = "$low"
[[flows]]
from = "keys"
through = [{ node = "transpose", semitones = "$octave" }]
to = "out"
[[flows]]
from = "send"
through = [
  { node = "curve", in = [0, 1], out = ["$low", 1], as = "bipolar" },
  { node = "to_cc", cc = 10, channel = 1 },
]
to = "out"
"#;
    let setup = route("kind = \"kind\", pan = \"pan\", send = \"other\"");
    let mut router = router("types", &setup, patch);
    let note = |router: &mut Router, note| {
        let message = Message::NoteOn {
            channel: 1,
            note,
            velocity: 1,
        };
        match handle(router, "keys", &message)[..] {
            [Message::NoteOn { note, .. }] => note,
            ref other => panic!("{other:?}"),
        }
    };
    assert_eq!(note(&mut router, 60), 60);
    turn(&mut router, 3, 127);
    assert_eq!(note(&mut router, 61), 73);

    turn(&mut router, 10, 0);
    let bottom = Message::ControlChange {
        channel: 1,
        number: 2,
        value: 0,
    };
    let sent = handle(&mut router, "desk", &bottom);
    // -0.5, the centre being 64.
    assert_eq!(
        sent,
        [Message::ControlChange {
            channel: 1,
            number: 10,
            value: 32
        }]
    );
}

#[test]
fn mistakes() {
    let to_note = r#"{ node = "to_note", note = 60, channel = 1 }"#;
    let to_cc = r#"{ node = "to_cc", cc = 1, channel = 1 }"#;
    let bipolar = r#"{ node = "curve", in = [0, 1], out = [-1, 1], as = "bipolar" }"#;
    let up_to_top = r#"{ node = "range", out = [0, "$top"] }"#;
    let up_to_level = r#"{ node = "range", out = [0, "$level"] }"#;
    let cases = [
        (
            flow("a", "", "$lvel"),
            "14: unknown parameter `$lvel`".to_owned(),
        ),
        (
            flow("a", to_cc, "$level"),
            "14: parameter `level` expects on/off or unipolar 0..1 but receives other MIDI".into(),
        ),
        (
            flow("a", bipolar, "$level"),
            "14: parameter `level` expects on/off or unipolar 0..1 but receives bipolar -1..1"
                .into(),
        ),
        (
            flow("keys", "", "$level"),
            "14: parameter `level` expects on/off or unipolar 0..1 but receives note or other MIDI"
                .into(),
        ),
        (
            flow("a", to_note, "$level"),
            "13: node `to_note` expects on/off but receives unipolar 0..1".into(),
        ),
        (
            flow("a", up_to_level, "$level"),
            "14: parameter `level` depends on itself".into(),
        ),
        (
            flow("a", up_to_top, "$level") + &flow("b", up_to_level, "$top"),
            "14: parameter `level` depends on itself".into(),
        ),
        (
            "part = { type = \"channel\", default = 1 }\n".to_owned() + &flow("a", "", "$part"),
            "15: a flow cannot set parameter `part`: its type must be unipolar, bipolar, on_off, selector or duration"
                .into(),
        ),
        (
            "kind = { type = \"selector\", options = [1, 2], default = 0 }\n[inputs.kind]\ntype = \"selector\"\npositions = 3\n"
                .to_owned()
                + &flow("kind", "", "$kind"),
            "18: parameter `kind` has 2 options, but input `kind` has 3 positions".into(),
        ),
    ];
    for (i, (flows, expected)) in cases.into_iter().enumerate() {
        let errors = load(
            &format!("error_{i}"),
            &route("a = \"knob\""),
            &patch(&flows),
        );
        let errors = errors.unwrap_err();
        assert!(
            errors[0].ends_with(&format!("test.toml:{expected}")),
            "{errors:?}, not {expected}"
        );
    }
}

/// Setting it is not enough.
#[test]
fn a_parameter_that_nothing_reads_is_a_warning() {
    let patch = patch(&flow("a", "", "$spare")).replace(
        "[params]\n",
        "[params]\nspare = { type = \"unipolar\", default = 0 }\n",
    );
    let config = load("unread", &route("a = \"knob\""), &patch).unwrap();
    let reasons: Vec<_> = config.warnings.iter().map(|w| w.reason.as_str()).collect();
    assert_eq!(
        reasons,
        [
            "input `b` is not used by any flow",
            "parameter `spare` is not used by any flow"
        ]
    );
}
