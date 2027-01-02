//! Why each message goes out.

use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config;
use midiweaver_core::midi::Message;
use midiweaver_core::router::{Cause, PortId, Router};

const HARDWARE: &str = r#"
panic = "red"
[inputs]
keys = { type = "midi", device = "a" }
desk = { type = "midi", device = "b" }
knob = { type = "cc", source = "desk", channel = 1, cc = 1 }
go = { type = "cc", source = "desk", channel = 1, cc = 3, as = "on_off" }
back = { type = "cc", source = "desk", channel = 1, cc = 4, as = "on_off" }
button = { type = "switch", pin = "GPIO5", debounce_ms = 5 }
red = { type = "switch", pin = "GPIO6" }
[outputs]
synth = { type = "midi", device = "c" }
"#;

const ROUTE: &str = "[[routes]]\nuse = \"test\"\ninputs = { in = \"keys\" }\nto = \"synth\"\n";

struct Rig {
    router: Router,
    sent: RefCell<Vec<(Cause, String)>>,
}

impl Rig {
    /// `name` must be unique, because tests run in parallel.
    fn new(name: &str, setup: &str, patch: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("causes_{name}"));
        fs::create_dir_all(dir.join("patches")).unwrap();
        fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
        fs::write(dir.join("setup.toml"), setup).unwrap();
        fs::write(dir.join("patches/test.toml"), patch).unwrap();
        Self {
            router: Router::new(&config::load(&dir).unwrap()),
            sent: RefCell::default(),
        }
    }

    /// A patch whose notes go through these nodes.
    fn of(name: &str, through: &str) -> Self {
        let patch = format!(
            "[inputs]\nin = \"midi\"\n[outputs]\nout = \"midi\"\n\
             [[flows]]\nfrom = \"in\"\nthrough = [{through}]\nto = \"out\"\n"
        );
        Self::new(name, ROUTE, &patch)
    }

    /// What goes out while `action` is done.
    fn during(
        &mut self,
        action: impl FnOnce(&mut Router, &mut dyn FnMut(PortId, &Message)),
    ) -> Vec<(Cause, String)> {
        let causes = self.router.causes();
        action(&mut self.router, &mut |_, message| {
            let mut sent = self.sent.borrow_mut();
            sent.push((causes.now(), message.to_string()));
        });
        assert_eq!(causes.now(), Cause::Event, "it lasts");
        self.sent.take()
    }

    fn receive(&mut self, input: &str, bytes: &[u8]) -> Vec<(Cause, String)> {
        let input = self.router.input(input).unwrap();
        let message = Message::parse(bytes).unwrap();
        self.during(|router, send| router.handle(input, &message, send))
    }

    fn wait(&mut self, ms: u64) -> Vec<(Cause, String)> {
        self.during(|router, send| router.poll(Duration::from_millis(ms), send))
    }
}

#[track_caller]
fn all(sent: &[(Cause, String)], cause: Cause) {
    assert!(!sent.is_empty());
    assert!(sent.iter().all(|(c, _)| *c == cause), "{sent:?}");
}

const NOTE: [u8; 3] = [0x90, 60, 100];

#[test]
fn what_follows_an_event_is_told_from_what_comes_later() {
    let mut rig = Rig::of("delay", r#"{ node = "delay", time = "100ms" }"#);
    assert!(rig.receive("keys", &NOTE).is_empty());
    all(&rig.wait(100), Cause::Delay);

    let mut rig = Rig::of("plain", r#"{ node = "transpose", semitones = 1 }"#);
    all(&rig.receive("keys", &NOTE), Cause::Event);
}

#[test]
fn each_node_that_plays_by_itself_has_its_name() {
    let arpeggiator = r#"{ node = "arpeggiator", step = "100ms" }"#;
    let mut rig = Rig::of("arpeggiator", arpeggiator);
    all(&rig.receive("keys", &NOTE), Cause::Arpeggiator);
    all(&rig.wait(400), Cause::Arpeggiator);

    // The last one that held it back.
    let both = format!(r#"{arpeggiator}, {{ node = "delay", time = "30ms" }}"#);
    let mut rig = Rig::of("both", &both);
    assert!(rig.receive("keys", &NOTE).is_empty());
    all(&rig.wait(90), Cause::Delay);

    let cc = r#"{ node = "to_cc", cc = 74, channel = 1 }"#;
    for (name, node, cause) in [
        ("envelope", r#"attack = "100ms""#, Cause::Envelope),
        ("lfo", r#"period = "200ms""#, Cause::Lfo),
    ] {
        let through = format!(r#"{{ node = "{name}", {node} }}, {cc}"#);
        let mut rig = Rig::of(name, &through);
        rig.receive("keys", &NOTE);
        all(&rig.wait(90), cause);
    }
}

#[test]
fn a_motion_that_moves_a_parameter_or_a_signal_has_its_name() {
    let patch = r#"
[inputs]
in = "midi"
knob = "unipolar"
[outputs]
out = "midi"
[signals]
level = "unipolar"
[[flows]]
from = "knob"
through = [{ node = "smooth", time = "100ms" }]
to = "level"
[[flows]]
from = "level"
through = [{ node = "to_cc", cc = 74, channel = 1 }]
to = "out"
[[flows]]
from = "in"
to = "out"
"#;
    let setup =
        "[[routes]]\nuse = \"test\"\ninputs = { in = \"keys\", knob = \"knob\" }\nto = \"synth\"\n";
    let mut rig = Rig::new("smooth", setup, patch);
    rig.receive("desk", &[0xB0, 1, 0]);
    rig.receive("desk", &[0xB0, 1, 127]);
    all(&rig.wait(90), Cause::Smooth);
}

#[test]
fn what_a_midi_signal_passes_on_keeps_its_cause() {
    let patch = r#"
[inputs]
in = "midi"
[outputs]
out = "midi"
[signals]
late = "midi"
[[flows]]
from = "in"
through = [{ node = "delay", time = "100ms" }]
to = "late"
[[flows]]
from = "late"
through = [{ node = "transpose", semitones = 1 }]
to = "out"
"#;
    let mut rig = Rig::new("signal", ROUTE, patch);
    rig.receive("keys", &NOTE);
    all(&rig.wait(100), Cause::Delay);
}

#[test]
fn a_scene_an_output_and_a_panic_have_theirs() {
    let setup = r#"
start = "one"
[controls]
scene = { one = "back", two = "go" }

[[scenes.one.routes]]
from = "keys"
to = "synth"
[[scenes.two.routes]]
from = "keys"
to = "synth"
[[scenes.two.send]]
to = "synth"
channel = 1
program = 4
"#;
    let mut rig = Rig::new("scenes", setup, "[inputs]\n");
    let output = rig.router.output("synth").unwrap();
    all(&rig.receive("desk", &[0xB0, 3, 127]), Cause::Scene(1));
    let connected = rig.during(|router, send| router.connected(output, send));
    all(&connected, Cause::Connected);
    all(
        &rig.during(|r, send| r.select_scene(1, send)),
        Cause::Scene(1),
    );

    rig.receive("keys", &NOTE);
    let keys = rig.router.input("keys").unwrap();
    all(
        &rig.during(|router, send| router.unplug(keys, send)),
        Cause::Unplugged,
    );
    rig.receive("keys", &NOTE);
    let red = rig.router.input("red").unwrap();
    let pressed = rig.during(|router, send| router.switch(red, true, Duration::ZERO, send));
    all(&pressed, Cause::Panic);
    rig.receive("keys", &NOTE);
    all(&rig.during(|r, send| r.panic(send)), Cause::Panic);
}

#[test]
fn a_switch_that_bounces_is_told_later() {
    let setup = "[[routes]]\nfrom = \"button\"\nuse = \"to_note\"\nparams = { note = 36, channel = 1 }\nto = \"synth\"\n";
    let mut rig = Rig::new("switch", setup, "[inputs]\n");
    let button = rig.router.input("button").unwrap();
    let mut press = |closed, ms| {
        rig.during(|router, send| router.switch(button, closed, Duration::from_millis(ms), send))
    };
    all(&press(true, 0), Cause::Event);
    assert!(press(false, 1).is_empty());
    all(&rig.wait(5), Cause::Switch);
}
