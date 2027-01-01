//! Controls whose nodes, in `hardware.toml`, change what they give everywhere.

use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;
use proptest::prelude::*;

const DEVICES: &str = r#"
[inputs]
desk = { type = "midi", device = "a" }
other = { type = "cc", source = "desk", channel = 1, cc = 20 }
[outputs]
synth = { type = "midi", device = "b" }
"#;

/// The kinds of control, without their closing brace.
const KNOB: &str = r#"{ type = "cc", source = "desk", channel = 1, cc = 1"#;
const SELECTOR: &str = r#"{ type = "cc", source = "desk", channel = 1, cc = 1, as = "selector""#;
const ENDLESS: &str =
    r#"{ type = "cc", source = "desk", channel = 1, cc = 1, right = 1, left = 127, steps = 127"#;
const DIAL: &str = r#"{ type = "cc", source = "desk", channel = 1, cc = 1, as = "selector", right = 1, left = 127"#;
const POT: &str = r#"{ type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0"#;
const SWITCH: &str = r#"{ type = "switch", pin = "GPIO5", debounce_ms = 0"#;
const PAD: &str = r#"{ type = "note", source = "desk", channel = 1, note = 36"#;

const THRESHOLD: &str = r#"{ node = "zones", at = [0.4], out = [false, true] }"#;
const INVERT: &str = r#"{ node = "invert" }"#;
const THIRDS: &str = r#"{ node = "zones", at = [0.1, 0.7], out = [0, 1, 2] }"#;

/// `name` must be unique, because tests run in parallel.
fn load(
    name: &str,
    control: &str,
    through: &[&str],
    setup: &str,
    patch: &str,
) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("through_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    // The bindings that are common to all come after the control.
    let line = format!(
        "[inputs]\ncontrol = {control}, through = [{}] }}",
        through.join(", ")
    );
    let hardware = DEVICES.replacen("[inputs]", &line, 1);
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).map_err(|errors| errors.into_iter().map(|error| error.reason).collect())
}

const TO_CC: &str = "[[routes]]\nuse = \"to_cc\"\nfrom = \"control\"\nto = \"synth\"\nparams = { cc = 80, channel = 1 }\n";
const TO_PROGRAM: &str = "[[routes]]\nuse = \"test\"\nfrom = \"control\"\nto = \"synth\"\n";

fn patch(kind: &str, node: &str) -> String {
    format!(
        "[inputs]\nin = {kind}\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{node}]\nto = \"out\"\n"
    )
}

/// Three programs.
fn programs() -> String {
    patch(
        r#"{ type = "selector", positions = 3 }"#,
        r#"{ node = "to_program", channel = 1 }"#,
    )
}

fn notes() -> String {
    patch(
        r#""on_off""#,
        r#"{ node = "to_note", note = 60, channel = 1 }"#,
    )
}

struct Rig(Router);

impl Rig {
    /// The control goes to CC 80.
    fn to_cc(name: &str, control: &str, through: &[&str]) -> Self {
        Self::new(name, control, through, TO_CC, "")
    }

    fn new(name: &str, control: &str, through: &[&str], setup: &str, patch: &str) -> Self {
        let patch = if patch.is_empty() {
            notes()
        } else {
            patch.to_owned()
        };
        let config = load(name, control, through, setup, &patch);
        Self(Router::new(&config.unwrap()))
    }

    fn message(&mut self, message: &Message) -> Vec<Message> {
        let input = self.0.input("desk").unwrap();
        let mut sent = Vec::new();
        self.0
            .handle(input, message, |_, message| sent.push(message.clone()));
        sent
    }

    /// The control moves.
    fn cc(&mut self, value: u8) -> Vec<Message> {
        self.message(&cc(1, value))
    }

    fn pot(&mut self, raw: u16) -> Vec<Message> {
        let input = self.0.input("control").unwrap();
        let mut sent = Vec::new();
        self.0
            .adc(input, raw, |_, message| sent.push(message.clone()));
        sent
    }

    fn switch(&mut self, closed: bool, ms: u64) -> Vec<Message> {
        let input = self.0.input("control").unwrap();
        let mut sent = Vec::new();
        self.0
            .switch(input, closed, Duration::from_millis(ms), |_, message| {
                sent.push(message.clone());
            });
        sent
    }

    fn init(&mut self, closed: bool) {
        let input = self.0.input("control").unwrap();
        self.0.init_switch(input, closed);
    }

    fn unplug(&mut self) -> Vec<Message> {
        let input = self.0.input("desk").unwrap();
        let mut sent = Vec::new();
        self.0
            .unplug(input, |_, message| sent.push(message.clone()));
        sent
    }
}

const fn cc(number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel: 1,
        number,
        value,
    }
}

const fn on(note: u8, velocity: u8) -> Message {
    Message::NoteOn {
        channel: 1,
        note,
        velocity,
    }
}

const fn off(note: u8) -> Message {
    Message::NoteOff {
        channel: 1,
        note,
        velocity: 0,
    }
}

const fn program(number: u8) -> Message {
    Message::ProgramChange { channel: 1, number }
}

/// Each node that a control can have, with a value that shows what it does.
#[test]
fn every_node_and_every_calculation() {
    let cases = [
        (r#"{ node = "range", out = [0.5, 1] }"#, 0, 64),
        (r#"{ node = "curve", in = [0, 1], out = [1, 0] }"#, 0, 127),
        (r#"{ node = "abs" }"#, 100, 100),
        (INVERT, 27, 100),
        (THRESHOLD, 60, 127),
        (r#"{ node = "sum", with = 0.2 }"#, 0, 25),
        (r#"{ node = "diff", with = 0.2 }"#, 127, 102),
        (r#"{ node = "avg", with = 1 }"#, 0, 64),
        (r#"{ node = "mul", with = 0.5 }"#, 100, 50),
        (r#"{ node = "mul", with = [0.5, 0.5] }"#, 100, 25),
        (r#"{ node = "min", with = 0.8 }"#, 127, 102),
        (r#"{ node = "max", with = 0.2 }"#, 0, 25),
    ];
    for (i, (node, value, sent)) in cases.into_iter().enumerate() {
        let mut rig = Rig::to_cc(&format!("node_{i}"), KNOB, &[node]);
        assert_eq!(rig.cc(value), [cc(80, sent)], "{node}");
    }
    let map = r#"{ node = "map", in = [0, 2], out = [0.2, 1], as = "unipolar" }"#;
    let mut rig = Rig::to_cc("node_map", SELECTOR, &[map]);
    // Three positions: the one in the middle gives nothing.
    assert_eq!(rig.cc(0), [cc(80, 25)]);
    assert_eq!(rig.cc(64), []);
    assert_eq!(rig.cc(127), [cc(80, 127)]);
}

/// They run in their order, and nothing is limited in between.
#[test]
fn several_nodes() {
    let through = [
        r#"{ node = "range", out = [0, 2] }"#,
        INVERT,
        r#"{ node = "abs" }"#,
    ];
    let mut rig = Rig::to_cc("several", KNOB, &through);
    for (value, sent) in [(0, 127), (127, 127), (64, 1)] {
        assert_eq!(rig.cc(value), [cc(80, sent)]);
    }

    // Beyond 1, until the patch brings it back.
    let half = patch(
        r#""unipolar""#,
        r#"{ node = "mul", with = 0.5 }, { node = "to_cc", cc = 80, channel = 1 }"#,
    );
    let double = [r#"{ node = "range", out = [0, 2] }"#];
    let mut rig = Rig::new("beyond", KNOB, &double, TO_PROGRAM, &half);
    assert_eq!(rig.cc(100), [cc(80, 100)]);
}

/// Everything else on the device, and the message itself, are as before.
#[test]
fn the_device_keeps_its_message() {
    let setup = format!("[[routes]]\nfrom = \"desk\"\nto = \"synth\"\n{TO_CC}");
    let mut rig = Rig::new("device", KNOB, &[INVERT], &setup, "");
    assert_eq!(rig.cc(27), [cc(1, 27), cc(80, 100)]);
}

#[test]
fn a_continuous_pedal_plays_a_note() {
    let mut rig = Rig::new("pedal", KNOB, &[THRESHOLD], TO_PROGRAM, &notes());
    assert_eq!(rig.cc(100), [on(60, 100)]);
    assert_eq!(rig.cc(80), []);
    assert_eq!(rig.cc(10), [off(60)]);
    assert_eq!(rig.cc(100), [on(60, 100)]);
    assert_eq!(rig.unplug(), [off(60)]);
    // Forgotten: the same place is a press again.
    assert_eq!(rig.cc(100), [on(60, 100)]);
}

/// A pad read by its velocity: the 0 of its release goes through the nodes.
#[test]
fn the_velocity_of_a_pad() {
    let pad = format!(r#"{PAD}, as = "unipolar", release = "zero""#);
    let mut rig = Rig::new("pad", &pad, &[THRESHOLD], TO_PROGRAM, &notes());
    assert_eq!(rig.message(&on(36, 30)), []);
    assert_eq!(rig.message(&off(36)), []);
    assert_eq!(rig.message(&on(36, 90)), [on(60, 100)]);
    assert_eq!(rig.message(&off(36)), [off(60)]);
    assert_eq!(rig.message(&on(36, 100)), [on(60, 100)]);
}

/// `toggle` counts the presses that come out of the nodes.
#[test]
fn toggle_comes_after_the_nodes() {
    for (i, (control, through)) in [
        (KNOB, THRESHOLD),
        (
            r#"{ type = "cc", source = "desk", channel = 1, cc = 1, as = "on_off""#,
            r#"{ node = "map", in = [false, true], out = [false, true] }"#,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let control = format!("{control}, toggle = true");
        let mut rig = Rig::to_cc(&format!("toggle_{i}"), &control, &[through]);
        assert_eq!(rig.cc(100), [cc(80, 127)]);
        assert_eq!(rig.cc(127), []);
        assert_eq!(rig.cc(0), []);
        assert_eq!(rig.cc(100), [cc(80, 0)]);
        assert_eq!(rig.cc(0), []);
        assert_eq!(rig.cc(100), [cc(80, 127)]);
    }

    // Above the threshold at startup, a potentiometer has not been pressed.
    let pot = format!("{POT}, toggle = true");
    let mut rig = Rig::to_cc("toggle_pot", &pot, &[THRESHOLD]);
    assert_eq!(rig.pot(1000), []);
    assert_eq!(rig.pot(0), []);
    assert_eq!(rig.pot(1000), [cc(80, 127)]);
}

#[test]
fn unequal_zones_choose_a_program() {
    let mut rig = Rig::new("zones", KNOB, &[THIRDS], TO_PROGRAM, &programs());
    assert_eq!(rig.cc(0), [program(0)]);
    assert_eq!(rig.cc(13), [program(1)]);
    assert_eq!(rig.cc(88), []);
    assert_eq!(rig.cc(89), [program(2)]);
    assert_eq!(rig.cc(89), []);

    // A wired one gives its choice at startup.
    let mut rig = Rig::new("zones_pot", POT, &[THIRDS], TO_PROGRAM, &programs());
    assert_eq!(rig.pot(500), [program(1)]);
    assert_eq!(rig.pot(505), []);
}

#[test]
fn a_selector_in_another_order() {
    let mut rig = Rig::new("reversed", SELECTOR, &[INVERT], TO_PROGRAM, &programs());
    assert_eq!(rig.cc(0), [program(2)]);
    assert_eq!(rig.cc(64), [program(1)]);
    assert_eq!(rig.cc(127), [program(0)]);

    let map = r#"{ node = "map", in = [0, 1, 2], out = [1, 0, 2] }"#;
    let mut rig = Rig::new("reordered", SELECTOR, &[map], TO_PROGRAM, &programs());
    assert_eq!(rig.cc(0), [program(1)]);
    assert_eq!(rig.cc(64), [program(0)]);
    assert_eq!(rig.cc(127), [program(2)]);

    // The numbers of the programs that a device sends.
    let received = r#"{ type = "program", source = "desk", channel = 1"#;
    let map = r#"{ node = "map", in = [5, 12, 40], out = [0, 1, 2] }"#;
    let mut rig = Rig::new("received", received, &[map], TO_PROGRAM, &programs());
    assert_eq!(rig.message(&program(12)), [program(1)]);
    assert_eq!(rig.message(&program(1)), []);
    assert_eq!(rig.message(&program(41)), []);
    assert_eq!(rig.message(&program(40)), [program(2)]);
}

/// A bank goes with its program, even for a control read as a number.
#[test]
fn zones_send_the_whole_bank() {
    let bank = patch(
        r#"{ type = "selector", positions = 3 }"#,
        r#"{ node = "to_program", channel = 1, bank = 0 }"#,
    );
    let mut rig = Rig::new("bank", POT, &[THIRDS], TO_PROGRAM, &bank);
    for (raw, number) in [(0, 0), (500, 1), (1023, 2), (500, 1)] {
        assert_eq!(rig.pot(raw), [cc(0, 0), cc(32, 0), program(number)]);
    }
}

/// A contact that is closed at rest.
#[test]
fn a_switch_wired_the_other_way() {
    let mut rig = Rig::new("switch", SWITCH, &[INVERT], TO_PROGRAM, &notes());
    rig.init(true);
    assert_eq!(rig.switch(false, 0), [on(60, 100)]);
    assert_eq!(rig.switch(true, 10), [off(60)]);

    // Open when the engine starts: it is on, without a press nor a note.
    let mut rig = Rig::new("switch_open", SWITCH, &[INVERT], TO_PROGRAM, &notes());
    rig.init(false);
    assert_eq!(rig.switch(true, 10), []);
    assert_eq!(rig.switch(false, 20), [on(60, 100)]);
}

/// The panic follows what the switch gives.
#[test]
fn an_inverted_panic() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("through_panic");
    fs::create_dir_all(&dir).unwrap();
    let write = |node: &str| {
        let hardware = format!(
            "panic = \"stop\"\n{}",
            DEVICES.replacen(
                "[inputs]",
                &format!("[inputs]\nstop = {SWITCH}, through = [{node}] }}"),
                1
            )
        );
        fs::write(dir.join("hardware.toml"), hardware).unwrap();
        let setup = "[[routes]]\nfrom = \"desk\"\nto = \"synth\"\n";
        fs::write(dir.join("setup.toml"), setup).unwrap();
        config::load(&dir)
    };
    let mut router = Router::new(&write(INVERT).unwrap());
    let (stop, desk) = (router.input("stop").unwrap(), router.input("desk").unwrap());
    router.init_switch(stop, true);
    router.handle(desk, &on(60, 100), |_, _| {});
    let mut sent = Vec::new();
    router.switch(stop, false, Duration::ZERO, |_, message| {
        sent.push(message.clone());
    });
    assert!(sent.contains(&off(60)), "{sent:?}");
    router.handle(desk, &on(60, 100), |_, _| {});
    router.switch(stop, true, Duration::from_millis(5), |_, message| {
        panic!("{message:?}");
    });

    let errors = write(r#"{ node = "map", in = [true], out = [1] }"#).unwrap_err();
    assert!(errors[0].reason.contains("must be on_off"), "{errors:?}");
}

/// `pickup` compares what comes out of the nodes.
#[test]
fn pickup_waits_for_the_result() {
    let setup = format!(
        "{TO_CC}[[routes]]\nuse = \"to_cc\"\nfrom = \"other\"\nto = \"synth\"\nparams = {{ cc = 80, channel = 1 }}\n"
    );
    let knob = format!("{KNOB}, pickup = true");
    let through = [r#"{ node = "range", out = [1, 0.5] }"#];
    let mut rig = Rig::new("pickup", &knob, &through, &setup, "");
    assert_eq!(rig.cc(0), [cc(80, 127)]);
    assert_eq!(rig.message(&cc(20, 100)), [cc(80, 100)]);
    // 120, then 89, which goes past 100.
    assert_eq!(rig.cc(14), []);
    assert_eq!(rig.cc(76), [cc(80, 89)]);
    // Below what it can give: its lowest value is enough.
    assert_eq!(rig.message(&cc(20, 10)), [cc(80, 10)]);
    assert_eq!(rig.cc(100), []);
    assert_eq!(rig.cc(127), [cc(80, 64)]);
}

/// What follows the control directly stays within its limits.
#[test]
fn a_parameter_stays_within_its_limits() {
    let patch = r#"
[inputs]
in = "unipolar"
[outputs]
out = "midi"
[params]
top = { type = "unipolar", default = 1 }
[[flows]]
from = "in"
through = [{ node = "range", out = [0, "$top"] }, { node = "mul", with = 0.5 }, { node = "to_cc", cc = 80, channel = 1 }]
to = "out"
"#;
    let setup = "[[routes]]\nuse = \"test\"\nfrom = \"other\"\nto = \"synth\"\nparams = { top = \"control\" }\n";
    let double = [r#"{ node = "range", out = [0, 2] }"#];
    let mut rig = Rig::new("limits", KNOB, &double, setup, patch);
    assert_eq!(rig.cc(127), []);
    assert_eq!(rig.message(&cc(20, 127)), [cc(80, 64)]);
    assert_eq!(rig.cc(32), []);
    assert_eq!(rig.message(&cc(20, 126)), [cc(80, 32)]);
}

const SCENES: &str = "[[scenes.a.routes]]\nuse = \"to_cc\"\nfrom = \"other\"\nto = \"synth\"\nparams = { cc = 81, channel = 1 }\n[[scenes.b.routes]]\nuse = \"to_cc\"\nfrom = \"other\"\nto = \"synth\"\nparams = { cc = 82, channel = 1 }\n[[scenes.c.routes]]\nuse = \"to_cc\"\nfrom = \"other\"\nto = \"synth\"\nparams = { cc = 83, channel = 1 }\n";

#[test]
fn zones_change_the_scene() {
    let setup = format!(
        "start = \"a\"\n[controls]\nscene = {{ from = \"control\", scenes = [\"a\", \"b\", \"c\"] }}\n{SCENES}"
    );
    let mut rig = Rig::new("scenes", KNOB, &[THIRDS], &setup, "");
    rig.cc(50);
    assert_eq!(rig.0.scene(), Some(1));
    rig.cc(127);
    assert_eq!(rig.0.scene(), Some(2));

    let mut rig = Rig::new("scenes_pot", POT, &[THIRDS], &setup, "");
    rig.pot(500);
    assert_eq!(rig.0.scene(), Some(1));

    // An encoder goes from the zone of the active scene to the next one.
    let turns = |rig: &mut Rig, clicks: usize, value: u8| {
        for _ in 0..clicks {
            rig.cc(value);
        }
        rig.0.scene()
    };
    let mut rig = Rig::new("scenes_encoder", ENDLESS, &[THIRDS], &setup, "");
    assert_eq!(turns(&mut rig, 12, 1), Some(0));
    assert_eq!(turns(&mut rig, 1, 1), Some(1));
    assert_eq!(turns(&mut rig, 75, 1), Some(1));
    assert_eq!(turns(&mut rig, 1, 1), Some(2));
}

/// Where only the presses count, they are those of the threshold.
#[test]
fn a_threshold_changes_the_scene() {
    let setup = format!("start = \"a\"\n[controls]\nscene = {{ b = \"control\" }}\n{SCENES}");
    let mut rig = Rig::new("threshold", KNOB, &[THRESHOLD], &setup, "");
    rig.cc(20);
    assert_eq!(rig.0.scene(), Some(0));
    rig.cc(100);
    assert_eq!(rig.0.scene(), Some(1));

    // A potentiometer has not been pressed at startup.
    let mut rig = Rig::new("threshold_pot", POT, &[THRESHOLD], &setup, "");
    rig.pot(1000);
    assert_eq!(rig.0.scene(), Some(0));
    rig.pot(0);
    rig.pot(1000);
    assert_eq!(rig.0.scene(), Some(1));
}

#[test]
fn a_threshold_in_a_group_of_buttons() {
    let setup = "[selectors]\ngroup = { control = 1 }\n[[routes]]\nuse = \"test\"\nfrom = \"group\"\nto = \"synth\"\n";
    let mut rig = Rig::new("group", KNOB, &[THRESHOLD], setup, &programs());
    assert_eq!(rig.cc(20), []);
    assert_eq!(rig.cc(100), [program(1)]);
    let mut rig = Rig::new("group_pot", POT, &[THRESHOLD], setup, &programs());
    assert_eq!(rig.pot(1000), []);
    rig.pot(0);
    assert_eq!(rig.pot(1000), [program(1)]);
}

/// An encoder starts from the place that gives the value in use.
#[test]
fn an_encoder_goes_through_its_nodes() {
    let setup = format!("[[routes]]\nfrom = \"desk\"\nto = \"synth\"\n{TO_CC}");
    let mut rig = Rig::new("encoder", ENDLESS, &[INVERT], &setup, "");
    rig.message(&cc(80, 100));
    // One click to the right goes down.
    assert_eq!(rig.cc(1).last(), Some(&cc(80, 99)));
    assert_eq!(rig.cc(127).last(), Some(&cc(80, 100)));

    let setup = "[[routes]]\nfrom = \"desk\"\nto = \"synth\"\n[[routes]]\nuse = \"test\"\nfrom = \"control\"\nto = \"synth\"\n";
    let mut rig = Rig::new("encoder_zones", ENDLESS, &[THIRDS], setup, &programs());
    rig.message(&program(1));
    // The nearest place of zone 1 is just above its border: only leaving it
    // gives something.
    assert_eq!(rig.cc(1), [cc(1, 1)]);
    assert_eq!(rig.cc(127), [cc(1, 127)]);
    assert_eq!(rig.cc(127), [cc(1, 127), program(0)]);
    // Zone 0 again, after something else has moved the program.
    rig.message(&program(1));
    assert_eq!(rig.cc(127), [cc(1, 127), program(0)]);

    let map = r#"{ node = "map", in = [0, 1, 2], out = [2, 0, 1] }"#;
    let mut rig = Rig::new("dial", DIAL, &[map], setup, &programs());
    rig.message(&program(0));
    assert_eq!(rig.cc(1), [cc(1, 1), program(1)]);
    assert_eq!(rig.cc(1), [cc(1, 1)]);
    assert_eq!(rig.cc(127), [cc(1, 127), program(0)]);
}

/// The noise of a potentiometer stops before the nodes.
#[test]
fn the_noise_of_a_pot() {
    let mut rig = Rig::new("noise", POT, &[THIRDS], TO_PROGRAM, &programs());
    // The border is at 716.1.
    assert_eq!(rig.pot(718), [program(2)]);
    for raw in [716, 717, 715, 718] {
        assert_eq!(rig.pot(raw), []);
    }
    assert_eq!(rig.pot(713), [program(1)]);
}

#[test]
fn mistakes() {
    let cases = [
        (
            KNOB,
            vec![r#"{ node = "to_cc", cc = 1, channel = 1 }"#],
            "input `control`: node `to_cc` cannot be used here (expected range, curve, abs, invert, map, zones, steps, sum, diff, avg, mul, min, max, to_on_off, to_selector): put it in a patch",
        ),
        (
            KNOB,
            vec![r#"{ node = "sum", with = "other" }"#],
            "input `control`: node `sum`: `with` can only have numbers here, not `other`: use a patch to combine controls",
        ),
        (
            KNOB,
            vec![r#"{ node = "range", out = [0, "$top"] }"#],
            "node `range`: `out` must be two numbers",
        ),
        (
            KNOB,
            vec!["3"],
            "input `control`: `through` must be a list of nodes",
        ),
        (
            KNOB,
            vec![THRESHOLD, THRESHOLD],
            "input `control`: node `zones` expects unipolar 0..1 or bipolar -1..1 but receives on/off",
        ),
        (
            SELECTOR,
            vec![THRESHOLD],
            "input `control`: node `zones` expects unipolar 0..1 or bipolar -1..1 but receives selector",
        ),
        (
            KNOB,
            vec![r#"{ node = "curve", in = [-1, 1], out = [0, 1] }"#],
            "input `control`: node `curve`: `in` must start with 0, because it receives unipolar 0..1",
        ),
        (
            r#"{ type = "midi", device = "c""#,
            vec![INVERT],
            "input `control`: `through` is for a control: to change the messages of a device, use a patch",
        ),
        (
            r#"{ type = "cc", source = "desk", channel = 1, cc = 1, toggle = true"#,
            vec![INVERT],
            "input `control`: `toggle` is for on_off controls, but this one is unipolar",
        ),
        (
            r#"{ type = "cc", source = "desk", channel = 1, cc = 1, pickup = true"#,
            vec![THRESHOLD],
            "input `control`: `pickup` is for unipolar and bipolar controls, but this one is on_off",
        ),
    ];
    for (i, (control, through, expected)) in cases.into_iter().enumerate() {
        let errors = load(&format!("mistake_{i}"), control, &through, TO_CC, &notes()).unwrap_err();
        assert_eq!(errors, [expected]);
    }
}

/// The type of the result counts for what the control is connected to.
#[test]
fn wrong_connections() {
    let errors = load("type", KNOB, &[INVERT], TO_PROGRAM, &notes()).unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].contains("but `control` is unipolar"),
        "{errors:?}"
    );

    let zones = r#"{ node = "zones", at = [0.5], out = [0, 3] }"#;
    let errors = load("positions", KNOB, &[zones], TO_PROGRAM, &programs()).unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].contains("has 3 positions, from 0 to 2, but `control` selects 3"),
        "{errors:?}"
    );
}

#[test]
fn a_large_number_gives_a_warning() {
    let config = load(
        "large",
        KNOB,
        &[r#"{ node = "sum", with = 64 }"#],
        TO_CC,
        &notes(),
    );
    let warnings = config.unwrap().warnings;
    assert_eq!(warnings.len(), 1);
    assert_eq!(
        warnings[0].reason,
        "input `control`: node `sum`: `with` has a number beyond 10: the usual values go up to 1, not 127"
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    /// Nodes give the same messages in the control as at the beginning of a
    /// patch, whatever the control does.
    #[test]
    fn the_same_as_in_a_patch(
        values in prop::collection::vec(0..=127_u8, 1..40),
        case in 0..5_usize,
        unplugged in 0..40_usize,
    ) {
        let cc = r#"{ node = "to_cc", cc = 80, channel = 1 }"#;
        let note = r#"{ node = "to_note", note = 60, channel = 1 }"#;
        let margin = r#"{ node = "zones", at = [0.3, 0.6], out = [false, true, false], margin = 0.1 }"#;
        let (kind, before, after) = [
            ("unipolar", vec![INVERT, r#"{ node = "sum", with = 0.2 }"#], cc),
            ("on_off", vec![margin], note),
            ("on_off", vec![margin, INVERT], note),
            ("on_off", vec![THRESHOLD], cc),
            ("unipolar", vec![r#"{ node = "zones", at = [0.2, 0.5], out = [1, 0, 0.5], as = "unipolar" }"#], cc),
        ][case].clone();
        let mut inside = Rig::new(
            &format!("same_inside_{case}"), KNOB, &before, TO_PROGRAM,
            &patch(&format!("{kind:?}"), after),
        );
        let nodes = [before, vec![after]].concat().join(", ");
        let mut outside = Rig::new(
            &format!("same_outside_{case}"), KNOB, &[], TO_PROGRAM,
            &patch(r#""unipolar""#, &nodes),
        );
        for (i, value) in values.into_iter().enumerate() {
            prop_assert_eq!(inside.cc(value), outside.cc(value));
            if i == unplugged {
                prop_assert_eq!(inside.unplug(), outside.unplug());
            }
        }
    }
}
