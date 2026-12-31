//! Replacing the configuration while playing.

use std::fs;
use std::path::Path;
use std::slice;
use std::time::Duration;

use midiweaver_core::config::{self, Config, ControlMessage, Input, Node, Order, Setting};
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::{PortId, Router};
use proptest::prelude::*;

/// What can happen to an input, whatever it is: how it is read depends on what
/// is there.
#[derive(Clone, Copy, Debug)]
struct Op {
    input: prop::sample::Index,
    value: u8,
    note: u8,
    wait: u64,
    unplug: bool,
}

fn op() -> impl Strategy<Value = Op> {
    let value = prop_oneof![Just(0), Just(127), Just(64), 0..=127u8];
    let wait = prop_oneof![3 => Just(0), 1 => 0..700u64];
    let unplug = prop_oneof![20 => Just(false), 1 => Just(true)];
    let input = any::<prop::sample::Index>();
    (input, value, 58..62u8, wait, unplug).prop_map(|(input, value, note, wait, unplug)| Op {
        input,
        value,
        note,
        wait,
        unplug,
    })
}

fn control_message(control: ControlMessage, channel: u8, value: u8) -> Message {
    match control {
        ControlMessage::Cc(number) => Message::ControlChange {
            channel,
            number,
            value,
        },
        ControlMessage::PitchBend => Message::PitchBend {
            channel,
            value: (i16::from(value) - 64) * 128,
        },
        ControlMessage::Aftertouch => Message::ChannelPressure { channel, value },
        ControlMessage::Program => Message::ProgramChange {
            channel,
            number: value % 8,
        },
        ControlMessage::Note { note, .. } => Message::NoteOn {
            channel,
            note,
            velocity: value,
        },
    }
}

/// A router, with the messages that it sends.
struct Player {
    router: Router,
    inputs: Vec<(PortId, Input)>,
    now: Duration,
    sent: Vec<(String, Message)>,
}

impl Player {
    fn new(config: &Config) -> Self {
        let router = Router::new(config);
        let inputs = config.hardware.inputs.iter();
        let inputs = inputs.map(|(name, input)| (router.input(name).unwrap(), input.clone()));
        Self {
            inputs: inputs.collect(),
            router,
            now: Duration::ZERO,
            sent: Vec::new(),
        }
    }

    fn act(&mut self, act: impl FnOnce(&mut Router, &mut dyn FnMut(PortId, &Message))) {
        let mut sent = Vec::new();
        act(&mut self.router, &mut |to, message| {
            sent.push((to, message.clone()));
        });
        for (to, message) in sent {
            let name = self.router.output_name(to).to_owned();
            self.sent.push((name, message));
        }
    }

    fn play(&mut self, op: Op) {
        self.now += Duration::from_millis(op.wait);
        let now = self.now;
        self.act(|router, send| router.poll(now, send));
        if self.inputs.is_empty() {
            return;
        }
        let (id, input) = &self.inputs[op.input.index(self.inputs.len())];
        let (id, value) = (*id, op.value);
        match input.clone() {
            Input::Midi { .. } | Input::Din { .. } if op.unplug => {
                self.act(|router, send| router.unplug(id, send));
            }
            Input::Midi { .. } | Input::Din { .. } => self.receive(
                id,
                &Message::NoteOn {
                    channel: 1,
                    note: op.note,
                    velocity: value,
                },
            ),
            Input::Control {
                source,
                channel,
                message,
                ..
            } => {
                let source = self.router.input(&source).unwrap();
                self.receive(source, &control_message(message, channel, value));
            }
            Input::Adc { .. } => {
                let raw = u16::from(value) * 8 + u16::from(value) / 18;
                self.act(|router, send| router.adc(id, raw, send));
            }
            Input::Switch { .. } => {
                self.act(|router, send| router.switch(id, value >= 64, now, send));
            }
            Input::Encoder { .. } => {
                let clicks = i16::from(value % 5) - 2;
                self.act(|router, send| router.turn(id, clicks, send));
            }
        }
    }

    fn receive(&mut self, input: PortId, message: &Message) {
        self.act(|router, send| router.handle(input, message, send));
    }

    fn take(&mut self) -> Vec<(String, Message)> {
        std::mem::take(&mut self.sent)
    }

    fn replace(&mut self, config: &Config) -> Vec<(String, Message)> {
        let mut new = Router::new(config);
        self.act(|router, send| router.replace(&mut new, send));
        self.router = new;
        let inputs = config.hardware.inputs.iter();
        let id = |name: &str| self.router.input(name).unwrap();
        self.inputs = inputs.map(|(n, i)| (id(n), i.clone())).collect();
        self.take()
    }
}

/// An arpeggio draws its notes from the start again.
fn forget_chance(config: &mut Config) {
    let flows = config.setup.flows.iter_mut();
    for flow in flows.chain(config.setup.setters.iter_mut().map(|s| &mut s.flow)) {
        for node in &mut flow.through {
            if let Node::Arpeggiator(settings) = node {
                settings.order = Order::Up;
            }
        }
        for option in flow
            .live
            .iter_mut()
            .flat_map(|live| &mut live.options)
            .flatten()
        {
            if let Setting::Order(order) = option {
                *order = Order::Down;
            }
        }
    }
}

fn examples() -> Vec<(String, Config)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut examples = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let dir = entry.unwrap().path();
        if dir.join("setup.toml").exists() {
            let name = dir.file_name().unwrap().to_string_lossy().into_owned();
            let mut config = config::load(&dir).unwrap();
            forget_chance(&mut config);
            examples.push((name, config));
        }
    }
    examples.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(examples.len() > 20);
    examples
}

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
desk = { type = "midi", device = "b" }
one = { type = "cc", source = "desk", channel = 1, cc = 1, as = "on_off" }
two = { type = "cc", source = "desk", channel = 1, cc = 2, as = "on_off", toggle = true }
level = { type = "cc", source = "desk", channel = 1, cc = 4 }
wheel = { type = "cc", source = "desk", channel = 1, cc = 5, right = 1, left = 127, steps = 10 }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0 }
button = { type = "switch", chip = "mcp23017", bus = "i2c-1", pin = "GPA0", interrupt = "GPIO17" }
[outputs]
synth = { type = "midi", device = "c" }
drums = { type = "midi", device = "d" }
"#;

/// A control sets the highest velocity, up to TOP.
const PATCH: &str = r#"
[inputs]
keys = "midi"
knob = "TYPE"
[outputs]
out = "midi"
[params]
force = { type = "unipolar", default = 0.5 }
[[flows]]
from = "knob"
through = [{ node = "range", out = [0.0, TOP] }]
to = "$force"
[[flows]]
from = "keys"
through = [{ node = "velocity", out = ["$force", "$force"] }]
to = "out"
"#;
const PATCHED: &str = r#"
[[routes]]
use = "force"
inputs = { keys = "keys", knob = "level" }
to = "synth"
"#;

const ROUTE: &str = "[[routes]]\nfrom = \"keys\"\nto = \"synth\"\n";

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str) -> Config {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("reload_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    let top = if setup.contains("half") { "0.5" } else { "1.0" };
    let patch = PATCH.replace("TOP", top);
    for (name, kind) in [("force", "unipolar"), ("force_on", "on_off")] {
        let patch = patch.replace("TYPE", kind);
        fs::write(dir.join(format!("patches/{name}.toml")), patch).unwrap();
    }
    config::load(&dir).unwrap()
}

const fn cc(channel: u8, number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel,
        number,
        value,
    }
}

const fn note(channel: u8, note: u8, velocity: u8) -> Message {
    Message::NoteOn {
        channel,
        note,
        velocity,
    }
}

impl Player {
    fn hears(&mut self, input: &str, message: &Message) -> Vec<(String, Message)> {
        self.receive(self.router.input(input).unwrap(), message);
        self.take()
    }

    /// The velocity of a note now.
    fn force(&mut self) -> u8 {
        let sent = self.hears("keys", &note(1, 60, 100));
        let [(_, Message::NoteOn { velocity, .. })] = sent.as_slice() else {
            panic!("{sent:?}");
        };
        let velocity = *velocity;
        self.hears("keys", &note(1, 60, 0));
        velocity
    }

    fn waits(&mut self, millis: u64) -> Vec<(String, Message)> {
        self.now += Duration::from_millis(millis);
        let now = self.now;
        self.act(|router, send| router.poll(now, send));
        self.take()
    }
}

fn to(output: &str, messages: &[Message]) -> Vec<(String, Message)> {
    let messages = messages.iter().cloned();
    messages
        .map(|message| (output.to_owned(), message))
        .collect()
}

#[test]
fn held_notes_are_released_where_they_play() {
    let first = load("notes", "[[routes]]\nfrom = \"keys\"\nto = \"synth\"");
    let next = load("notes_2", "[[routes]]\nfrom = \"keys\"\nto = \"drums\"");
    let mut player = Player::new(&first);
    player.hears("keys", &note(1, 60, 100));
    let off = Message::NoteOff {
        channel: 1,
        note: 60,
        velocity: 0,
    };
    let silence = [off, cc(1, 64, 0), cc(1, 123, 0)];
    assert_eq!(player.replace(&next), to("synth", &silence));
    // The key goes up in the new configuration.
    let sent = player.hears("keys", &note(1, 60, 0));
    assert!(sent.iter().all(|(output, _)| output == "drums"), "{sent:?}");
    let press = note(1, 62, 100);
    assert_eq!(player.hears("keys", &press), to("drums", &[press]));
}

#[test]
fn a_control_counts_from_where_it_is() {
    let half = format!("# half\n{PATCHED}");
    let mut player = Player::new(&load("level", PATCHED));
    assert_eq!(player.force(), 64);
    player.hears("desk", &cc(1, 4, 127));
    assert_eq!(player.force(), 127);
    player.replace(&load("level_half", &half));
    assert_eq!(player.force(), 64);
    player.replace(&load("level_back", PATCHED));
    assert_eq!(player.force(), 127);
}

#[test]
fn what_was_set_last_has_the_last_word() {
    let first = PATCHED.replace("level", "wheel");
    let both = format!("{first}{}", PATCHED.replace("synth", "drums"));
    let mut player = Player::new(&load("wheel", &both));
    // From 0.5 at startup.
    for _ in 0..3 {
        player.hears("desk", &cc(1, 5, 1));
    }
    player.hears("desk", &cc(1, 4, 0));
    let press = note(1, 60, 100);
    let sent = player.hears("keys", &press);
    assert_eq!(sent[0], ("synth".into(), note(1, 60, 101)));
    player.hears("keys", &note(1, 60, 0));
    player.replace(&load("wheel_again", &both));
    assert_eq!(player.hears("keys", &press), sent);
    // One click more, and not one from the start.
    player.hears("desk", &cc(1, 5, 1));
    let sent = player.hears("keys", &press);
    assert_eq!(sent[0], ("synth".into(), note(1, 60, 114)));
}

#[test]
fn a_toggle_keeps_its_state() {
    let setup = PATCHED
        .replace("level", "two")
        .replace("\"force\"", "\"force_on\"");
    let mut player = Player::new(&load("toggle", &setup));
    player.hears("desk", &cc(1, 2, 127));
    player.hears("desk", &cc(1, 2, 0));
    assert_eq!(player.force(), 127);
    player.replace(&load("toggle_half", &format!("# half\n{setup}")));
    assert_eq!(player.force(), 64);
    player.hears("desk", &cc(1, 2, 127));
    // Off: the lowest velocity of a note.
    assert_eq!(player.force(), 1);
}

#[test]
fn a_parameter_that_nobody_moved_takes_its_new_value() {
    let setup = |force: &str| format!("{PATCHED}params = {{ force = {force} }}\n");
    let mut player = Player::new(&load("param", &setup("0.5")));
    assert_eq!(player.force(), 64);
    player.replace(&load("param_2", &setup("1.0")));
    assert_eq!(player.force(), 127);
}

#[test]
fn the_scene_is_kept_by_its_name() {
    let scenes = |names: &[&str]| {
        let mut setup = format!("start = \"{}\"\n", names[0]);
        for name in names {
            setup += &format!("[[scenes.{name}.routes]]\nfrom = \"keys\"\nto = \"synth\"\n");
            setup += &format!("[[scenes.{name}.send]]\nto = \"synth\"\nchannel = 1\n");
            setup += &format!("cc = {{ 7 = {} }}\n", names.len());
        }
        setup.replace(&format!("7 = {}", names.len()), "7 = 1.0")
    };
    let mut player = Player::new(&load("scenes", &scenes(&["a", "b"])));
    player.act(|router, send| router.select_scene(1, send));
    player.take();
    player.replace(&load("scenes_more", &scenes(&["x", "a", "b"])));
    assert_eq!(player.router.scene(), Some(2));
    // Gone: the first one.
    player.replace(&load("scenes_less", &scenes(&["x", "a"])));
    assert_eq!(player.router.scene(), Some(0));
    player.replace(&load("scenes_none", PATCHED));
    assert_eq!(player.router.scene(), None);
    player.replace(&load("scenes_back", &scenes(&["a", "b"])));
    assert_eq!(player.router.scene(), Some(0));
}

#[test]
fn only_the_new_settings_are_sent() {
    let setup = |bank: u8, volume: &str| {
        format!(
            "[[send]]\nto = \"synth\"\nchannel = 1\nbank = [0, {bank}]\nprogram = 4\ncc = {{ 7 = {volume}, 10 = 0.0 }}\n{ROUTE}"
        )
    };
    let mut player = Player::new(&load("settings", &setup(1, "0.5")));
    let synth = player.router.output("synth").unwrap();
    player.act(|router, send| router.connected(synth, send));
    player.take();
    // After what releases the notes of this channel.
    let mut replace = |config| {
        let mut sent = player.replace(&config);
        assert_eq!(sent[..2], to("synth", &[cc(1, 64, 0), cc(1, 123, 0)]));
        sent.split_off(2)
    };
    assert_eq!(replace(load("settings_same", &setup(1, "0.5"))), []);
    let sent = replace(load("settings_volume", &setup(1, "1.0")));
    assert_eq!(sent, to("synth", &[cc(1, 7, 127)]));
    // The whole program, or the synthesizer would not change.
    let sent = replace(load("settings_bank", &setup(2, "1.0")));
    let program = Message::ProgramChange {
        channel: 1,
        number: 4,
    };
    assert_eq!(sent, to("synth", &[cc(1, 0, 0), cc(1, 32, 2), program]));
}

#[test]
fn the_clock_goes_on() {
    let setup = |tempo: u8, outputs: &str| {
        format!("[clock]\ntempo = \"{tempo}bpm\"\nto = [{outputs}]\nplay = \"one\"\n{ROUTE}")
    };
    let tick = Message::RealTime(RealTime::Clock);
    let both = "\"synth\", \"drums\"";
    let mut player = Player::new(&load("clock", &setup(100, both)));
    player.hears("desk", &cc(1, 1, 127));
    // A tick every 25 ms.
    assert_eq!(player.waits(30).len(), 4);
    let next = load("clock_faster", &setup(200, "\"drums\""));
    let stop = Message::RealTime(RealTime::Stop);
    assert_eq!(player.replace(&next), to("synth", slice::from_ref(&stop)));
    // The next tick when it was planned, then one every 12.5 ms.
    assert_eq!(player.waits(19), []);
    assert_eq!(player.waits(1), to("drums", slice::from_ref(&tick)));
    assert_eq!(player.waits(13), to("drums", &[tick]));
    // It still plays: the button stops it.
    player.hears("desk", &cc(1, 1, 0));
    let sent = player.hears("desk", &cc(1, 1, 127));
    assert_eq!(sent, to("drums", slice::from_ref(&stop)));
    player.hears("desk", &cc(1, 1, 0));
    player.hears("desk", &cc(1, 1, 127));
    // Nothing could stop it any more.
    assert_eq!(
        player.replace(&load("clock_none", PATCHED)),
        to("drums", &[stop])
    );
}

#[test]
fn a_potentiometer_does_not_start_again() {
    let route = |number: u8| {
        format!(
            "[[routes]]\nfrom = \"pot\"\nuse = \"to_cc\"\nparams = {{ cc = {number}, channel = 1 }}\nto = \"synth\"\n"
        )
    };
    let mut player = Player::new(&load("pot", &route(20)));
    let turn = |player: &mut Player, raw| {
        let pot = player.router.input("pot").unwrap();
        player.act(|router, send| router.adc(pot, raw, send));
        player.take()
    };
    assert_eq!(turn(&mut player, 512), to("synth", &[cc(1, 20, 64)]));
    assert_eq!(player.replace(&load("pot_2", &route(21))).len(), 2);
    // Read again, for example because its chip has been opened again.
    assert_eq!(turn(&mut player, 513), []);
    assert_eq!(turn(&mut player, 1023), to("synth", &[cc(1, 21, 127)]));
}

#[test]
fn what_a_control_would_send_was_not_sent() {
    let route = |from: &str, number: u8| {
        format!(
            "[[routes]]\nfrom = \"{from}\"\nuse = \"to_cc\"\nparams = {{ cc = {number}, channel = 1 }}\nto = \"synth\"\n"
        )
    };
    let mut player = Player::new(&load("sent", &route("level", 20)));
    player.hears("desk", &cc(1, 4, 127));
    let both = route("level", 21) + &route("wheel", 21);
    player.replace(&load("sent_2", &both));
    // The encoder starts from 0, and not from where the knob is.
    let sent = player.hears("desk", &cc(1, 5, 1));
    assert_eq!(sent, to("synth", &[cc(1, 21, 13)]));
}

#[test]
fn a_switch_that_bounces_ends_where_it_is() {
    let setup = "[[routes]]\nfrom = \"button\"\nuse = \"to_note\"\nparams = { note = 60, channel = 1 }\nto = \"synth\"\n";
    let mut player = Player::new(&load("bounce", setup));
    let button = player.router.input("button").unwrap();
    player.now = Duration::from_millis(100);
    for closed in [true, false] {
        let now = player.now;
        player.act(|router, send| router.switch(button, closed, now, send));
    }
    assert_eq!(player.take().len(), 1);
    player.replace(&load("bounce_2", setup));
    // It opened while its changes were ignored: it can be pressed again.
    player.waits(100);
    player.waits(100);
    let now = player.now;
    player.act(|router, send| router.switch(button, true, now, send));
    assert_eq!(player.take().len(), 1);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 100, failure_persistence: None, ..ProptestConfig::default() })]

    /// With the same configuration, nobody can hear more than a panic.
    #[test]
    fn the_same_configuration_changes_nothing(
        before in prop::collection::vec(op(), 0..40),
        after in prop::collection::vec(op(), 0..40),
    ) {
        for (name, config) in examples() {
            let mut kept = Player::new(&config);
            let mut replaced = Player::new(&config);
            for op in &before {
                kept.play(*op);
                replaced.play(*op);
            }
            prop_assert_eq!(kept.take(), replaced.take());
            kept.act(|router, send| router.panic(send));
            prop_assert_eq!(kept.take(), replaced.replace(&config), "{}", name);
            for op in &after {
                kept.play(*op);
                replaced.play(*op);
                prop_assert_eq!(kept.router.scene(), replaced.router.scene());
                prop_assert_eq!(kept.take(), replaced.take(), "{}: {:?}", name, op);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 30, failure_persistence: None, ..ProptestConfig::default() })]

    /// Whatever the two configurations have in common.
    #[test]
    fn another_configuration_can_follow(
        before in prop::collection::vec(op(), 0..30),
        after in prop::collection::vec(op(), 0..30),
        rank in any::<prop::sample::Index>(),
    ) {
        let examples = examples();
        let (_, next) = &examples[rank.index(examples.len())];
        for (_, first) in &examples {
            let mut player = Player::new(first);
            before.iter().for_each(|op| player.play(*op));
            player.replace(next);
            after.iter().for_each(|op| player.play(*op));
            player.replace(first);
            after.iter().for_each(|op| player.play(*op));
        }
    }
}
