//! Configuration loading: the examples are valid, and every mistake is
//! reported with its file, line and reason.

use std::fs;
use std::path::{Path, PathBuf};

use midiweaver_core::config::{self, Bank, Input, MessageType, Node, SpiBus, SwitchChip};

const HARDWARE: &str = r#"[inputs.keys]
type = "midi"
device = "KeyStep"
[inputs.pot]
type = "adc"
chip = "mcp3008"
bus = "spi0.1"
channel = 7
[inputs.button]
type = "switch"
chip = "mcp23017"
bus = "i2c-1"
pin = "GPB6"
interrupt = "GPIO17"
[outputs.synth]
type = "midi"
device = "USB MIDI"
"#;

const TO_CC: &str = r#"{ node = "to_cc", cc = 1, channel = 1 }"#;
const TO_NOTE: &str = r#"{ node = "to_note", note = 36, channel = 1 }"#;
const RANGE: &str = r#"{ node = "range", out = [0.2, 0.8] }"#;
const CHORD: &str = r#"{ node = "chord", intervals = [0, 4, 7] }"#;
const ONLY_CC: &str = r#"{ node = "filter", type = "cc" }"#;

/// `name` must be unique, because tests run in parallel.
fn write(name: &str, hardware: &str, patch: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    fs::write(dir.join("patch.toml"), patch).unwrap();
    dir
}

/// Errors as `file:line: reason`, without the directory.
fn errors(name: &str, hardware: &str, patch: &str) -> Vec<String> {
    let dir = write(name, hardware, patch);
    let prefix = format!("{}/", dir.display());
    match config::load(&dir) {
        Ok(_) => Vec::new(),
        Err(errors) => errors
            .iter()
            .map(|error| error.to_string().replace(&prefix, ""))
            .collect(),
    }
}

/// `from` is on line 3, the nodes on line 4 and `to` on line 5.
fn patch(from: &str, through: &str) -> String {
    format!(
        "start = \"main\"\n[[scenes.main.routes]]\nfrom = \"{from}\"\nthrough = [{through}]\nto = \"synth\"\n"
    )
}

/// An empty `expected` means that the route is valid.
#[track_caller]
fn check_route(name: &str, from: &str, through: &str, expected: &str) {
    let found = errors(name, HARDWARE, &patch(from, through)).join("\n");
    assert_eq!(found, expected, "{name}");
}

#[test]
fn examples_are_valid() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut count = 0;
    for entry in fs::read_dir(examples).unwrap() {
        config::load(&entry.unwrap().path()).unwrap();
        count += 1;
    }
    assert!(count >= 3);
}

#[test]
fn reads_values_and_defaults() {
    let through = r#"{ node = "filter", type = "cc", channels = [2, 3], cc = [1] }"#;
    let config = config::load(&write("values", HARDWARE, &patch("keys", through))).unwrap();

    assert_eq!(
        config.hardware.inputs["pot"],
        Input::Adc {
            bus: SpiBus {
                bus: 0,
                chip_select: 1
            },
            channel: 7,
            deadband: 4,
        }
    );
    let Input::Switch {
        chip,
        pin,
        debounce_ms,
    } = &config.hardware.inputs["button"]
    else {
        panic!("button should be a switch");
    };
    let expected = SwitchChip {
        i2c_bus: 1,
        address: 0x20,
        interrupt: 17,
    };
    assert_eq!(*chip, expected);
    assert_eq!((pin.bank, pin.number, *debounce_ms), (Bank::B, 6, 10));
    assert_eq!(
        config.patch.routes[0].through,
        [Node::Filter {
            message: Some(MessageType::Cc),
            channels: Some(vec![2, 3]),
            cc: Some(vec![1]),
        }]
    );
}

#[test]
fn missing_files_are_reported() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("does_not_exist");
    let errors = config::load(&dir).unwrap_err();
    assert_eq!(errors.len(), 2);
    assert!(errors[0].file.ends_with("hardware.toml"));
    assert!(errors[1].file.ends_with("patch.toml"));
    assert!(errors.iter().all(|error| error.line.is_none()));
}

#[test]
fn syntax_errors_have_a_line() {
    let found = errors("syntax", HARDWARE, "start = \"main\"\nscenes = = 1\n");
    assert_eq!(found.len(), 1);
    assert!(found[0].starts_with("patch.toml:2: "), "{found:?}");
}

#[test]
fn hardware_mistakes() {
    // (text to replace, replacement, error)
    let cases = [
        (
            "\"adc\"",
            "\"pot\"",
            "5: input `pot`: unknown type `pot` (expected midi, adc or switch)",
        ),
        (
            "channel = 7",
            "channel = 7\ndebounce_ms = 5",
            "9: input `pot`: unknown key `debounce_ms`",
        ),
        (
            "device = \"KeyStep\"\n",
            "",
            "1: input `keys`: missing key `device`",
        ),
        (
            "\"KeyStep\"",
            "\"\"",
            "3: input `keys`: `device` must be a non-empty string",
        ),
        (
            "channel = 7",
            "channel = 8",
            "8: input `pot`: `channel` must be an integer from 0 to 7",
        ),
        (
            "channel = 7",
            "channel = 7\ndeadband = -1",
            "9: input `pot`: `deadband` must be an integer from 0 to 1023",
        ),
        (
            "mcp3008",
            "mcp3208",
            "6: input `pot`: `chip` must be \"mcp3008\"",
        ),
        (
            "spi0.1",
            "spi0",
            "7: input `pot`: `bus` must be like \"spi0.0\"",
        ),
        (
            "i2c-1",
            "i2c-+1",
            "12: input `button`: `bus` must be like \"i2c-1\"",
        ),
        (
            "GPB6",
            "GPB7",
            "13: input `button`: `pin` must be GPA0 to GPA6 or GPB0 to GPB6",
        ),
        (
            "interrupt = \"GPIO17\"\n",
            "",
            "9: input `button`: missing key `interrupt`",
        ),
        (
            "GPIO17",
            "GPIO28",
            "14: input `button`: `interrupt` must be GPIO0 to GPIO27",
        ),
        (
            "synth]\ntype = \"midi\"",
            "synth]\ntype = \"din\"",
            "16: output `synth`: unknown type `din` (expected midi)",
        ),
    ];
    for (i, (old, new, expected)) in cases.into_iter().enumerate() {
        assert!(HARDWARE.contains(old), "{old}");
        let hardware = HARDWARE.replacen(old, new, 1);
        let found = errors(&format!("hardware_{i}"), &hardware, &patch("keys", ""));
        assert_eq!(found, [format!("hardware.toml:{expected}")]);
    }
}

#[test]
fn every_mistake_is_reported() {
    let hardware = HARDWARE
        .replace("channel = 7", "channel = 9")
        .replace("GPB6", "GPC0");
    let patch = patch("piano", r#"{ node = "set_channel", channel = 17 }"#);
    assert_eq!(
        errors("several", &hardware, &patch),
        [
            "hardware.toml:8: input `pot`: `channel` must be an integer from 0 to 7",
            "hardware.toml:13: input `button`: `pin` must be GPA0 to GPA6 or GPB0 to GPB6",
            "patch.toml:3: unknown input `piano`",
            "patch.toml:4: node `set_channel`: `channel` must be an integer from 1 to 16",
        ]
    );
}

#[test]
fn interrupt_belongs_to_one_chip() {
    for (address, interrupt, expected) in [
        ("0x20", "GPIO17", ""),
        ("0x21", "GPIO27", ""),
        (
            "0x20",
            "GPIO27",
            "hardware.toml:24: input `other`: `interrupt` must be GPIO17, as for the other switches of this chip",
        ),
        (
            "0x21",
            "GPIO17",
            "hardware.toml:24: input `other`: GPIO17 is already used by another chip",
        ),
    ] {
        let hardware = format!(
            "{HARDWARE}[inputs.other]\ntype = \"switch\"\nchip = \"mcp23017\"\nbus = \"i2c-1\"\naddress = {address}\npin = \"GPA0\"\ninterrupt = \"{interrupt}\"\n"
        );
        let name = format!("chip_{address}_{interrupt}");
        assert_eq!(
            errors(&name, &hardware, &patch("keys", "")).join("\n"),
            expected
        );
    }
}

#[test]
fn panic_must_be_a_switch() {
    for (name, expected) in [
        ("button", ""),
        ("pot", "hardware.toml:1: panic: input `pot` is not a switch"),
        ("stop", "hardware.toml:1: panic: unknown input `stop`"),
    ] {
        let hardware = format!("panic = \"{name}\"\n{HARDWARE}");
        let found = errors(&format!("panic_{name}"), &hardware, &patch("keys", ""));
        assert_eq!(found.join("\n"), expected);
    }
}

#[test]
fn scene_mistakes() {
    let route = "from = \"keys\"\nto = \"synth\"\n";
    for (name, patch, expected) in [
        (
            "scene_two",
            format!("start = \"a\"\n[[scenes.a.routes]]\n{route}[[scenes.b.routes]]\n{route}"),
            "patch.toml:5: scene `b`: only one scene is supported for now",
        ),
        (
            "scene_start",
            format!("start = \"b\"\n[[scenes.a.routes]]\n{route}"),
            "patch.toml:1: start: unknown scene `b`",
        ),
        (
            "scene_empty",
            "start = \"a\"\n[scenes.a]\nroutes = []\n".into(),
            "patch.toml:2: scene `a`: no route",
        ),
        (
            "scene_key",
            format!("start = \"a\"\n[[scenes.a.routes]]\n{route}form = \"keys\"\n"),
            "patch.toml:5: unknown field `form`",
        ),
    ] {
        let found = errors(name, HARDWARE, &patch).join("\n");
        assert!(found.starts_with(expected), "{name}: {found}");
        assert_eq!(found.lines().count(), 1, "{found}");
    }
}

#[test]
fn node_parameters() {
    for (i, (from, through, expected)) in [
        ("keys", r#"{ node = "echo" }"#, "`echo`: unknown node"),
        (
            "keys",
            r#"{ node = "chord", intervals = [0], cc = 1 }"#,
            "`chord`: unknown key `cc`",
        ),
        (
            "keys",
            r#"{ node = "chord", intervals = [] }"#,
            "`chord`: `intervals` must not be empty",
        ),
        (
            "keys",
            r#"{ node = "chord", intervals = [0, 4, 0] }"#,
            "`chord`: `intervals` contains the same number twice",
        ),
        (
            "button",
            r#"{ node = "to_note", note = 1, channel = 1, velocity = 0 }"#,
            "`to_note`: `velocity` must be an integer from 1 to 127",
        ),
        (
            "pot",
            r#"{ node = "range", out = [0, 1.5] }"#,
            "`range`: `out` must be two numbers from 0 to 1",
        ),
        (
            "keys",
            r#"{ node = "filter" }"#,
            "`filter`: needs `type`, `channels` or `cc`",
        ),
        (
            "keys",
            r#"{ node = "filter", cc = [1] }"#,
            "`filter`: `cc` needs `type = \"cc\"`",
        ),
        (
            "keys",
            r#"{ node = "filter", type = "note", cc = [1] }"#,
            "`filter`: `cc` needs `type = \"cc\"`",
        ),
        (
            "keys",
            r#"{ node = "filter", channels = 1 }"#,
            "`filter`: `channels` must be a list of integers from 1 to 16",
        ),
        (
            "keys",
            r#"{ node = "filter", type = "sysex" }"#,
            "`filter`: unknown type `sysex` (expected note, cc, pitchbend, program or aftertouch)",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        check_route(
            &format!("node_{i}"),
            from,
            through,
            &format!("patch.toml:4: node {expected}"),
        );
    }
    check_route(
        "filter_channels",
        "keys",
        r#"{ node = "filter", channels = [1, 16] }"#,
        "",
    );
    check_route(
        "range_inverted",
        "pot",
        &format!(r#"{{ node = "range", out = [1, 0.5] }}, {TO_CC}"#),
        "",
    );
}

#[test]
fn value_types_must_fit() {
    for (i, (from, nodes, expected)) in [
        ("button", vec![RANGE, TO_CC], ""),
        ("button", vec![TO_NOTE, CHORD], ""),
        ("keys", vec![CHORD, ONLY_CC], ""),
        (
            "button",
            vec![RANGE, TO_NOTE],
            "4: node `to_note` expects on/off but receives numeric 0..1",
        ),
        (
            "pot",
            vec![CHORD],
            "4: node `chord` expects note but receives numeric 0..1",
        ),
        (
            "pot",
            vec![ONLY_CC, TO_CC],
            "4: node `filter` expects note or other MIDI but receives numeric 0..1",
        ),
        (
            "keys",
            vec![TO_CC],
            "4: node `to_cc` expects on/off or numeric 0..1 but receives note or other MIDI",
        ),
        (
            "keys",
            vec![ONLY_CC, CHORD],
            "4: node `chord` expects note but receives other MIDI",
        ),
        (
            "button",
            vec![TO_NOTE, ONLY_CC],
            "4: node `filter` lets nothing through",
        ),
        (
            "pot",
            vec![RANGE],
            "5: output `synth` expects MIDI but receives numeric 0..1: add `to_cc` or `to_note`",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let expected = if expected.is_empty() {
            String::new()
        } else {
            format!("patch.toml:{expected}")
        };
        check_route(&format!("types_{i}"), from, &nodes.join(", "), &expected);
    }
}

#[test]
fn usb_keys() {
    let keys =
        "device = \"KeyStep\"\nusb_id = \"1C75:0288\"\nusb_serial = \"A 1\"\nusb_path = \"1-1.3\"";
    let hardware = HARDWARE.replacen("device = \"KeyStep\"", keys, 1);
    let config = config::load(&write("usb", &hardware, &patch("keys", ""))).unwrap();
    let Input::Midi { usb, .. } = &config.hardware.inputs["keys"] else {
        panic!("keys should be a MIDI input");
    };
    assert_eq!(
        *usb,
        config::UsbKeys {
            id: Some("1c75:0288".into()),
            serial: Some("A 1".into()),
            path: Some("1-1.3".into()),
        }
    );

    for (i, (line, expected)) in [
        ("usb_id = \"1c75\"", "`usb_id` must be like \"1c75:0288\""),
        (
            "usb_id = \"1c75:02g8\"",
            "`usb_id` must be like \"1c75:0288\"",
        ),
        (
            "usb_serial = \"\"",
            "`usb_serial` must be a non-empty string",
        ),
        ("usb_path = \"usb1\"", "`usb_path` must be like \"1-1.3\""),
        ("usb_path = \"1-\"", "`usb_path` must be like \"1-1.3\""),
    ]
    .into_iter()
    .enumerate()
    {
        let keys = format!("device = \"KeyStep\"\n{line}");
        let hardware = HARDWARE.replacen("device = \"KeyStep\"", &keys, 1);
        let found = errors(&format!("usb_{i}"), &hardware, &patch("keys", ""));
        assert_eq!(
            found,
            [format!("hardware.toml:4: input `keys`: {expected}")]
        );
    }
}
