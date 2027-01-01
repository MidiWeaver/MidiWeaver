//! Configuration loading: the examples are valid, and every mistake is
//! reported with its file, line and reason.

use std::fs;
use std::path::{Path, PathBuf};

use midiweaver_core::config::{
    self, Bank, Expander, ExpanderPin, Input, Output, Pins, Reads, SpiBus,
};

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
const NO_NOTE: &str = r#"{ node = "filter", except_type = "note" }"#;
const ONLY_CC: &str = r#"{ node = "filter", type = "cc" }"#;

const ROUTE: &str = "[[routes]]\nfrom = \"keys\"\nto = \"synth\"\n";

/// Writes a configuration whose only patch is `test`. `name` must be unique,
/// because tests run in parallel.
fn write(name: &str, hardware: &str, setup: &str, patch: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    dir
}

#[test]
fn the_hardware_can_be_read_without_a_setup() {
    let dir = write("hardware_alone", HARDWARE, "", "");
    fs::remove_file(dir.join("setup.toml")).unwrap();
    let config = config::load_hardware(&dir).unwrap();
    assert_eq!(config.hardware.inputs.len(), 3);
    assert!(config.setup.flows.is_empty());

    fs::write(
        dir.join("hardware.toml"),
        "[inputs.keys]\ntype = \"midi\"\n",
    )
    .unwrap();
    let errors = config::load_hardware(&dir).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].line, Some(1));
}

/// Errors as `file:line: reason`, without the directory.
fn errors(name: &str, hardware: &str, setup: &str, patch: &str) -> Vec<String> {
    let dir = write(name, hardware, setup, patch);
    let prefix = format!("{}/", dir.display());
    match config::load(&dir) {
        Ok(_) => Vec::new(),
        Err(errors) => errors
            .iter()
            .map(|error| error.to_string().replace(&prefix, ""))
            .collect(),
    }
}

/// Checks a flow from an input of type `from`. An empty `expected` means that
/// it is valid; otherwise, the nodes are on line 7 and `to` on line 8.
#[track_caller]
fn check_flow(name: &str, from: &str, through: &str, expected: &str) {
    let source = match from {
        "midi" => "keys",
        "unipolar" => "pot",
        "on_off" => "button",
        "bipolar" => "wheel",
        _ => panic!("unknown type {from}"),
    };
    let hardware =
        format!("{HARDWARE}[inputs.wheel]\ntype = \"pitchbend\"\nsource = \"keys\"\nchannel = 1\n");
    let setup = format!("[[routes]]\nuse = \"test\"\nfrom = \"{source}\"\nto = \"synth\"\n");
    let patch = format!(
        "[inputs]\nin = \"{from}\"\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{through}]\nto = \"out\"\n"
    );
    let found = errors(name, &hardware, &setup, &patch).join("\n");
    let expected = if expected.is_empty() {
        String::new()
    } else {
        format!("patches/test.toml:{expected}")
    };
    assert_eq!(found, expected, "{name}");
}

#[test]
fn examples_are_valid() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut count = 0;
    for entry in fs::read_dir(examples).unwrap() {
        let config = config::load(&entry.unwrap().path()).unwrap();
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        count += 1;
    }
    assert!(count >= 3);
}

#[test]
fn reads_values_and_defaults() {
    let config = config::load(&write("values", HARDWARE, ROUTE, "")).unwrap();

    assert_eq!(
        config.hardware.inputs["pot"],
        Input::Adc {
            bus: SpiBus {
                bus: 0,
                chip_select: 1
            },
            channel: 7,
            deadband: 4,
            selector: false,
            pickup: false,
            toggle: false,
        }
    );
    let Input::Switch {
        pins: Pins::Expander(chip, [pin]),
        debounce_ms,
        ..
    } = &config.hardware.inputs["button"]
    else {
        panic!("button should be a switch");
    };
    let expected = Expander {
        i2c_bus: 1,
        address: 0x20,
        interrupt: 17,
    };
    assert_eq!(*chip, expected);
    assert_eq!((pin.bank, pin.number, *debounce_ms), (Bank::B, 6, 10));
}

#[test]
fn missing_files_are_reported() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("does_not_exist");
    let errors = config::load(&dir).unwrap_err();
    assert_eq!(errors.len(), 2);
    assert!(errors[0].file.ends_with("hardware.toml"));
    assert!(errors[1].file.ends_with("setup.toml"));
    assert!(errors.iter().all(|error| error.line.is_none()));
}

#[test]
fn syntax_errors_have_a_line() {
    let found = errors("syntax", HARDWARE, "start = \"main\"\nscenes = = 1\n", "");
    assert_eq!(found.len(), 1);
    assert!(found[0].starts_with("setup.toml:2: "), "{found:?}");
}

#[test]
fn hardware_mistakes() {
    // (text to replace, replacement, error)
    let cases = [
        (
            "\"adc\"",
            "\"pot\"",
            "5: input `pot`: unknown type `pot` (expected midi, midi_din, adc, switch, encoder, cc, note, pitchbend, aftertouch or program)",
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
            "channel = 7",
            "channel = 7\nas = \"on_off\"",
            "9: input `pot`: `as` must be unipolar or selector",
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
            "16: output `synth`: unknown type `din` (expected midi or midi_din)",
        ),
    ];
    for (i, (old, new, expected)) in cases.into_iter().enumerate() {
        assert!(HARDWARE.contains(old), "{old}");
        let hardware = HARDWARE.replacen(old, new, 1);
        let found = errors(&format!("hardware_{i}"), &hardware, ROUTE, "");
        assert_eq!(found, [format!("hardware.toml:{expected}")]);
    }
}

#[test]
fn a_cc_has_a_default_type() {
    let read = |cc: u8, forced: &str| {
        let hardware = format!(
            "{HARDWARE}[inputs.cutoff]\ntype = \"cc\"\nsource = \"keys\"\nchannel = 1\ncc = {cc}\n{forced}"
        );
        let name = format!("cc_type_{cc}_{}", forced.len());
        match config::load(&write(&name, &hardware, ROUTE, "")) {
            Ok(config) => match config.hardware.inputs["cutoff"] {
                Input::Control { reads, .. } => Ok(reads),
                _ => panic!("not a CC"),
            },
            Err(errors) => Err(errors[0].reason.clone()),
        }
    };
    assert_eq!(read(74, ""), Ok(Reads::Unipolar));
    assert_eq!(read(10, ""), Ok(Reads::Bipolar));
    assert_eq!(read(64, ""), Ok(Reads::OnOff));
    assert_eq!(read(0, ""), Ok(Reads::Selector));
    assert_eq!(read(64, "as = \"unipolar\"\n"), Ok(Reads::Unipolar));
    assert_eq!(
        read(123, ""),
        Err("input `cutoff`: CC 123 (All Notes Off) is not the position of a control: say how to read it with `as`".into())
    );
    assert_eq!(read(123, "as = \"on_off\"\n"), Ok(Reads::OnOff));
}

#[test]
fn message_inputs() {
    let reads = |name: &str, definition: &str| {
        let hardware = format!("{HARDWARE}[inputs.control]\n{definition}\n");
        match config::load(&write(name, &hardware, ROUTE, "")) {
            Ok(config) => match config.hardware.inputs["control"] {
                Input::Control { reads, .. } => Ok(reads),
                _ => panic!("not a control"),
            },
            Err(errors) => Err(errors[0].reason.clone()),
        }
    };
    let keys = "source = \"keys\"\nchannel = 1\n";
    for (kind, default, refused) in [
        (
            "pitchbend",
            Reads::Bipolar,
            ("on_off", "bipolar or unipolar or selector"),
        ),
        (
            "aftertouch",
            Reads::Unipolar,
            ("bipolar", "unipolar or on_off or selector"),
        ),
        ("program", Reads::Selector, ("unipolar", "selector")),
        ("note", Reads::OnOff, ("selector", "on_off or unipolar")),
    ] {
        let keys = match kind {
            "note" => format!("{keys}note = 36\n"),
            _ => keys.to_owned(),
        };
        let definition = format!("type = \"{kind}\"\n{keys}");
        assert_eq!(reads(&format!("message_{kind}"), &definition), Ok(default));
        let (forced, allowed) = refused;
        assert_eq!(
            reads(
                &format!("message_{kind}_as"),
                &format!("{definition}as = \"{forced}\"")
            ),
            Err(format!("input `control`: `as` must be {allowed}"))
        );
    }
    let unipolar = format!("type = \"pitchbend\"\n{keys}as = \"unipolar\"");
    assert_eq!(reads("message_unipolar", &unipolar), Ok(Reads::Unipolar));
    assert_eq!(
        reads(
            "message_source",
            "type = \"program\"\nsource = \"nothing\"\nchannel = 1"
        ),
        Err("input `control`: `source`: `nothing` is not an input".into())
    );
    assert_eq!(
        reads("message_cc", &format!("type = \"program\"\n{keys}cc = 1")),
        Err("input `control`: unknown key `cc`".into())
    );
    for (i, (rest, expected)) in [
        ("note = 36\nas = \"unipolar\"\nrelease = \"zero\"", None),
        ("note = 36\nas = \"unipolar\"\nrelease = \"keep\"", None),
        ("", Some("missing key `note`")),
        (
            "note = 128",
            Some("`note` must be an integer from 0 to 127"),
        ),
        (
            "note = 36\nrelease = \"zero\"",
            Some("`release` needs `as = \"unipolar\"`"),
        ),
        (
            "note = 36\nas = \"unipolar\"\nrelease = \"hold\"",
            Some("`release` must be keep or zero"),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            reads(
                &format!("message_note_{i}"),
                &format!("type = \"note\"\n{keys}{rest}")
            ),
            expected.map_or(Ok(Reads::Unipolar), |reason| {
                Err(format!("input `control`: {reason}"))
            })
        );
    }
}

#[test]
fn icons() {
    let check = |name: &str, input: &str, control: &str, output: &str| {
        let hardware = format!(
            "[inputs.keys]\ntype = \"midi\"\ndevice = \"a\"\nicon = {input}\n\
             [inputs.pedal]\ntype = \"cc\"\nsource = \"keys\"\nchannel = 1\ncc = 11\nicon = {control}\n\
             [outputs.synth]\ntype = \"midi\"\ndevice = \"b\"\nicon = {output}\n"
        );
        let setup = "[[routes]]\nfrom = \"keys\"\nto = \"synth\"\n";
        config::load(&write(name, &hardware, setup, ""))
    };
    let config = check("icons", "\"keyboard\"", "\"pedal\"", "\"synth\"").unwrap();
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);

    // The icons of a control are not those of a device. It still plays.
    let config = check("unknown_icons", "\"pedal\"", "\"piano\"", "\"knob\"").unwrap();
    let warnings: Vec<_> = config
        .warnings
        .iter()
        .map(|w| (w.line, &*w.reason))
        .collect();
    let devices = "usb, midi, keyboard, controller, synth, drums, computer";
    assert_eq!(
        warnings,
        [
            (
                Some(4),
                &*format!("input `keys`: unknown icon `pedal` (expected {devices})")
            ),
            (
                Some(10),
                "input `pedal`: unknown icon `piano` (expected knob, center_knob, button, selector, pad, wheel, encoder, switch, pedal)"
            ),
            (
                Some(14),
                &*format!("output `synth`: unknown icon `knob` (expected {devices})")
            ),
        ]
    );

    let errors = check("wrong_icon", "3", "\"pedal\"", "\"synth\"").unwrap_err();
    assert_eq!(errors[0].reason, "input `keys`: `icon` must be a string");
}

#[test]
fn cc_inputs() {
    for (i, (keys, expected)) in [
        ("source = \"keys\"\nchannel = 1\ncc = 74", ""),
        (
            "source = \"keys\"\nchannel = 1\ncc = 74\nas = \"bipolar\"",
            "",
        ),
        (
            "source = \"kyes\"\nchannel = 1\ncc = 74",
            "20: input `cutoff`: `source`: `kyes` is not an input",
        ),
        (
            "source = \"pot\"\nchannel = 1\ncc = 74",
            "20: input `cutoff`: `source`: `pot` is not a MIDI input",
        ),
        (
            "source = \"cutoff\"\nchannel = 1\ncc = 74",
            "20: input `cutoff`: `source`: `cutoff` is not a MIDI input",
        ),
        (
            "source = \"keys\"\nchannel = 0\ncc = 74",
            "21: input `cutoff`: `channel` must be an integer from 1 to 16",
        ),
        (
            "source = \"keys\"\nchannel = 1",
            "18: input `cutoff`: missing key `cc`",
        ),
        (
            "source = \"keys\"\nchannel = 1\ncc = 74\nas = \"relative\"",
            "23: input `cutoff`: `as` must be unipolar or bipolar or on_off or selector",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let hardware = format!("{HARDWARE}[inputs.cutoff]\ntype = \"cc\"\n{keys}\n");
        let found = errors(&format!("cc_{i}"), &hardware, ROUTE, "").join("\n");
        let expected = if expected.is_empty() {
            String::new()
        } else {
            format!("hardware.toml:{expected}")
        };
        assert_eq!(found, expected);
    }
}

#[test]
fn every_mistake_is_reported() {
    let hardware = HARDWARE
        .replace("channel = 7", "channel = 9")
        .replace("GPB6", "GPC0");
    let setup = "[[routes]]\nfrom = \"piano\"\nto = \"synth\"\n[[routes]]\nuse = \"test\"\n";
    let patch = "[inputs]\nin = \"cv\"\n[outputs]\nout = \"unipolar\"\n[[flows]]\nfrom = \"in\"\nto = \"out\"\n";
    assert_eq!(
        errors("several", &hardware, setup, patch),
        [
            "hardware.toml:8: input `pot`: `channel` must be an integer from 0 to 7",
            "hardware.toml:13: input `button`: `pin` must be GPA0 to GPA6 or GPB0 to GPB6",
            "setup.toml:2: unknown input `piano`",
            "patches/test.toml:2: input `in`: unknown type `cv` (expected midi, unipolar, bipolar, on_off, selector)",
            "patches/test.toml:4: output `out`: unknown type `unipolar` (expected midi)",
        ]
    );
}

#[test]
fn din_outputs() {
    let hardware = |keys: &str| format!("{HARDWARE}[outputs.din]\ntype = \"midi_din\"\n{keys}");
    for (i, (keys, port)) in [("", "ttyAMA0"), ("port = \"ttyUSB1\"\n", "ttyUSB1")]
        .into_iter()
        .enumerate()
    {
        let dir = write(&format!("din_{i}"), &hardware(keys), ROUTE, "");
        let port = Output::Din { port: port.into() };
        assert_eq!(config::load(&dir).unwrap().hardware.outputs["din"], port);
    }

    let cases = [
        (
            "port = \"/dev/ttyAMA0\"",
            "20: output `din`: `port` must be like \"ttyAMA0\"",
        ),
        (
            // Not the same port on every Pi.
            "port = \"serial0\"",
            "20: output `din`: `port` must be like \"ttyAMA0\"",
        ),
        (
            "device = \"USB MIDI\"",
            "20: output `din`: unknown key `device`",
        ),
        (
            "[outputs.a]\ntype = \"midi_din\"",
            "21: output `a`: port `ttyAMA0` is already used by another output",
        ),
        (
            "[outputs.a]\ntype = \"midi_din\"\nport = \"ttyAMA0\"",
            "22: output `a`: port `ttyAMA0` is already used by another output",
        ),
    ];
    for (i, (keys, expected)) in cases.into_iter().enumerate() {
        let found = errors(&format!("din_error_{i}"), &hardware(keys), ROUTE, "");
        assert_eq!(found, [format!("hardware.toml:{expected}")]);
    }
}

#[test]
fn din_inputs() {
    let hardware = |more: &str| {
        format!(
            "{HARDWARE}[outputs.din]\ntype = \"midi_din\"\n[inputs.din]\ntype = \"midi_din\"\n\
             [inputs.knob]\ntype = \"cc\"\nsource = \"din\"\nchannel = 1\ncc = 74\n{more}"
        )
    };
    // The output has the same port.
    let config = config::load(&write("din_input", &hardware(""), ROUTE, "")).unwrap();
    let port = Input::Din {
        port: "ttyAMA0".into(),
    };
    assert_eq!(config.hardware.inputs["din"], port);

    let cases = [
        (
            "[inputs.other]\ntype = \"midi_din\"\n",
            "28: input `other`: port `ttyAMA0` is already used by another input",
        ),
        (
            "[inputs.other]\ntype = \"switch\"\npin = \"GPIO15\"\n",
            "29: input `other`: `pin`: GPIO15 is already used by the serial port",
        ),
    ];
    for (i, (more, expected)) in cases.into_iter().enumerate() {
        let found = errors(&format!("din_input_{i}"), &hardware(more), ROUTE, "");
        assert_eq!(found, [format!("hardware.toml:{expected}")]);
    }
}

#[test]
fn interrupt_belongs_to_one_chip() {
    for (address, interrupt, expected) in [
        ("0x20", "GPIO17", ""),
        ("0x21", "GPIO27", ""),
        (
            "0x20",
            "GPIO27",
            "hardware.toml:24: input `other`: `interrupt` must be GPIO17, as for the other inputs of this chip",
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
        assert_eq!(errors(&name, &hardware, ROUTE, "").join("\n"), expected);
    }
}

#[test]
fn wired_encoders_and_switches() {
    let hardware = format!(
        "{HARDWARE}[inputs.a]\ntype = \"encoder\"\npins = [\"GPIO5\", \"GPIO6\"]\n\
         [inputs.b]\ntype = \"encoder\"\nchip = \"mcp23017\"\nbus = \"i2c-1\"\naddress = 0x21\n\
         pins = [\"GPB1\", \"GPA0\"]\ninterrupt = \"GPIO27\"\nclicks_per_pulse = 2\nas = \"bipolar\"\nsteps = 30\n\
         [inputs.c]\ntype = \"switch\"\npin = \"GPIO13\"\ndebounce_ms = 5\n"
    );
    let config = config::load(&write("wired", &hardware, ROUTE, "")).unwrap();
    let inputs = &config.hardware.inputs;
    assert_eq!(
        inputs["a"],
        Input::Encoder {
            pins: Pins::Pi([5, 6]),
            clicks_per_pulse: 1,
            reads: Reads::Unipolar,
            steps: 64,
        }
    );
    let chip = Expander {
        i2c_bus: 1,
        address: 0x21,
        interrupt: 27,
    };
    let pin = |bank, number| ExpanderPin { bank, number };
    assert_eq!(
        inputs["b"],
        Input::Encoder {
            pins: Pins::Expander(chip, [pin(Bank::B, 1), pin(Bank::A, 0)]),
            clicks_per_pulse: 2,
            reads: Reads::Bipolar,
            steps: 30,
        }
    );
    assert_eq!(
        inputs["c"],
        Input::Switch {
            pins: Pins::Pi([13]),
            debounce_ms: 5,
            toggle: false,
        }
    );
}

#[test]
fn wiring_mistakes() {
    let encoder = |keys: &str| format!("type = \"encoder\"\n{keys}\n");
    let switch = |keys: &str| format!("type = \"switch\"\n{keys}\n");
    let expander = "chip = \"mcp23017\"\nbus = \"i2c-1\"\naddress = 0x21\ninterrupt = \"GPIO27\"\n";
    let on_chip = |keys: &str| format!("{expander}{keys}");
    let expected = "GPIO2 to GPIO27, or for an MCP23017 add `chip = \"mcp23017\"`";
    let cases = [
        (encoder(""), "missing key `pins`".into()),
        (switch(""), "missing key `pin`".into()),
        (
            encoder("pins = \"GPIO5\""),
            format!("`pins` must be a list of 2 pins, from {expected}"),
        ),
        (
            encoder("pins = [\"GPIO5\"]"),
            format!("`pins` must be a list of 2 pins, from {expected}"),
        ),
        (
            encoder("pins = [\"GPA0\", \"GPA1\"]"),
            format!("`pins` must be {expected}"),
        ),
        (switch("pin = 5"), format!("`pin` must be {expected}")),
        // Reserved for the identification of the boards on the header.
        (
            switch("pin = \"GPIO1\""),
            format!("`pin` must be {expected}"),
        ),
        (
            encoder(&on_chip("pins = [\"GPA0\", \"GPA7\"]")),
            "`pins` must be GPA0 to GPA6 or GPB0 to GPB6".into(),
        ),
        (
            switch("bus = \"i2c-1\"\npin = \"GPA0\"\ninterrupt = \"GPIO17\""),
            "missing key `chip`".into(),
        ),
        (
            encoder("pins = [\"GPIO5\", \"GPIO6\"]\nclicks_per_pulse = 3"),
            "`clicks_per_pulse` must be 1, 2 or 4".into(),
        ),
        (
            encoder("pins = [\"GPIO5\", \"GPIO6\"]\nas = \"on_off\""),
            "`as` must be unipolar or bipolar or selector".into(),
        ),
        (
            encoder("pins = [\"GPIO5\", \"GPIO6\"]\nas = \"selector\"\nsteps = 5"),
            "`steps` is not for a selector: one click is one position".into(),
        ),
        (
            encoder("pins = [\"GPIO5\", \"GPIO6\"]\npickup = true"),
            "unknown key `pickup`".into(),
        ),
        // Used twice.
        (
            encoder("pins = [\"GPIO5\", \"GPIO5\"]"),
            "`pins`: GPIO5 is already used by input `new`".into(),
        ),
        (
            switch("pin = \"GPIO17\""),
            "`pin`: GPIO17 is already used by input `button`".into(),
        ),
        (
            switch("pin = \"GPIO9\""),
            "`pin`: GPIO9 is already used by the SPI bus".into(),
        ),
        (
            encoder("pins = [\"GPIO5\", \"GPIO3\"]"),
            "`pins`: GPIO3 is already used by the I2C bus".into(),
        ),
        (
            switch("pin = \"GPIO15\""),
            "`pin`: GPIO15 is already used by the serial port".into(),
        ),
        (
            switch("chip = \"mcp23017\"\nbus = \"i2c-1\"\npin = \"GPB6\"\ninterrupt = \"GPIO17\""),
            "`pin`: GPB6 is already used by input `button`".into(),
        ),
    ];
    for (i, (definition, expected)) in cases.into_iter().enumerate() {
        let hardware =
            format!("{HARDWARE}[outputs.din]\ntype = \"midi_din\"\n[inputs.new]\n{definition}");
        let dir = write(&format!("wiring_{i}"), &hardware, ROUTE, "");
        let errors = config::load(&dir).unwrap_err();
        let reasons: Vec<_> = errors.iter().map(|error| error.reason.as_str()).collect();
        assert_eq!(reasons, [format!("input `new`: {expected}")]);
    }
    // The same pin of another chip is free, and the bus may come later.
    let other = format!(
        "{HARDWARE}[inputs.new]\n{}",
        switch(&on_chip("pin = \"GPB6\""))
    );
    assert!(config::load(&write("wiring_other", &other, ROUTE, "")).is_ok());
    let later = "[inputs]\na = { type = \"switch\", pin = \"GPIO18\" }\n\
        b = { type = \"adc\", chip = \"mcp3008\", bus = \"spi1.0\", channel = 0 }\n";
    let errors = config::load_hardware(&write("wiring_later", later, "", "")).unwrap_err();
    assert_eq!(
        errors[0].reason,
        "input `a`: `pin`: GPIO18 is already used by the SPI bus"
    );
}

#[test]
fn panic_and_live_must_be_switches() {
    for (name, expected) in [
        ("button", ""),
        ("pot", "hardware.toml:1: panic: input `pot` is not a switch"),
        ("stop", "hardware.toml:1: panic: unknown input `stop`"),
    ] {
        // The one of the stage follows the same rules.
        for key in ["panic", "live"] {
            let hardware = format!("{key} = \"{name}\"\n{HARDWARE}");
            let found = errors(&format!("{key}_{name}"), &hardware, ROUTE, "");
            assert_eq!(found.join("\n"), expected.replace("panic", key));
        }
    }
}

#[test]
fn locked_changes_nothing() {
    let load = |name: &str, first: &str| {
        let hardware = format!("{first}{HARDWARE}");
        config::load(&write(name, &hardware, ROUTE, "")).unwrap()
    };
    let open = load("not_locked", "");
    for (name, first) in [
        ("locked", "locked = true\n"),
        ("locked_false", "locked = false\n"),
    ] {
        let config = load(name, first);
        assert_eq!(config.hardware, open.hardware);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    }

    let hardware = format!("locked = \"yes\"\n{HARDWARE}");
    let found = errors("locked_wrong", &hardware, ROUTE, "");
    assert_eq!(
        found,
        ["hardware.toml:1: invalid type: string \"yes\", expected a boolean"]
    );
}

#[test]
fn send_mistakes() {
    for (name, send, expected) in [
        ("ok", "to = \"synth\"\nchannel = 1\nprogram = 0", ""),
        ("bank_only", "to = \"synth\"\nchannel = 1\nbank = 8066", ""),
        (
            "bank",
            "to = \"synth\"\nchannel = 1\nbank = [63]",
            "setup.toml:7: send: `bank` must be a number from 0 to 16383 or a pair such as [63, 2]",
        ),
        (
            "empty",
            "to = \"synth\"\nchannel = 1\ncc = {}",
            "setup.toml:4: send: nothing to send: give a `bank`, a `program` or a `cc`",
        ),
        (
            "missing",
            "program = 1",
            "setup.toml:4: send: missing key `channel`\nsetup.toml:4: send: missing key `to`",
        ),
        (
            "key",
            "to = \"synth\"\nchannel = 1\nbanks = 3",
            "setup.toml:7: unknown field `banks`, expected one of `to`, `channel`, `bank`, `program`, `cc`",
        ),
        (
            "output",
            "to = [\"synth\", \"synth\", \"piano\"]\nchannel = 1\nprogram = 1",
            "setup.toml:5: send: `to` contains `synth` twice\nsetup.toml:5: send: unknown output `piano`",
        ),
        (
            "to",
            "to = []\nchannel = 1\nprogram = 1",
            "setup.toml:5: send: `to` must be the name of an output or a list of names",
        ),
        (
            "numbers",
            "to = \"synth\"\nchannel = 17\nprogram = 128",
            "setup.toml:6: send: `channel` must be an integer from 1 to 16\nsetup.toml:7: send: `program` must be an integer from 0 to 127",
        ),
        (
            "cc",
            "to = \"synth\"\nchannel = 1\n[send.cc]\n07 = 0.5\n7 = 100\n120 = 0\n128 = 0.5",
            "setup.toml:8: send: `07` must be the number of a CC, 0 to 127\nsetup.toml:9: send: CC 7 must be a number from 0.0 to 1.0\nsetup.toml:10: send: CC 120 (All Sound Off) is not a setting: it cannot be sent\nsetup.toml:11: send: `128` must be the number of a CC, 0 to 127",
        ),
    ] {
        let setup = format!("{ROUTE}[[send]]\n{send}\n");
        let found = errors(&format!("send_{name}"), HARDWARE, &setup, "").join("\n");
        assert_eq!(found, expected, "{name}");
    }
    let setup = "start = \"a\"\n[[scenes.a.send]]\nto = \"synth\"\nchannel = 1\n";
    assert_eq!(
        errors("send_scene", HARDWARE, setup, ""),
        ["setup.toml:2: send of scene `a`: nothing to send: give a `bank`, a `program` or a `cc`"]
    );
}

#[test]
fn scene_mistakes() {
    let route = "from = \"keys\"\nto = \"synth\"\n";
    for (name, setup, expected) in [
        (
            "scene_reserved",
            format!("start = \"from\"\n[[scenes.from.routes]]\n{route}"),
            "setup.toml:2: a scene cannot be called `from`",
        ),
        (
            "scene_start",
            format!("start = \"b\"\n[[scenes.a.routes]]\n{route}"),
            "setup.toml:1: start: unknown scene `b`",
        ),
        (
            "scene_no_start",
            format!("[[scenes.a.routes]]\n{route}"),
            "setup.toml:1: scene `a`: `start` must name the first scene",
        ),
        (
            "scene_empty",
            "start = \"a\"\n[scenes.a]\nroutes = []\n".into(),
            "setup.toml:2: scene `a`: no route and no `send`",
        ),
        (
            "scene_key",
            format!("start = \"a\"\n[[scenes.a.routes]]\n{route}form = \"keys\"\n"),
            "setup.toml:5: unknown field `form`",
        ),
        ("scene_nothing", String::new(), "setup.toml: no route"),
    ] {
        let found = errors(name, HARDWARE, &setup, "").join("\n");
        assert!(found.starts_with(expected), "{name}: {found}");
        assert_eq!(found.lines().count(), 1, "{found}");
    }
}

#[test]
fn node_parameters() {
    for (i, (from, through, expected)) in [
        ("midi", r#"{ node = "echo" }"#, "`echo`: unknown node (expected filter, set_channel, chord, transpose, split, scale, velocity, delay, arpeggiator, envelope, lfo, from_velocity, from_note, from_cc, from_pitchbend, from_aftertouch, range, curve, abs, invert, map, zones, steps, smooth, sum, diff, avg, mul, min, max, to_cc, to_note, to_pitchbend, to_aftertouch, to_program, to_on_off, to_selector, to_duration)"),
        (
            "midi",
            r#"{ node = "chord", intervals = [0], cc = 1 }"#,
            "`chord`: unknown key `cc`",
        ),
        (
            "midi",
            r#"{ node = "chord", intervals = [] }"#,
            "`chord`: `intervals` must not be empty",
        ),
        (
            "midi",
            r#"{ node = "split" }"#,
            "`split`: needs `first`, `below` or both",
        ),
        (
            "midi",
            r#"{ node = "split", below = 128 }"#,
            "`split`: `below` must be an integer from 0 to 127",
        ),
        (
            "midi",
            r#"{ node = "split", first = 60, below = 48 }"#,
            "`split`: `first` (60) must be lower than `below` (48)",
        ),
        (
            "midi",
            r#"{ node = "velocity" }"#,
            "`velocity`: missing key `out`",
        ),
        (
            "midi",
            r#"{ node = "velocity", out = [0, 0.5, 1] }"#,
            "`velocity`: `out` must have as many numbers as `in`: 2, not 3",
        ),
        (
            "midi",
            r#"{ node = "velocity", in = [-1, 1], out = [0, 1] }"#,
            "`velocity`: `in` must be a list of 2 to 16 numbers from 0 to 1",
        ),
        (
            "midi",
            r#"{ node = "velocity", in = [0.1, 1], out = [0, 1] }"#,
            "`velocity`: `in` must start with 0 and end with 1",
        ),
        (
            "unipolar",
            r#"{ node = "velocity", out = [0, 1] }"#,
            "`velocity` expects note but receives unipolar 0..1",
        ),
        (
            "bipolar",
            r#"{ node = "to_aftertouch", channel = 1 }"#,
            "`to_aftertouch` expects on/off or unipolar 0..1 but receives bipolar -1..1",
        ),
        (
            "midi",
            r#"{ node = "to_pitchbend", channel = 1 }"#,
            "`to_pitchbend` expects on/off or unipolar 0..1 or bipolar -1..1 but receives note or other MIDI",
        ),
        (
            "midi",
            r#"{ node = "scale", root = 60 }"#,
            "`scale`: missing key `intervals`",
        ),
        (
            "midi",
            r#"{ node = "scale", intervals = [0, 2] }"#,
            "`scale`: missing key `root`",
        ),
        (
            "midi",
            r#"{ node = "scale", root = 60, intervals = [0], outside = "up" }"#,
            "`scale`: `outside` must be move or drop",
        ),
        (
            "midi",
            r#"{ node = "transpose" }"#,
            "`transpose`: missing key `semitones`",
        ),
        (
            "midi",
            r#"{ node = "transpose", semitones = 128 }"#,
            "`transpose`: `semitones` must be an integer from -127 to 127",
        ),
        (
            "midi",
            r#"{ node = "chord", intervals = [0, 4, 0] }"#,
            "`chord`: `intervals` contains the same number twice",
        ),
        (
            "on_off",
            r#"{ node = "to_note", note = 1, channel = 1, velocity = 100 }"#,
            "`to_note`: `velocity` must be a number from 0 to 1",
        ),
        (
            "unipolar",
            r#"{ node = "range", out = [0, 0.5, 1] }"#,
            "`range`: `out` must be two numbers",
        ),
        (
            "bipolar",
            r#"{ node = "range", out = [-inf, 1] }"#,
            "`range`: `out` must be two numbers",
        ),
        (
            "unipolar",
            r#"{ node = "curve", in = [0, 0.5, 1], out = [0, 1] }"#,
            "`curve`: `out` must have as many numbers as `in`: 3, not 2",
        ),
        (
            "unipolar",
            r#"{ node = "curve", in = [0, 0.5, 0.5, 1], out = [0, 0, 1, 1] }"#,
            "`curve`: `in` must be in increasing order",
        ),
        (
            "unipolar",
            r#"{ node = "curve", in = [0.1, 1], out = [0, 1] }"#,
            "`curve`: `in` must start with 0, or -1 for a bipolar value, and end with 1",
        ),
        (
            "unipolar",
            r#"{ node = "curve", in = [0, 0.9], out = [0, 1] }"#,
            "`curve`: `in` must start with 0, or -1 for a bipolar value, and end with 1",
        ),
        (
            "unipolar",
            r#"{ node = "curve", in = [0], out = [0, 1] }"#,
            "`curve`: `in` must be a list of 2 to 16 numbers from -1 to 1",
        ),
        (
            "unipolar",
            r#"{ node = "curve", in = [0, 1], out = [0, 1], as = "selector" }"#,
            "`curve`: `as` must be unipolar or bipolar",
        ),
        (
            "unipolar",
            r#"{ node = "curve", in = [-1, 1], out = [0, 1] }"#,
            "`curve`: `in` must start with 0, because it receives unipolar 0..1",
        ),
        (
            "bipolar",
            r#"{ node = "curve", in = [0, 1], out = [0, 1] }"#,
            "`curve`: `in` must start with -1, because it receives bipolar -1..1",
        ),
        (
            "midi",
            r#"{ node = "filter" }"#,
            "`filter`: needs `type`, `channels`, `cc`, `except_type`, `except_channels` or `except_cc`",
        ),
        (
            "midi",
            r#"{ node = "filter", cc = [1], type = "cc", except_cc = [2] }"#,
            "`filter`: `cc` and `except_cc` cannot be used together",
        ),
        (
            "midi",
            r#"{ node = "filter", type = "note", except_cc = [2] }"#,
            "`filter`: `type` already drops every CC",
        ),
        (
            "midi",
            r#"{ node = "filter", except_type = ["note", "cc"], except_cc = [2] }"#,
            "`filter`: `except_type` already drops every CC",
        ),
        (
            "midi",
            r#"{ node = "filter", type = "note", except_type = "cc" }"#,
            "`filter`: `type` and `except_type` cannot be used together",
        ),
        (
            "midi",
            r#"{ node = "filter", channels = [1], except_channels = [2] }"#,
            "`filter`: `channels` and `except_channels` cannot be used together",
        ),
        (
            "midi",
            r#"{ node = "filter", type = ["clock", "sysex"], channels = [1] }"#,
            "`filter`: `channels` has no effect: clock and sysex have no channel",
        ),
        (
            "midi",
            r#"{ node = "filter", type = [] }"#,
            "`filter`: `type` must be a type or a list of types",
        ),
        (
            "midi",
            r#"{ node = "filter", except_type = ["note", 1] }"#,
            "`filter`: `except_type` must be a type or a list of types",
        ),
        (
            "midi",
            r#"{ node = "filter", type = ["note", "note"] }"#,
            "`filter`: `type` contains `note` twice",
        ),
        (
            "midi",
            r#"{ node = "filter", cc = [1] }"#,
            "`filter`: `cc` needs \"cc\" in `type`",
        ),
        (
            "midi",
            r#"{ node = "filter", type = "note", cc = [1] }"#,
            "`filter`: `cc` needs \"cc\" in `type`",
        ),
        (
            "midi",
            r#"{ node = "filter", channels = 1 }"#,
            "`filter`: `channels` must be a list of integers from 1 to 16",
        ),
        (
            "midi",
            r#"{ node = "filter", type = "velocity" }"#,
            "`filter`: unknown type `velocity` (expected note, cc, pitchbend, program, aftertouch, clock or sysex)",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        check_flow(
            &format!("node_{i}"),
            from,
            through,
            &format!("7: node {expected}"),
        );
    }
    check_flow(
        "filter_channels",
        "midi",
        r#"{ node = "filter", channels = [1, 16] }"#,
        "",
    );
    check_flow(
        "range_inverted",
        "unipolar",
        &format!(r#"{{ node = "range", out = [1, 0.5] }}, {TO_CC}"#),
        "",
    );
}

#[test]
fn value_types_must_fit() {
    for (i, (from, nodes, expected)) in [
        ("on_off", vec![RANGE, TO_CC], ""),
        ("on_off", vec![TO_NOTE, CHORD], ""),
        ("midi", vec![CHORD, ONLY_CC], ""),
        (
            "on_off",
            vec![RANGE, TO_NOTE],
            "7: node `to_note` expects on/off but receives unipolar 0..1",
        ),
        (
            "unipolar",
            vec![CHORD],
            "7: node `chord` expects note but receives unipolar 0..1",
        ),
        (
            "unipolar",
            vec![ONLY_CC, TO_CC],
            "7: node `filter` expects note or other MIDI but receives unipolar 0..1",
        ),
        (
            "midi",
            vec![TO_CC],
            "7: node `to_cc` expects on/off or unipolar 0..1 or bipolar -1..1 but receives note or other MIDI",
        ),
        (
            "midi",
            vec![ONLY_CC, CHORD],
            "7: node `chord` expects note but receives other MIDI",
        ),
        (
            "on_off",
            vec![TO_NOTE, ONLY_CC],
            "7: node `filter` lets nothing through",
        ),
        (
            "midi",
            vec![NO_NOTE, CHORD],
            "7: node `chord` expects note but receives other MIDI",
        ),
        (
            "unipolar",
            vec![RANGE],
            "8: output `out` expects MIDI but receives unipolar 0..1: add a node such as `to_cc` or `to_note`",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        check_flow(&format!("types_{i}"), from, &nodes.join(", "), expected);
    }
}

#[test]
fn names_of_flows() {
    let setup = ROUTE.replace("from", "use = \"test\"\nfrom");
    let check = |name: &str, title: &str| {
        let patch = format!(
            "[inputs]\nin = \"midi\"\n[outputs]\nout = \"midi\"\n\
             [[flows]]\nname = {title}\nfrom = \"in\"\nto = \"out\"\n\
             [[flows]]\nname = \"Mélodie et basse\"\nfrom = \"in\"\nto = \"out\"\n"
        );
        errors(&format!("flow_name_{name}"), HARDWARE, &setup, &patch)
    };
    // Two flows can have the same one.
    assert_eq!(check("same", "\"Mélodie et basse\""), [""; 0]);
    let expected = "patches/test.toml:6: the `name` of a flow must be a text of one line";
    for (name, title) in [("empty", "\" \""), ("lines", "\"a\\nb\"")] {
        assert_eq!(check(name, title), [expected]);
    }
}

#[test]
fn names_of_positions() {
    let setup = "[[routes]]\nuse = \"test\"\ninputs = { in = \"keys\" }\nto = \"synth\"\n";
    let check = |name: &str, input: &str, param: &str| {
        let patch = format!(
            "[inputs]\nin = \"midi\"\n\
             sound = {{ type = \"selector\", positions = 2, optional = true{input} }}\n\
             [outputs]\nout = \"midi\"\n\
             [params]\nstep = {{ type = \"selector\", options = [0, 7, 12], default = 1{param} }}\n\
             [[flows]]\nfrom = \"in\"\nthrough = [{{ node = \"transpose\", semitones = \"$step\" }}]\nto = \"out\"\n\
             [[flows]]\nfrom = \"sound\"\nthrough = [{{ node = \"to_program\", channel = 1 }}]\nto = \"out\"\n"
        );
        let found = errors(&format!("names_{name}"), HARDWARE, setup, &patch);
        found.join("\n").replace("patches/test.toml:", "")
    };
    let (sounds, steps) = (
        ", names = [\"piano\", \"orgue à tuyaux\"]",
        ", names = [\"0\", \"quinte\", \"octave\"]",
    );
    assert_eq!(check("valid", sounds, steps), "");
    assert_eq!(
        check("few", ", names = [\"piano\"]", ""),
        "3: input `sound`: `names` must have as many elements as `positions` says, 2, not 1"
    );
    assert_eq!(
        check("many", "", ", names = [\"a\", \"b\", \"c\", \"d\"]"),
        "7: parameter `step`: `names` must have as many elements as `options`, 3, not 4"
    );
    assert_eq!(
        check("list", ", names = \"piano\"", ""),
        "3: input `sound`: `names` must be a list of texts"
    );
    assert_eq!(
        check("text", "", ", names = [\"a\", \"\", \"c\"]"),
        "7: parameter `step`: each of the `names` must be a text of one line"
    );
}

#[test]
fn only_selectors_have_names() {
    for (name, section, line) in [
        (
            "input",
            "[inputs]\nin = { type = \"midi\", names = [\"a\"] }\n",
            "input `in`",
        ),
        (
            "signal",
            "[inputs]\nin = \"midi\"\n[signals]\nplace = { type = \"selector\", positions = 2, names = [\"a\", \"b\"] }\n",
            "signal `place`",
        ),
        (
            "param",
            "[inputs]\nin = \"midi\"\n[params]\nstep = { type = \"semitones\", names = [\"a\"] }\n",
            "parameter `step`",
        ),
    ] {
        let patch =
            format!("{section}[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nto = \"out\"\n");
        let setup = ROUTE.replace("from", "use = \"test\"\nfrom");
        let found = errors(&format!("no_names_{name}"), HARDWARE, &setup, &patch).join("\n");
        assert!(
            found.ends_with(&format!("{line}: unknown key `names`")),
            "{found}"
        );
    }
}

#[test]
fn usb_keys() {
    let keys =
        "device = \"KeyStep\"\nusb_id = \"1C75:0288\"\nusb_serial = \"A 1\"\nusb_path = \"1-1.3\"";
    let hardware = HARDWARE.replacen("device = \"KeyStep\"", keys, 1);
    let config = config::load(&write("usb", &hardware, ROUTE, "")).unwrap();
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
        let found = errors(&format!("usb_{i}"), &hardware, ROUTE, "");
        assert_eq!(
            found,
            [format!("hardware.toml:4: input `keys`: {expected}")]
        );
    }
}
