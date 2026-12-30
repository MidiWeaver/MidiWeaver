//! Routes and patches: what they become, and the mistakes that are reported.

use std::fs;
use std::path::{Path, PathBuf};

use midiweaver_core::config::{self, Control, Flow, MessageType, Node, Selection};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
pads = { type = "midi", device = "b" }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0 }
button = { type = "switch", chip = "mcp23017", bus = "i2c-1", pin = "GPA0", interrupt = "GPIO17" }
[outputs]
synth = { type = "midi", device = "c" }
module = { type = "midi", device = "d" }
"#;

const CHORD_BASS: &str = r#"
[inputs]
keys = "midi"
knob = { type = "unipolar", optional = true }

[outputs]
out = "midi"

[params]
chord = { type = "selector", options = [[0, 4, 7], [0, 3, 7]], default = 0 }
high = { type = "unipolar", default = 0.8 }
bass = { type = "channel" }

[[flows]]
from = "keys"
through = [
  { node = "filter", type = "note", channels = [1, "$bass"] },
  { node = "chord", intervals = "$chord" },
]
to = "out"

[[flows]]
from = "knob"
through = [
  { node = "range", out = [0.2, "$high"] },
  { node = "to_cc", cc = 74, channel = "$bass" },
]
to = "out"
"#;

/// `name` must be unique, because tests run in parallel.
fn write(name: &str, setup: &str, patches: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("patches_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    for (patch, text) in patches {
        fs::write(dir.join(format!("patches/{patch}.toml")), text).unwrap();
    }
    dir
}

#[track_caller]
fn flows(name: &str, setup: &str) -> Vec<Flow> {
    let dir = write(name, setup, &[("chord-bass", CHORD_BASS)]);
    config::load(&dir).unwrap().setup.flows
}

/// Errors as `file:line: reason`, without the directory.
fn errors(name: &str, setup: &str, patches: &[(&str, &str)]) -> String {
    let dir = write(name, setup, patches);
    let errors = config::load(&dir).expect_err(name);
    let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
    errors
        .join("\n")
        .replace(&format!("{}/", dir.display()), "")
}

fn flow(from: &str, through: Vec<Node>, to: &str) -> Flow {
    Flow {
        scene: None,
        from: Some(Control::Input(from.into())),
        positions: None,
        through,
        live: Vec::new(),
        to: to.into(),
    }
}

#[test]
fn parameters_replace_their_names() {
    let setup = r#"
[[routes]]
use = "chord-bass"
inputs = { keys = "keys", knob = "pot" }
to = "synth"
params = { chord = 1, bass = 3 }
"#;
    let notes = Node::Filter {
        keep: Selection {
            types: Some(vec![MessageType::Note]),
            channels: Some(vec![1, 3]),
            cc: None,
        },
        except: Selection::default(),
    };
    let chord = Node::Chord {
        intervals: vec![0, 3, 7],
    };
    let range = Node::Range { out: [0.2, 0.8] };
    let to_cc = Node::ToCc { cc: 74, channel: 3 };
    assert_eq!(
        flows("params", setup),
        [
            flow("keys", vec![notes, chord], "synth"),
            flow("pot", vec![range, to_cc], "synth"),
        ]
    );
}

#[test]
fn an_optional_input_may_be_left_out() {
    // The channel list then holds the same number twice, which is harmless.
    let setup = r#"
[[routes]]
use = "chord-bass"
inputs = { keys = "keys" }
to = "synth"
params = { bass = 1 }
"#;
    let flows = flows("optional", setup);
    assert_eq!(flows.len(), 1);
    assert!(matches!(
        &flows[0].through[0],
        Node::Filter { keep: Selection { channels: Some(channels), .. }, .. } if *channels == [1, 1]
    ));
}

#[test]
fn lists_connect_every_device() {
    let setup = r#"
[[routes]]
from = ["keys", "pads"]
to = ["synth", "module"]
"#;
    let ends: Vec<_> = flows("lists", setup)
        .into_iter()
        .map(|flow| (flow.from, flow.to))
        .collect();
    let expected = [
        ("keys", "synth"),
        ("pads", "synth"),
        ("keys", "module"),
        ("pads", "module"),
    ];
    let input = |name: &str| Some(Control::Input(name.into()));
    assert_eq!(ends, expected.map(|(a, b)| (input(a), b.into())));
}

#[test]
fn a_note_held_on_two_devices_stops_with_the_last() {
    let setup = "[[routes]]\nfrom = [\"keys\", \"pads\"]\nto = \"synth\"\n";
    let mut router = Router::new(&config::load(&write("held", setup, &[])).unwrap());
    let (channel, note) = (1, 60);
    let on = Message::NoteOn {
        channel,
        note,
        velocity: 90,
    };
    let off = Message::NoteOff {
        channel,
        note,
        velocity: 0,
    };
    let mut sent = Vec::new();
    for (from, message) in [("keys", &on), ("pads", &on), ("keys", &off), ("pads", &off)] {
        let input = router.input(from).unwrap();
        router.handle(input, message, |_, message| sent.push(message.clone()));
    }
    // One note off per note on, in case the synth started two voices.
    assert_eq!(sent, [on.clone(), on, off.clone(), off]);
}

#[test]
fn a_note_that_never_stops_gets_a_limited_number_of_note_offs() {
    let setup = "[[routes]]\nfrom = \"keys\"\nto = \"synth\"\n";
    let mut router = Router::new(&config::load(&write("burst", setup, &[])).unwrap());
    let input = router.input("keys").unwrap();
    let on = Message::NoteOn {
        channel: 10,
        note: 36,
        velocity: 90,
    };
    for unplugged in [true, false] {
        for _ in 0..300 {
            router.handle(input, &on, |_, _| {});
        }
        let mut count = 0;
        let send = |_, message: &Message| {
            count += usize::from(matches!(message, Message::NoteOff { .. }));
        };
        if unplugged {
            router.unplug(input, send);
        } else {
            router.panic(send);
        }
        assert_eq!(count, 16);
    }
}

#[test]
fn system_patches() {
    let setup = r#"
[[routes]]
from = "keys"
use = "set_channel"
params = { channel = 5 }
to = "synth"
[[routes]]
from = ["pot", "button"]
use = "to_cc"
params = { cc = 7, channel = 2 }
to = "synth"
[[routes]]
from = "button"
use = "to_note"
params = { note = 36, channel = 10, velocity = 1 }
to = "synth"
"#;
    let to_cc = Node::ToCc { cc: 7, channel: 2 };
    let to_note = Node::ToNote {
        note: 36,
        channel: 10,
        velocity: 1.0,
    };
    assert_eq!(
        flows("system", setup),
        [
            flow("keys", vec![Node::SetChannel { channel: 5 }], "synth"),
            flow("pot", vec![to_cc.clone()], "synth"),
            // A switch counts as 0 or 1.
            flow("button", vec![to_cc], "synth"),
            flow("button", vec![to_note], "synth"),
        ]
    );
}

#[test]
fn routes_outside_scenes_run_first() {
    let scene = "[[scenes.main.routes]]\nfrom = \"pads\"\nto = \"synth\"\n";
    let common = "[[routes]]\nfrom = \"keys\"\nto = \"synth\"\n";
    let setup = format!("start = \"main\"\n{scene}{common}");
    let from: Vec<_> = flows("order", &setup)
        .into_iter()
        .filter_map(|flow| flow.from)
        .collect();
    assert_eq!(
        from,
        ["keys", "pads"].map(|name| Control::Input(name.into()))
    );
}

#[test]
fn route_mistakes() {
    for (i, (route, expected)) in [
        ("to = \"synth\"", "1: missing key `from`"),
        (
            "from = \"kyes\"\nto = \"synth\"",
            "2: unknown input `kyes`",
        ),
        (
            "from = \"keys\"\nto = \"keys\"",
            "3: unknown output `keys`",
        ),
        (
            "from = \"pot\"\nto = \"synth\"",
            "2: input `in` of patch `thru` expects midi, but `pot` is unipolar",
        ),
        (
            "from = [\"keys\", \"button\"]\nto = \"synth\"",
            "2: input `in` of patch `thru` expects midi, but `button` is on_off",
        ),
        (
            "from = [\"keys\", \"keys\"]\nto = \"synth\"",
            "2: `from` contains `keys` twice",
        ),
        (
            "from = []\nto = \"synth\"",
            "2: `from` must be the name of an input or a list of names",
        ),
        (
            "from = \"keys\"\ninputs = { in = \"keys\" }\nto = \"synth\"",
            "2: `from` and `inputs` cannot be used together",
        ),
        (
            "inputs = { keys = \"keys\", in = \"keys\" }\nto = \"synth\"",
            "2: patch `thru` has no input `keys`",
        ),
        (
            "from = \"keys\"\nto = \"synth\"\nuse = \"chrod\"",
            "4: unknown patch `chrod`: there is no patches/chrod.toml",
        ),
        (
            "from = \"keys\"\nto = \"synth\"\nuse = \"../secret\"",
            "4: wrong patch name `../secret`: use letters, digits, `-` and `_`",
        ),
        (
            "from = \"keys\"\nto = \"synth\"\nuse = \"set_channel\"",
            "1: parameter `channel` of patch `set_channel` needs a value",
        ),
        (
            "from = \"keys\"\nto = \"synth\"\nuse = \"set_channel\"\nparams = { channel = 17 }",
            "5: parameter `channel` of patch `set_channel` must be an integer from 1 to 16",
        ),
        (
            "from = \"keys\"\nto = \"synth\"\nparams = { channel = 1 }",
            "4: patch `thru` has no parameter `channel`",
        ),
        (
            "from = \"keys\"\nto = \"synth\"\nuse = \"chord-bass\"\nparams = { bass = 1 }",
            "2: patch `chord-bass` has several inputs: use `inputs`",
        ),
        (
            "inputs = { knob = \"pot\" }\nto = \"synth\"\nuse = \"chord-bass\"\nparams = { bass = 1 }",
            "1: input `keys` of patch `chord-bass` is not connected",
        ),
        (
            "inputs = { keys = \"keys\" }\nto = \"synth\"\nuse = \"chord-bass\"\nparams = { bass = 1, chord = 2 }",
            "5: parameter `chord` of patch `chord-bass` must be an integer from 0 to 1, or the name of a control",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let setup = format!("[[routes]]\n{route}\n");
        let found = errors(&format!("route_{i}"), &setup, &[("chord-bass", CHORD_BASS)]);
        assert_eq!(found, format!("setup.toml:{expected}"));
    }
}

#[test]
fn a_route_needs_a_connected_flow() {
    let patch = r#"
[inputs]
a = { type = "midi", optional = true }
[outputs]
out = "midi"
[[flows]]
from = "a"
to = "out"
"#;
    let setup = "[[routes]]\nuse = \"all-optional\"\nto = \"synth\"\n";
    assert_eq!(
        errors("nothing", setup, &[("all-optional", patch)]),
        "setup.toml:1: no flow of patch `all-optional` is connected at both ends"
    );
}

#[test]
fn system_names_are_reserved() {
    let setup = "[[routes]]\nfrom = \"keys\"\nto = \"synth\"\n";
    assert_eq!(
        errors("reserved", setup, &[("thru", CHORD_BASS)]),
        "patches/thru.toml: `thru` is the name of a system patch: rename this file"
    );
}

/// Replaces a part of `CHORD_BASS`. The patch is wrong whatever the route, and
/// its problems are reported once even if two routes use it.
#[test]
fn patch_mistakes() {
    let route = "[[routes]]\nuse = \"chord-bass\"\ninputs = { keys = \"keys\" }\nto = \"synth\"\nparams = { bass = 2 }\n";
    for (i, (old, new, expected)) in [
        (
            "keys = \"midi\"",
            "keys = 1",
            "3: input `keys`: expected a type such as \"midi\", or a table",
        ),
        (
            "optional = true",
            "optional = 1",
            "4: input `knob`: `optional` must be true or false",
        ),
        (
            "optional = true",
            "option = true",
            "4: input `knob`: unknown key `option`",
        ),
        (
            "\"unipolar\", default = 0.8",
            "\"unipolar\"",
            "11: parameter `high`: type `unipolar` needs a `default`",
        ),
        (
            "default = 0.8",
            "default = 100",
            "11: parameter `high`: `default` must be a number from 0 to 1",
        ),
        (
            "[0, 3, 7]], default = 0",
            "[0, 3, 7]], default = 2",
            "10: parameter `chord`: `default` must be an integer from 0 to 1",
        ),
        (
            "type = \"channel\"",
            "type = \"velocity\"",
            "12: parameter `bass`: unknown type `velocity` (expected unipolar, bipolar, on_off, selector, channel, note, cc, semitones, intervals, bank or duration)",
        ),
        (
            "[0, 3, 7]]",
            "[0, 3, 200]]",
            "18: node `chord`: `intervals` expects intervals, which `$chord` (selector) does not give",
        ),
        (
            "cc = 74",
            "cc = \"$bass\"",
            "26: node `to_cc`: `cc` expects cc, which `$bass` (channel) does not give",
        ),
        (
            "cc = 74",
            "cc = \"$knob\"",
            "26: node `to_cc`: unknown parameter `$knob`",
        ),
        (
            "type = \"note\"",
            "type = \"$bass\"",
            "17: node `filter`: `type` cannot take a parameter",
        ),
        (
            "from = \"knob\"",
            "from = \"pot\"",
            "23: unknown input `pot`",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(CHORD_BASS.contains(old), "{old}");
        let patch = CHORD_BASS.replacen(old, new, 1);
        let setup = format!("{route}{route}");
        let found = errors(&format!("patch_{i}"), &setup, &[("chord-bass", &patch)]);
        assert_eq!(found, format!("patches/chord-bass.toml:{expected}"));
    }
}

#[test]
fn unused_declarations_are_warnings() {
    let patch = r#"
[inputs]
in = "midi"
other = { type = "unipolar", optional = true }
[outputs]
out = "midi"
spare = { type = "midi", optional = true }
[params]
low = { type = "note", default = 0 }
[[flows]]
from = "in"
to = "out"
"#;
    let setup =
        "[[routes]]\nuse = \"spare\"\ninputs = { in = \"keys\" }\noutputs = { out = \"synth\" }\n";
    let config = config::load(&write("unused", setup, &[("spare", patch)])).unwrap();
    let warnings: Vec<_> = config
        .warnings
        .into_iter()
        .map(|warning| (warning.line.unwrap(), warning.reason))
        .collect();
    let expected = [
        (4, "input `other` is not used by any flow"),
        (7, "output `spare` is not used by any flow"),
        (9, "parameter `low` is not used by any flow"),
    ];
    assert_eq!(warnings, expected.map(|(line, text)| (line, text.into())));
}
