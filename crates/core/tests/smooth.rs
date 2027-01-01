//! `smooth`: a value that glides instead of jumping.

use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;
use proptest::prelude::*;

const HARDWARE: &str = r#"
[inputs]
desk = { type = "midi", device = "a" }
keys = { type = "midi", device = "c" }
knob = { type = "cc", source = "desk", channel = 1, cc = 1 }
other = { type = "cc", source = "desk", channel = 1, cc = 2 }
button = { type = "cc", source = "desk", channel = 1, cc = 3, as = "on_off" }
time = { type = "cc", source = "desk", channel = 1, cc = 4, as = "selector" }
scene = { type = "program", source = "desk", channel = 1 }
wheel = { type = "pitchbend", source = "desk", channel = 1 }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0, deadband = 4 }
switch = { type = "switch", pin = "GPIO5", debounce_ms = 0 }
[outputs]
synth = { type = "midi", device = "b" }
"#;
const TO_CC: &str = r#"{ node = "to_cc", cc = 80, channel = 1 }"#;
const SMOOTH: &str = r#"{ node = "smooth", time = "20ms" }"#;

fn route(from: &str) -> String {
    format!("[[routes]]\nuse = \"test\"\nfrom = \"{from}\"\nto = \"synth\"\n")
}

/// A patch with one flow.
fn patch(kind: &str, through: &[&str]) -> String {
    let through = through.join(", ");
    format!(
        "[inputs]\nin = \"{kind}\"\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{through}]\nto = \"out\"\n"
    )
}

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("smooth_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).map_err(|errors| errors.into_iter().map(|error| error.reason).collect())
}

struct Rig {
    router: Router,
    ms: u64,
}

impl Rig {
    fn new(name: &str, setup: &str, patch: &str) -> Self {
        let router = Router::new(&load(name, setup, patch).unwrap());
        Self { router, ms: 0 }
    }

    fn give(&mut self, device: &str, message: &Message) -> Vec<Message> {
        let input = self.router.input(device).unwrap();
        let mut sent = Vec::new();
        self.router
            .handle(input, message, |_, message| sent.push(message.clone()));
        sent
    }

    fn cc(&mut self, number: u8, value: u8) -> Vec<Message> {
        self.give("desk", &cc(number, value))
    }

    /// What it sends during this time, with the millisecond of each message,
    /// counted from now.
    fn wait(&mut self, ms: u64) -> Vec<(u64, Message)> {
        let mut sent = Vec::new();
        for passed in 1..=ms {
            let now = Duration::from_millis(self.ms + passed);
            self.router
                .poll(now, |_, message| sent.push((passed, message.clone())));
        }
        self.ms += ms;
        sent
    }

    fn pot(&mut self, raw: u16) -> Vec<Message> {
        let input = self.router.input("pot").unwrap();
        let mut sent = Vec::new();
        self.router
            .adc(input, raw, |_, message| sent.push(message.clone()));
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

const fn bend(value: i16) -> Message {
    Message::PitchBend { channel: 1, value }
}

/// These values of CC 80, every 5 ms.
fn glide<const N: usize>(values: [u8; N]) -> Vec<(u64, Message)> {
    let times = (5..).step_by(5);
    let values = values.into_iter().map(|value| cc(80, value));
    times.zip(values).collect()
}

#[test]
fn it_glides_to_each_new_value() {
    let mut rig = Rig::new(
        "glide",
        &route("knob"),
        &patch("unipolar", &[SMOOTH, TO_CC]),
    );
    // Nothing tells where the first one comes from.
    assert_eq!(rig.cc(1, 20), [cc(80, 20)]);
    assert_eq!(rig.wait(50), []);
    assert_eq!(rig.cc(1, 100), []);
    assert_eq!(rig.wait(50), glide([40, 60, 80, 100]));
    assert_eq!(rig.cc(1, 0), []);
    assert_eq!(rig.wait(50), glide([75, 50, 25, 0]));
}

#[test]
fn another_value_starts_from_where_it_is() {
    let mut rig = Rig::new("turn", &route("knob"), &patch("unipolar", &[SMOOTH, TO_CC]));
    rig.cc(1, 0);
    rig.cc(1, 80);
    assert_eq!(rig.wait(10), glide([20, 40]));
    assert_eq!(rig.cc(1, 0), []);
    assert_eq!(rig.wait(50), glide([30, 20, 10, 0]));
    // The same value again does not slow it down.
    rig.cc(1, 80);
    assert_eq!(rig.wait(10), glide([20, 40]));
    assert_eq!(rig.cc(1, 80), []);
    assert_eq!(rig.wait(50), glide([60, 80]));
}

#[test]
fn no_time_is_no_glide() {
    let node = r#"{ node = "smooth", time = "0ms" }"#;
    let mut rig = Rig::new("zero", &route("knob"), &patch("unipolar", &[node, TO_CC]));
    for value in [20, 100, 0] {
        assert_eq!(rig.cc(1, value), [cc(80, value)]);
        assert_eq!(rig.wait(20), []);
    }
}

#[test]
fn the_end_is_exact() {
    let node = r#"{ node = "smooth", time = "12ms" }"#;
    let mut rig = Rig::new("end", &route("knob"), &patch("unipolar", &[node, TO_CC]));
    rig.cc(1, 0);
    rig.cc(1, 120);
    let expected = [(5, cc(80, 50)), (10, cc(80, 100)), (12, cc(80, 120))];
    assert_eq!(rig.wait(50), expected);
}

#[test]
fn a_button_can_open_it_slowly() {
    let mut rig = Rig::new(
        "button",
        &route("button"),
        &patch("on_off", &[SMOOTH, TO_CC]),
    );
    assert_eq!(rig.cc(3, 0), [cc(80, 0)]);
    assert_eq!(rig.cc(3, 127), []);
    assert_eq!(rig.wait(30), glide([32, 64, 95, 127]));
    assert_eq!(rig.cc(3, 0), []);
    assert_eq!(rig.wait(30), glide([95, 64, 32, 0]));
}

#[test]
fn a_late_wake_up_gives_one_value() {
    let mut rig = Rig::new("late", &route("knob"), &patch("unipolar", &[SMOOTH, TO_CC]));
    rig.cc(1, 0);
    rig.cc(1, 80);
    let mut sent = Vec::new();
    rig.router.poll(Duration::from_millis(15), |_, message| {
        sent.push(message.clone());
    });
    assert_eq!(sent, [cc(80, 60)]);
    rig.ms = 15;
    assert_eq!(rig.wait(10), [(5, cc(80, 80))]);
    assert_eq!(rig.router.next_deadline(), None);
}

#[test]
fn a_bipolar_keeps_its_centre() {
    let bend_to = r#"{ node = "to_pitchbend", channel = 1 }"#;
    let text = patch("bipolar", &[SMOOTH, bend_to]);
    let mut rig = Rig::new("bipolar", &route("wheel"), &text);
    assert_eq!(rig.give("desk", &bend(0)), [bend(0)]);
    rig.give("desk", &bend(-8192));
    let sent = [-2048, -4096, -6144, -8192].map(bend);
    assert_eq!(
        rig.wait(30).into_iter().map(|(_, m)| m).collect::<Vec<_>>(),
        sent
    );
    // The wheel is unplugged: nothing stays bent, and nothing moves any more.
    let desk = rig.router.input("desk").unwrap();
    let mut sent = Vec::new();
    rig.router
        .unplug(desk, |_, message| sent.push(message.clone()));
    assert_eq!(sent, [bend(0)]);
    assert_eq!(rig.wait(30), []);
    assert_eq!(rig.give("desk", &bend(-8192)), [bend(-8192)]);
}

#[test]
fn a_message_of_a_keyboard_glides() {
    let text = patch("midi", &[r#"{ node = "from_cc", cc = 1 }"#, SMOOTH, TO_CC]);
    let mut rig = Rig::new("from", &route("desk"), &text);
    assert_eq!(rig.cc(1, 0), [cc(80, 0)]);
    rig.cc(1, 40);
    // Nothing else goes through.
    assert_eq!(rig.cc(9, 40), []);
    assert_eq!(rig.wait(30), glide([10, 20, 30, 40]));
}

#[test]
fn a_calculation_comes_after() {
    let text = "[inputs]\nin = \"unipolar\"\nother = \"unipolar\"\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nthrough = [{ node = \"smooth\", time = \"20ms\" }, { node = \"mul\", with = \"other\" }, { node = \"to_cc\", cc = 80, channel = 1 }]\nto = \"out\"\n";
    let setup = "[[routes]]\nuse = \"test\"\ninputs = { in = \"knob\", other = \"other\" }\nto = \"synth\"\n";
    let mut rig = Rig::new("mul", setup, text);
    assert_eq!(rig.cc(1, 0), [cc(80, 0)]);
    assert_eq!(rig.cc(2, 127), []);
    rig.cc(1, 80);
    assert_eq!(rig.wait(30), glide([20, 40, 60, 80]));
    assert_eq!(rig.cc(2, 0), [cc(80, 0)]);
}

/// A knob that sets a parameter, used by the notes of another device.
fn force(params: &str) -> (String, String) {
    (
        format!(
            "[[routes]]\nuse = \"test\"\ninputs = {{ in = \"knob\", keys = \"keys\" }}\nto = \"synth\"\n{params}"
        ),
        format!(
            "[inputs]\nin = \"unipolar\"\nkeys = \"midi\"\n[outputs]\nout = \"midi\"\n[params]\nforce = {{ type = \"unipolar\", default = 1 }}\n[[flows]]\nfrom = \"in\"\nthrough = [{SMOOTH}]\nto = \"$force\"\n[[flows]]\nfrom = \"keys\"\nthrough = [{{ node = \"velocity\", out = [\"$force\", \"$force\"] }}]\nto = \"out\"\n"
        ),
    )
}

impl Rig {
    /// The velocity of a note that is played now.
    fn velocity(&mut self) -> u8 {
        let note = |velocity| Message::NoteOn {
            channel: 1,
            note: 60,
            velocity,
        };
        let sent = self.give("keys", &note(1));
        self.give("keys", &note(0));
        let [Message::NoteOn { velocity, .. }] = sent[..] else {
            panic!("{sent:?}")
        };
        velocity
    }
}

#[test]
fn a_parameter_glides() {
    let (setup, text) = force("");
    let mut rig = Rig::new("param", &setup, &text);
    assert_eq!(rig.velocity(), 127);
    rig.cc(1, 20);
    assert_eq!(rig.velocity(), 20);
    rig.cc(1, 100);
    rig.wait(10);
    assert_eq!(rig.velocity(), 60);
    rig.wait(10);
    assert_eq!(rig.velocity(), 100);
}

#[test]
fn a_new_configuration_knows_where_the_knob_is() {
    let (setup, text) = force("");
    let config = load("reload", &setup, &text).unwrap();
    let mut router = Router::new(&config);
    let desk = router.input("desk").unwrap();
    router.handle(desk, &cc(1, 30), |_, _| ());
    let mut new = Router::new(&config);
    router.replace(&mut new, |_, _| panic!("nothing to send"));
    let mut rig = Rig { router: new, ms: 0 };
    assert_eq!(rig.wait(1), []);
    assert_eq!(rig.velocity(), 30);
}

/// A signal that glides moves what another flow sends.
fn by_signal() -> String {
    format!(
        "[inputs]\nin = \"on_off\"\n[outputs]\nout = \"midi\"\n[signals]\nlevel = \"unipolar\"\n[[flows]]\nfrom = \"in\"\nthrough = [{SMOOTH}]\nto = \"level\"\n[[flows]]\nfrom = \"level\"\nthrough = [{{ node = \"to_cc\", cc = 64, channel = 1 }}]\nto = \"out\"\n"
    )
}

#[test]
fn a_signal_glides_and_lets_go() {
    let mut rig = Rig::new("signal", &route("button"), &by_signal());
    assert_eq!(rig.cc(3, 0), [cc(64, 0)]);
    rig.cc(3, 127);
    let values: Vec<Message> = rig.wait(30).into_iter().map(|(_, m)| m).collect();
    assert_eq!(values, [32, 64, 95, 127].map(|value| cc(64, value)));
    let desk = rig.router.input("desk").unwrap();
    let mut sent = Vec::new();
    rig.router
        .unplug(desk, |_, message| sent.push(message.clone()));
    assert_eq!(sent, [cc(64, 0)]);
}

#[test]
fn nothing_is_sent_at_startup() {
    let mut rig = Rig::new("startup", &route("switch"), &by_signal());
    let switch = rig.router.input("switch").unwrap();
    rig.router.init_switch(switch, true);
    assert_eq!(rig.wait(50), []);
}

#[test]
fn the_noise_of_a_potentiometer_does_not_move_it() {
    let mut rig = Rig::new("noise", &route("pot"), &patch("unipolar", &[SMOOTH, TO_CC]));
    assert_eq!(rig.pot(0), [cc(80, 0)]);
    rig.pot(512);
    assert_eq!(rig.wait(30).len(), 4);
    for raw in [513, 511, 514] {
        assert_eq!(rig.pot(raw), []);
        assert_eq!(rig.router.next_deadline(), None);
    }
}

#[test]
fn its_time_can_change() {
    let text = format!(
        "{}[params]\ntime = {{ type = \"selector\", options = [\"20ms\", \"10ms\"], default = 0 }}\n",
        patch(
            "unipolar",
            &[r#"{ node = "smooth", time = "$time" }"#, TO_CC]
        )
    );
    let setup = format!("{}params = {{ time = \"time\" }}\n", route("knob"));
    let mut rig = Rig::new("time", &setup, &text);
    rig.cc(1, 0);
    rig.cc(1, 80);
    // The way that has begun keeps its length.
    rig.cc(4, 127);
    assert_eq!(rig.wait(30), glide([20, 40, 60, 80]));
    rig.cc(1, 0);
    assert_eq!(rig.wait(30), glide([40, 0]));
}

#[test]
fn it_can_last_a_note_value() {
    let node = r#"{ node = "smooth", time = "1/64" }"#;
    let text = patch("unipolar", &[node, TO_CC]);
    let errors = load("no_clock", &route("knob"), &text).unwrap_err();
    assert!(errors[0].contains("[clock]"), "{errors:?}");
    // A beat of 320 ms.
    let setup = format!("[clock]\ntempo = \"187.5bpm\"\n{}", route("knob"));
    let mut rig = Rig::new("clock", &setup, &text);
    rig.cc(1, 0);
    rig.cc(1, 80);
    let sent = rig.wait(50);
    assert_eq!(sent, glide([20, 40, 60, 80]));
}

#[test]
fn a_scene_that_ends_lets_go() {
    let bend_to = r#"{ node = "to_pitchbend", channel = 1 }"#;
    let setup = format!(
        "start = \"a\"\n{}[scenes.b]\nroutes = [{{ from = \"keys\", to = \"synth\" }}]\n[controls.scene]\nfrom = \"scene\"\nscenes = [\"a\", \"b\"]\n",
        route("wheel").replace("[[routes]]", "[[scenes.a.routes]]")
    );
    let mut rig = Rig::new("scene", &setup, &patch("bipolar", &[SMOOTH, bend_to]));
    rig.give("desk", &bend(0));
    rig.give("desk", &bend(8191));
    assert_eq!(rig.wait(10).len(), 2);
    let scene = |number| Message::ProgramChange { channel: 1, number };
    assert_eq!(rig.give("desk", &scene(1)), [bend(0)]);
    assert_eq!(rig.wait(30), []);
    assert_eq!(rig.give("desk", &bend(100)), []);
    assert_eq!(rig.wait(30), []);
    assert_eq!(rig.give("desk", &scene(0)), []);
    assert_eq!(rig.wait(30), []);
    assert_eq!(rig.give("desk", &bend(200)), [bend(200)]);
}

#[test]
fn a_panic_stops_it() {
    let mut rig = Rig::new(
        "panic",
        &route("knob"),
        &patch("unipolar", &[SMOOTH, TO_CC]),
    );
    rig.cc(1, 0);
    rig.cc(1, 80);
    rig.wait(10);
    rig.router.panic(|_, _| ());
    assert_eq!(rig.wait(30), []);
}

#[test]
fn mistakes() {
    let delay = r#"{ node = "delay", time = "1ms" }"#;
    let refused = "cannot come after a movement or a calculation with other inputs: put the result in a signal, from which another flow begins";
    for (i, (kind, through, expected)) in [
        ("unipolar", vec![r#"{ node = "smooth" }"#, TO_CC], "node `smooth`: missing key `time`".to_owned()),
        ("midi", vec![SMOOTH], "node `smooth` expects on/off or unipolar 0..1 or bipolar -1..1 but receives note or other MIDI".into()),
        ("unipolar", vec![SMOOTH, TO_CC, delay], "node `delay` must come before `smooth`: it then delays the whole movement".into()),
        ("unipolar", vec![SMOOTH, SMOOTH, TO_CC], format!("node `smooth` {refused}")),
        ("on_off", vec![r#"{ node = "envelope" }"#, SMOOTH, TO_CC], format!("node `smooth` {refused}")),
    ]
    .into_iter()
    .enumerate()
    {
        let errors = load(&format!("error_{i}"), &route("knob"), &patch(kind, &through));
        assert_eq!(errors.unwrap_err()[0], expected);
    }
}

proptest! {
    /// It never leaves the travel of the knob, and always ends on its position.
    #[test]
    fn it_always_arrives(moves in prop::collection::vec((0..128_u8, 0..40_u64), 1..30)) {
        let mut rig = Rig::new("arrives", &route("knob"), &patch("unipolar", &[SMOOTH, TO_CC]));
        let mut last = None;
        for (value, ms) in &moves {
            let now = rig.cc(1, *value);
            last = now.last().cloned().or(last);
            last = rig.wait(*ms).last().map(|(_, m)| m.clone()).or(last);
        }
        last = rig.wait(25).last().map(|(_, m)| m.clone()).or(last);
        prop_assert_eq!(last, moves.last().map(|(value, _)| cc(80, *value)));
        prop_assert_eq!(rig.router.next_deadline(), None);
    }
}
