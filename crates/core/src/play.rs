//! Plays everything that a configuration listens to, to measure or to check
//! what it does. The same configuration is always played in the same way.

use std::fmt::Write;
use std::path::Path;
use std::time::Duration;

use crate::config::{self, Changes, Config, ConfigError, ControlMessage, Input};
use crate::midi::{Message, RealTime};
use crate::router::{PortId, Router};

/// The keys that each keyboard holds while the controls move.
const CHORD: [u8; 4] = [0, 4, 7, 11];
/// The lowest note of each chord, one after the other.
const ROOTS: [u8; 8] = [48, 53, 50, 55, 36, 60, 45, 72];
/// The time between two actions.
const STEP: Duration = Duration::from_millis(20);
/// At 125 beats per minute.
const TICK: Duration = Duration::from_millis(20);

/// Something that a person or a device does.
#[derive(Clone, Debug)]
pub enum Action {
    Midi(PortId, Message),
    /// A reading of a potentiometer.
    Adc(PortId, u16),
    /// Whether the switch is now closed.
    Switch(PortId, bool),
    /// The clicks of an encoder.
    Turn(PortId, i16),
}

impl Action {
    /// Gives it to `router`, as if it came at `now`.
    pub fn play(&self, router: &mut Router, now: Duration, send: impl FnMut(PortId, &Message)) {
        match *self {
            Self::Midi(input, ref message) => router.handle(input, message, send),
            Self::Adc(input, raw) => router.adc(input, raw, send),
            Self::Switch(input, closed) => router.switch(input, closed, now, send),
            Self::Turn(input, clicks) => router.turn(input, clicks, send),
        }
    }
}

/// Presses a chord on each keyboard, moves every control, releases the chords,
/// and so on without end.
#[derive(Debug)]
pub struct Player {
    keyboards: Vec<PortId>,
    controls: Vec<(PortId, Move)>,
    /// The input whose clock is followed.
    clock: Option<PortId>,
    next_tick: Duration,
    next_action: Duration,
    /// Places in the round.
    place: usize,
    round: usize,
    random: u32,
}

#[derive(Debug)]
enum Move {
    Message(u8, ControlMessage),
    Adc,
    Switch,
    Turn,
}

impl Player {
    /// `router` must come from `config`.
    #[must_use]
    pub fn new(config: &Config, router: &Router) -> Self {
        let mut keyboards = Vec::new();
        let mut controls = Vec::new();
        for (name, input) in &config.hardware.inputs {
            let device = match input {
                Input::Control { source, .. } => source,
                _ => name,
            };
            let Some(id) = router.input(device) else {
                continue;
            };
            controls.push((
                id,
                match *input {
                    Input::Midi { .. } | Input::Din { .. } => {
                        keyboards.push(id);
                        continue;
                    }
                    Input::Control {
                        channel, message, ..
                    } => Move::Message(channel, message),
                    Input::Adc { .. } => Move::Adc,
                    Input::Switch { .. } => Move::Switch,
                    Input::Encoder { .. } => Move::Turn,
                },
            ));
        }
        let clock = config.setup.clock.as_ref();
        let clock = clock.and_then(|clock| router.input(clock.from.as_ref()?));
        Self {
            keyboards,
            controls,
            clock,
            next_tick: Duration::ZERO,
            next_action: STEP,
            place: 0,
            round: 0,
            random: 1,
        }
    }

    /// The next action, and when it comes. `None` if there is nothing to play.
    pub fn play(&mut self) -> Option<(Duration, Action)> {
        if let Some(clock) = self.clock
            && self.next_tick <= self.next_action
        {
            let now = self.next_tick;
            self.next_tick += TICK;
            let message = if now.is_zero() {
                RealTime::Start
            } else {
                RealTime::Clock
            };
            return Some((now, Action::Midi(clock, Message::RealTime(message))));
        }
        let keys = self.keyboards.len() * CHORD.len();
        if keys + self.controls.len() == 0 {
            return None;
        }
        if self.place == 2 * keys + self.controls.len() {
            self.place = 0;
            self.round += 1;
        }
        let place = self.place;
        self.place += 1;
        let key = |place: usize| {
            let note = ROOTS[self.round % ROOTS.len()] + CHORD[place % CHORD.len()];
            (self.keyboards[place / CHORD.len()], note)
        };
        let action = if place < keys {
            let (input, note) = key(place);
            let (channel, velocity) = (1, 100);
            let message = Message::NoteOn {
                channel,
                note,
                velocity,
            };
            Action::Midi(input, message)
        } else if let Some(control) = self.controls.get(place - keys) {
            // Xorshift.
            self.random ^= self.random << 13;
            self.random ^= self.random >> 17;
            self.random ^= self.random << 5;
            control.1.action(control.0, self.random, self.round)
        } else {
            let (input, note) = key(place - keys - self.controls.len());
            let (channel, velocity) = (1, 0);
            let message = Message::NoteOff {
                channel,
                note,
                velocity,
            };
            Action::Midi(input, message)
        };
        let now = self.next_action;
        self.next_action += STEP;
        Some((now, action))
    }
}

impl Move {
    fn action(&self, input: PortId, random: u32, round: usize) -> Action {
        let [high, low, ..] = random.to_be_bytes();
        let value = high & 0x7F;
        let message = match *self {
            Self::Adc => return Action::Adc(input, u16::from_be_bytes([high & 3, low])),
            Self::Switch => return Action::Switch(input, round.is_multiple_of(2)),
            Self::Turn => return Action::Turn(input, if value < 64 { 1 } else { -1 }),
            Self::Message(channel, message) => match message {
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
                    number: value,
                },
                ControlMessage::Note { note, .. } if round.is_multiple_of(2) => Message::NoteOn {
                    channel,
                    note,
                    velocity: value.max(1),
                },
                ControlMessage::Note { note, .. } => Message::NoteOff {
                    channel,
                    note,
                    velocity: 0,
                },
            },
        };
        Action::Midi(input, message)
    }
}

/// How the routes of [`large`] share the inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sources {
    /// One route in five plays the keyboard, and the others have a knob each.
    Mixed,
    /// All of them play the same keyboard.
    Keyboard,
}

/// A configuration with many routes in each of its scenes, which has a button
/// each.
///
/// # Errors
/// If a scene would have more than 100 routes, or if there are more than 100
/// scenes.
pub fn large(scenes: usize, routes: usize, sources: Sources) -> Result<Config, Vec<ConfigError>> {
    let mut hardware = HARDWARE.to_owned();
    let mut setup = "start = \"s0\"\n[controls]\nscene = {".to_owned();
    for scene in 0..scenes {
        control(&mut hardware, &format!("button{scene}"), 2, scene, "on_off");
        let comma = if scene == 0 { "" } else { "," };
        let _ = write!(setup, "{comma} s{scene} = \"button{scene}\"");
    }
    setup.push_str(" }\n");
    for route in 0..routes {
        control(&mut hardware, &format!("knob{route}"), 3, route, "unipolar");
    }
    for scene in 0..scenes {
        for route in 0..routes {
            let channel = (scene + route) % 16 + 1;
            let _ = write!(setup, "[[scenes.s{scene}.routes]]\nto = \"synth\"\n");
            let _ = if sources == Sources::Keyboard || route % 5 == 0 {
                write!(
                    setup,
                    "from = \"keys\"\nuse = \"part\"\nparams = {{ channel = {channel} }}\n"
                )
            } else {
                write!(
                    setup,
                    "from = \"knob{route}\"\nuse = \"to_cc\"\nparams = {{ cc = {route}, channel = {channel} }}\n"
                )
            };
        }
    }
    load(hardware, setup, Some(("part", PART)))
}

const HARDWARE: &str = "\
[inputs.keys]
type = \"midi\"
device = \"keys\"
[outputs.synth]
type = \"midi\"
device = \"synth\"
";

const PART: &str = "\
[inputs]
in = \"midi\"
[outputs]
out = \"midi\"
[params]
channel = { type = \"channel\", default = 1 }
[[flows]]
from = \"in\"
through = [
  { node = \"filter\", type = \"note\" },
  { node = \"transpose\", semitones = 12 },
  { node = \"set_channel\", channel = \"$channel\" },
]
to = \"out\"
";

fn control(hardware: &mut String, name: &str, channel: u8, cc: usize, kind: &str) {
    let _ = write!(
        hardware,
        "[inputs.{name}]\ntype = \"cc\"\nsource = \"keys\"\nchannel = {channel}\ncc = {cc}\nas = \"{kind}\"\n"
    );
}

fn load(
    hardware: String,
    setup: String,
    patch: Option<(&str, &str)>,
) -> Result<Config, Vec<ConfigError>> {
    let mut files = Changes::from([
        ("hardware.toml".into(), Some(hardware)),
        ("setup.toml".into(), Some(setup)),
    ]);
    files.extend(patch.map(|(name, text)| (format!("patches/{name}.toml"), Some(text.into()))));
    // Nothing is read from this folder.
    config::load_changed(Path::new("built-in"), &files)
}

/// A node, in a configuration with one route.
#[derive(Clone, Debug)]
pub struct Sample {
    pub name: &'static str,
    pub config: Config,
    /// Whether it reads notes. Otherwise, it reads the only control.
    pub reads_notes: bool,
}

/// One for each node, in the order of their names.
///
/// # Errors
/// If one of them is not valid.
pub fn nodes() -> Result<Vec<Sample>, Vec<ConfigError>> {
    let nodes = NODES.iter().map(|(name, input, through)| {
        let mut hardware = HARDWARE.to_owned();
        let reads_notes = *input == "midi";
        if !reads_notes {
            control(&mut hardware, "knob", 3, 20, input);
        }
        let from = if reads_notes { "keys" } else { "knob" };
        let kind = match *input {
            "selector" => "{ type = \"selector\", positions = 128 }".into(),
            input => format!("\"{input}\""),
        };
        let patch = if *name == "to_duration" {
            DURATION.replace("NODE", through)
        } else {
            FLOW.replace("NODE", through).replace("TYPE", &kind)
        };
        Ok(Sample {
            name,
            config: load(
                hardware,
                ROUTE.replace("FROM", from),
                Some(("node", &patch)),
            )?,
            reads_notes,
        })
    });
    nodes.collect()
}

const ROUTE: &str = "\
[clock]
tempo = \"120bpm\"
[[routes]]
use = \"node\"
inputs = { in = \"FROM\", keys = \"keys\" }
outputs = { out = \"synth\" }
";

const FLOW: &str = "\
[inputs]
in = TYPE
keys = { type = \"midi\", optional = true }
[outputs]
out = \"midi\"
[[flows]]
from = \"in\"
through = [NODE]
to = \"out\"
";

/// A duration can only set a parameter.
const DURATION: &str = "\
[inputs]
in = \"unipolar\"
keys = \"midi\"
[outputs]
out = \"midi\"
[params]
time = { type = \"duration\", default = \"1s\" }
[[flows]]
from = \"in\"
through = [NODE]
to = \"$time\"
[[flows]]
from = \"keys\"
through = [{ node = \"delay\", time = \"$time\" }]
to = \"out\"
";

/// The name of each node, the type of what it receives here, and the nodes that
/// make a complete flow with it.
const NODES: [(&str, &str, &str); 38] = [
    (
        "abs",
        "bipolar",
        r#"{ node = "abs" }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "arpeggiator",
        "midi",
        r#"{ node = "arpeggiator", step = "1/16" }"#,
    ),
    (
        "avg",
        "unipolar",
        r#"{ node = "avg", with = 0.5 }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "chord",
        "midi",
        r#"{ node = "chord", intervals = [0, 4, 7] }"#,
    ),
    (
        "curve",
        "unipolar",
        r#"{ node = "curve", in = [0, 0.5, 1], out = [0, 0.2, 1] }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    ("delay", "midi", r#"{ node = "delay", time = "50ms" }"#),
    (
        "diff",
        "unipolar",
        r#"{ node = "diff", with = 0.5 }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "envelope",
        "midi",
        r#"{ node = "envelope", attack = "10ms", decay = "150ms", sustain = 0.4, release = "100ms" }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    ("filter", "midi", r#"{ node = "filter", type = "note" }"#),
    (
        "from_aftertouch",
        "midi",
        r#"{ node = "from_aftertouch" }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "from_cc",
        "midi",
        r#"{ node = "from_cc", cc = 1 }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "from_note",
        "midi",
        r#"{ node = "from_note" }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "from_pitchbend",
        "midi",
        r#"{ node = "from_pitchbend" }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "from_velocity",
        "midi",
        r#"{ node = "from_velocity" }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "invert",
        "unipolar",
        r#"{ node = "invert" }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "lfo",
        "midi",
        r#"{ node = "lfo", period = "1/2" }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "map",
        "on_off",
        r#"{ node = "map", in = [false, true], out = [0.2, 1], as = "unipolar" }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "max",
        "unipolar",
        r#"{ node = "max", with = 0.5 }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "min",
        "unipolar",
        r#"{ node = "min", with = 0.5 }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "mul",
        "unipolar",
        r#"{ node = "mul", with = 0.5 }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "range",
        "unipolar",
        r#"{ node = "range", out = [0.2, 0.8] }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "scale",
        "midi",
        r#"{ node = "scale", root = 60, intervals = [0, 2, 4, 5, 7, 9, 11] }"#,
    ),
    (
        "set_channel",
        "midi",
        r#"{ node = "set_channel", channel = 2 }"#,
    ),
    (
        "smooth",
        "unipolar",
        r#"{ node = "smooth", time = "50ms" }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    ("split", "midi", r#"{ node = "split", below = 60 }"#),
    (
        "steps",
        "unipolar",
        r#"{ node = "steps", count = 8 }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "sum",
        "unipolar",
        r#"{ node = "sum", with = 0.5 }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "to_aftertouch",
        "unipolar",
        r#"{ node = "to_aftertouch", channel = 1 }"#,
    ),
    (
        "to_cc",
        "unipolar",
        r#"{ node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "to_duration",
        "unipolar",
        r#"{ node = "to_duration", out = ["10ms", "2s"] }"#,
    ),
    (
        "to_note",
        "on_off",
        r#"{ node = "to_note", note = 36, channel = 10, velocity = 0.8 }"#,
    ),
    (
        "to_on_off",
        "unipolar",
        r#"{ node = "to_on_off" }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
    (
        "to_pitchbend",
        "bipolar",
        r#"{ node = "to_pitchbend", channel = 1 }"#,
    ),
    (
        "to_program",
        "selector",
        r#"{ node = "to_program", channel = 1 }"#,
    ),
    (
        "to_selector",
        "unipolar",
        r#"{ node = "to_selector", positions = 8 }, { node = "to_program", channel = 1 }"#,
    ),
    (
        "transpose",
        "midi",
        r#"{ node = "transpose", semitones = 12 }"#,
    ),
    (
        "velocity",
        "midi",
        r#"{ node = "velocity", out = [0.2, 0.8] }"#,
    ),
    (
        "zones",
        "unipolar",
        r#"{ node = "zones", at = [0.4], out = [false, true] }, { node = "to_cc", cc = 74, channel = 1 }"#,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// How many messages it sends in a while.
    fn sent(config: &Config) -> usize {
        let mut router = Router::new(config);
        let mut player = Player::new(config, &router);
        let mut count = 0;
        for _ in 0..2000 {
            let (now, action) = player.play().unwrap();
            router.poll(now, |_, _| count += 1);
            action.play(&mut router, now, |_, _| count += 1);
        }
        count
    }

    #[test]
    fn every_node_is_played() {
        let nodes = nodes().unwrap();
        let names: Vec<&str> = nodes.iter().map(|node| node.name).collect();
        assert_eq!(names, config::node_names());
        for node in nodes {
            assert!(sent(&node.config) > 50, "{}", node.name);
        }
    }

    #[test]
    fn the_clock_goes_on_while_the_rest_is_played() {
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/21-rhythms");
        let config = config::load(&example).unwrap();
        let mut player = Player::new(&config, &Router::new(&config));
        let mut last = Duration::ZERO;
        let mut ticks = 0;
        for _ in 0..100 {
            let (now, action) = player.play().unwrap();
            assert!(now >= last);
            last = now;
            ticks += usize::from(matches!(action, Action::Midi(_, Message::RealTime(_))));
        }
        // One at the start, then one before each action.
        assert_eq!(ticks, 51);
    }

    #[test]
    fn a_large_configuration_plays_all_its_scenes() {
        for sources in [Sources::Mixed, Sources::Keyboard] {
            let config = large(10, 50, sources).unwrap();
            assert_eq!(config.setup.flows.len(), 500);
            let mut router = Router::new(&config);
            let mut player = Player::new(&config, &router);
            let mut scenes = [false; 10];
            let mut sent = 0;
            for _ in 0..2000 {
                let (now, action) = player.play().unwrap();
                action.play(&mut router, now, |_, _| sent += 1);
                scenes[router.scene().unwrap()] = true;
            }
            assert!(sent > 1000, "{sources:?}: {sent}");
            assert!(scenes.iter().all(|seen| *seen));
        }
    }

    /// How many flows and held notes an action looks at, on average.
    fn cost(scenes: usize, routes: usize, sources: Sources) -> usize {
        let config = large(scenes, routes, sources).unwrap();
        let mut router = Router::new(&config);
        let mut player = Player::new(&config, &router);
        // The same scene all along, and the same notes in every case.
        player.controls.clear();
        crate::cost::take();
        for _ in 0..800 {
            let (now, action) = player.play().unwrap();
            action.play(&mut router, now, |_, _| ());
        }
        crate::cost::take() / 800
    }

    #[test]
    fn the_cost_follows_the_number_of_routes() {
        for sources in [Sources::Mixed, Sources::Keyboard] {
            let [few, many] = [25, 100].map(|routes| cost(1, routes, sources));
            assert!(
                few > 5 && many < few * 5,
                "{sources:?}: {few}, then {many} with 4 times as many routes"
            );
        }
    }

    #[test]
    fn the_other_scenes_cost_nothing() {
        for sources in [Sources::Mixed, Sources::Keyboard] {
            assert_eq!(cost(10, 50, sources), cost(1, 50, sources), "{sources:?}");
        }
    }
}
