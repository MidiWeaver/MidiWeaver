//! Sends what comes from each input along the flows of the setup, and keeps
//! track of the notes that are held down.
//!
//! Time is given by the caller, as a duration since any fixed origin:
//! [`Router::poll`] moves it forward, and events happen at the last one given.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;
use std::time::Duration;

use crate::agenda::{Agenda, Entry, Held, Place};
use crate::arpeggiator::{Arpeggiator, NOTES, Note};
use crate::config::{
    self, Config, Control, ControlMessage, Hardware, Input, MessageType, Node, Operation, Reads,
    Recall, Relative, Setting, Slot, last_position,
};
use crate::midi::{Message, RealTime};
use crate::motion::Motion;
use crate::node::{self, Signal};
use crate::notes::{SUSTAIN, Source, Spring, Tracker};
use crate::switch::Switch;
use crate::tempo::Tempo;
use crate::value::{TypeSet, Value, ValueType};

mod cause;
mod gauges;
mod readers;
mod reload;

pub use cause::{Cause, Causes};
use gauges::Gauge;
use readers::Readers;
use reload::Positions;

/// Position of an input or output name in alphabetical order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PortId(usize);

impl PortId {
    pub(crate) const fn new(index: usize) -> Self {
        Self(index)
    }

    /// Position of the name in alphabetical order, among inputs or outputs.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0
    }
}

const ADC_MAX: u16 = 1023;
/// Numbers that are closer than this only differ by rounding.
const SAME: f64 = 1e-9;

#[derive(Debug)]
pub struct Router {
    inputs: Vec<(String, Kind)>,
    outputs: Vec<String>,
    /// The names of the scenes.
    scenes: Vec<String>,
    /// The switch that triggers panic.
    panic: Option<Origin>,
    stage: Option<Stage>,
    flows: Flows,
    /// Where the controls are, for [`Self::replace`].
    positions: Positions,
    gauges: Vec<Gauge>,
}

/// The switch that locks the web interface.
#[derive(Debug)]
struct Stage {
    origin: Origin,
    is_on: bool,
}

impl Stage {
    fn follow(&mut self, input: PortId, event: Event<'_>) {
        if self.origin.device == input
            && let Some(Signal::OnOff(on)) = self.origin.signal(event)
        {
            self.is_on = on;
        }
    }
}

#[derive(Debug)]
enum Kind {
    Midi,
    /// Its value comes with the messages of a MIDI input.
    Control,
    Adc {
        deadband: u16,
        /// Whether it has been read since the start.
        read: bool,
    },
    Switch(Switch),
    Encoder,
}

#[derive(Debug)]
struct Flows {
    selectors: Vec<Selector>,
    /// The active scene.
    scene: Option<usize>,
    /// The flows that send only keep up with the controls, as if no scene were
    /// active.
    silent: bool,
    triggers: Vec<Trigger>,
    /// Those that send, after those that go to a `midi` signal.
    list: Vec<Flow>,
    /// Which ones of `list` each event concerns.
    readers: Readers,
    /// The flows that set a value. They run before those of `list`.
    setters: Vec<Flow>,
    variables: Variables,
    /// The selectors and variables that the event being handled changes.
    changed: Vec<(PortId, Event<'static>)>,
    settings: Vec<Settings>,
    /// How many outputs there are. The ids that follow are those of `relays`.
    outputs: usize,
    relays: Vec<Relay>,
    /// What `relays` have to pass on.
    passing: Vec<(PortId, Message)>,
    tracker: Tracker,
    agenda: Agenda,
    arpeggiators: Vec<Arpeggiator>,
    /// What an arpeggiator plays, made again at each step.
    notes: Vec<Note>,
    motions: Vec<Motion>,
    /// Those of `setters`. They move before the flows of `list` run.
    setter_motions: Vec<Motion>,
    tempo: Tempo,
    tempo_control: Option<TempoControl>,
    /// The button that starts and stops the clock.
    play: Option<Origin>,
    /// The outputs that have received the message being handled, if it has no
    /// channel.
    served: Vec<PortId>,
    /// Since the last call of [`Router::take_waiting`].
    waiting: Vec<Waiting>,
    causes: Causes,
}

/// A control with `pickup` that has just begun to wait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub input: PortId,
    /// The CC that it has to reach.
    pub target: Message,
    /// The value that it would send now.
    pub value: u8,
}

/// Room for the messages that the signals pass on at once.
const PASSING: usize = 1024;

/// What an output receives when a scene starts, or when it is connected.
#[derive(Debug)]
struct Settings {
    /// `None` for those that do not depend on the scene.
    scene: Option<usize>,
    to: PortId,
    messages: Vec<Message>,
}

/// A `midi` signal: an output for the flows that go to it, and a device for those
/// that read it.
#[derive(Debug)]
struct Relay {
    /// The id of this device.
    port: PortId,
    /// It passes nothing on for now: those that read it already know.
    muted: bool,
}

/// The parameters and signals that flows set.
#[derive(Debug)]
struct Variables {
    /// The id of the first one. They come after those of the selectors.
    first: usize,
    list: Vec<Variable>,
}

#[derive(Debug)]
struct Variable {
    /// Its name in its patch.
    name: String,
    /// Before a flow gives a value to a signal, only its type counts.
    value: Value,
    /// Always the case of a parameter.
    known: bool,
    is_signal: bool,
    /// Whether it is a signal that comes from an envelope or an LFO.
    moves: bool,
    /// The flow of `setters` that moved it last.
    mover: Option<usize>,
}

impl Variable {
    const fn new(variable: config::Variable, name: String) -> Self {
        let (value, is_signal) = match variable {
            config::Variable::Param(value) => (value, false),
            config::Variable::Signal(value) => (value, true),
            // It never has any.
            config::Variable::Midi => (Value::OnOff(false), true),
        };
        Self {
            name,
            value,
            known: !is_signal,
            is_signal,
            moves: false,
            mover: None,
        }
    }

    /// Takes what a flow gives. Returns whether it is new.
    fn take(&mut self, signal: &Signal<'_>) -> bool {
        let last = self.value;
        self.value = self.read(signal);
        !std::mem::replace(&mut self.known, true) || self.value != last
    }

    /// What this value would become.
    fn read(&self, signal: &Signal<'_>) -> Value {
        let value = converted(signal, self.value);
        // A signal is like the result of a calculation: only MIDI limits it.
        if self.is_signal {
            value
        } else {
            limited(value)
        }
    }
}

/// What an event changes in a flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Change {
    Nothing,
    Settings,
    /// An input that the flow combines, with a setting or not.
    Input,
}

/// Buttons that act together as a selector.
#[derive(Debug)]
struct Selector {
    name: String,
    /// Comes after those of the inputs. Flows and settings read it as a device.
    id: PortId,
    /// With the position that each selects.
    buttons: Vec<(Origin, u8)>,
    /// The position that the event being handled selects.
    pressed: Option<u8>,
}

/// A control that sets the tempo.
#[derive(Debug)]
struct TempoControl {
    origin: Origin,
    /// The durations of a beat at both ends of its travel.
    out: [Duration; 2],
}

impl TempoControl {
    /// The duration of a beat: a whole number of beats per minute.
    fn beat(&self, position: f64) -> Duration {
        let [first, last] = self.out;
        let tempo = 60.0 / node::between(self.out, position).as_secs_f64();
        Duration::from_secs_f64(60.0 / tempo.round()).clamp(first.min(last), first.max(last))
    }
}

/// A control that changes the scene.
#[derive(Debug)]
struct Trigger {
    origin: Origin,
    /// The scene of each position of a selector, or the only one of a button.
    scenes: Vec<usize>,
}

#[derive(Debug)]
struct Flow {
    /// `None` when it is always active.
    scene: Option<usize>,
    origin: Origin,
    /// With the current value of the live settings.
    through: Vec<Node>,
    /// How many of them come before the value that `from_` nodes make of a
    /// message. 0 if there is none.
    head: usize,
    live: Vec<Live>,
    /// An output, or for a setter the id of its variable.
    to: PortId,
    /// Values sent with the potentiometer at both ends, exempt from the
    /// deadband.
    ends: [Option<i16>; 2],
    /// Raw reading and value of the last message sent for a potentiometer or a pitch
    /// bend, or that would have been sent if the scene were active.
    last: Option<(u16, i16)>,
    /// For a flow that combines several inputs, that reads a number from a
    /// signal, or that sets a variable.
    combined: Option<Combined>,
    /// The last of its nodes that something has changed since it ran.
    changed: usize,
    pressed: Pressed,
    /// Only for a control with `pickup` that is not combined with others.
    pickup: Option<Pickup>,
    /// The position of its `arpeggiator` in [`Flows::arpeggiators`].
    arpeggiator: Option<usize>,
    /// The position of the motion that it ends with in [`Flows::motions`].
    /// Such a flow sends nothing itself.
    motion: Option<usize>,
}

/// Holds back a control until it reaches the value that the output has.
#[derive(Debug)]
struct Pickup {
    /// The control as it is named in the configuration.
    input: PortId,
    /// The lowest and highest values that it can give.
    limits: [u8; 2],
    /// The last value that it gave, sent or not.
    last: Option<u8>,
    /// The value that it waits for, once this has been reported.
    waiting: Option<u8>,
}

impl Pickup {
    /// Whether `value` can be sent when the output has `target`.
    fn reaches(&mut self, value: u8, target: Option<u8>) -> bool {
        let last = self.last.replace(value).unwrap_or(value);
        let [lowest, highest] = self.limits;
        // Nothing to reach, or passed since the last movement. This is also
        // the case of a control that already has the hand.
        target.is_none_or(|target| {
            (last.min(value)..=last.max(value)).contains(&target)
            // As near as it can go.
            || (target > highest && value >= highest)
            || (target < lowest && value <= lowest)
        })
    }
}

/// The settings that each key was pressed with. Its polyphonic pressure and its
/// release take them again, to reach the note that it plays.
#[derive(Debug, Default)]
struct Pressed {
    /// The live settings that decide the note, the zone or the channel, as
    /// positions in `live`.
    live: Vec<usize>,
    /// For each key of each channel, the value of these settings.
    values: Vec<Option<i16>>,
}

/// A flow that combines several inputs runs again when any of them moves.
#[derive(Debug, Default)]
struct Combined {
    /// The last value from the input of the flow.
    first: Option<Value>,
    /// The last message sent, or that would have been sent if the scene were
    /// active.
    last: Option<Message>,
}

/// A setting that follows a control.
#[derive(Debug)]
struct Live {
    origin: Origin,
    /// Position of the node in the flow.
    node: usize,
    slot: Slot,
    /// For a selector, what each position gives.
    options: Option<Vec<Setting>>,
}

/// An input as a flow or a live setting reads it.
#[derive(Clone, Debug)]
struct Origin {
    /// The device, even when this is one of its controls.
    device: PortId,
    /// The channel and message of that control, and how to read it.
    control: Option<(u8, ControlMessage, Reads)>,
    /// How many positions there are, for a selector.
    positions: Option<u8>,
    /// Last state of an on/off control or position of a selector.
    state: Option<u8>,
    /// Last reading of a potentiometer that is combined with other inputs.
    raw: Option<u16>,
    encoder: Option<Encoder>,
    /// The nodes of the control, between what it reads and what it gives.
    chain: Vec<Node>,
    /// Whether they give the position of a selector.
    chooses: bool,
    /// Last on/off state or position that they gave.
    given: Option<u8>,
    /// For a control that changes its state at each press: this state. Like the
    /// position of an encoder, it belongs to what the control changes.
    toggle: Option<bool>,
    /// Whether an encoder has been turned, or a toggle pressed.
    moved: bool,
    /// For all the messages of a device: the exclusive controls, with their
    /// channel, whose messages are left out.
    left_out: Vec<(u8, ControlMessage)>,
}

/// An encoder has no position of its own: this one belongs to what it moves.
/// That of a selector is the state of its [`Origin`].
#[derive(Clone, Debug)]
struct Encoder {
    /// `None` if it is wired to the Pi.
    relative: Option<Relative>,
    /// How many clicks go from one end to the other.
    steps: u16,
    bipolar: bool,
    /// 0 to 1, or -1 to 1 if it is bipolar.
    value: f64,
}

impl Encoder {
    fn turn(&mut self, clicks: i16) {
        let lowest = if self.bipolar { -1.0 } else { 0.0 };
        let step = (1.0 - lowest) / f64::from(self.steps);
        let new = (self.value + f64::from(clicks) * step).clamp(lowest, 1.0);
        // One click never misses the centre, whatever the value it starts from.
        let crosses = clicks.abs() == 1 && self.value * new < 0.0;
        self.value = if crosses { 0.0 } else { new };
    }
}

/// What an input receives.
#[derive(Clone, Copy, Debug)]
enum Event<'a> {
    Midi(&'a Message),
    /// The last message of a control before [`Router::replace`]: where it is,
    /// and not a press. The rest of its device does not see it.
    Known(&'a Message),
    /// A potentiometer reading.
    Raw {
        raw: u16,
        deadband: u16,
        /// The first one: the potentiometer was there before, so that what it
        /// gives is not a press.
        first: bool,
    },
    Switch(bool),
    /// The state of a switch at startup.
    Initial(bool),
    /// The clicks of an encoder wired to the Pi.
    Turn(i16),
    /// A button of a [`Selector`] was pressed, or a flow set a parameter.
    Set(Value),
}

impl Event<'_> {
    const fn is_first(self) -> bool {
        matches!(self, Self::Raw { first: true, .. } | Self::Known(_))
    }
}

/// The messages of `device` that only their control receives.
fn exclusive_controls(inputs: &BTreeMap<String, Input>, device: &str) -> Vec<(u8, ControlMessage)> {
    let controls = inputs.values().filter_map(|input| match input {
        Input::Control {
            source,
            channel,
            message,
            exclusive: true,
            ..
        } if source == device => Some((*channel, *message)),
        _ => None,
    });
    controls.collect()
}

impl Router {
    #[must_use]
    pub fn new(config: &Config) -> Self {
        let inputs: Vec<(String, Kind)> = config
            .hardware
            .inputs
            .iter()
            .map(|(name, input)| {
                let kind = match input {
                    Input::Midi { .. } | Input::Din { .. } => Kind::Midi,
                    Input::Control { .. } => Kind::Control,
                    Input::Adc { deadband, .. } => Kind::Adc {
                        deadband: *deadband,
                        read: false,
                    },
                    Input::Encoder { .. } => Kind::Encoder,
                    Input::Switch { debounce_ms, .. } => {
                        Kind::Switch(Switch::new(Duration::from_millis((*debounce_ms).into())))
                    }
                };
                (name.clone(), kind)
            })
            .collect();
        let outputs: Vec<String> = config.hardware.outputs.keys().cloned().collect();
        let input_id = |name: &str| inputs.iter().position(|(n, _)| n == name).map(PortId);

        let groups = &config.setup.selectors;
        // A valid configuration only names known ports.
        let find_origin = |name: &str, positions| {
            if let Some(group) = groups.iter().position(|group| group.name == name) {
                return Some(Origin {
                    positions,
                    ..Origin::new(PortId(inputs.len() + group))
                });
            }
            let mut encoder = None;
            let (chain, positions, chooses) = chain(&config.hardware, name, positions);
            let toggle = match config.hardware.inputs.get(name) {
                Some(
                    Input::Control { toggle, .. }
                    | Input::Switch { toggle, .. }
                    | Input::Adc { toggle, .. },
                ) => *toggle,
                _ => false,
            };
            let toggle = toggle.then_some(false);
            let (device, control) = match config.hardware.inputs.get(name) {
                Some(Input::Control {
                    source,
                    channel,
                    message,
                    reads,
                    relative,
                    ..
                }) => {
                    encoder = relative.map(|relative| Encoder {
                        relative: Some(relative),
                        steps: relative.steps,
                        bipolar: *reads == Reads::Bipolar,
                        value: 0.0,
                    });
                    (source.as_str(), Some((*channel, *message, *reads)))
                }
                Some(Input::Encoder { reads, steps, .. }) => {
                    encoder = Some(Encoder {
                        relative: None,
                        steps: *steps,
                        bipolar: *reads == Reads::Bipolar,
                        value: 0.0,
                    });
                    (name, None)
                }
                _ => (name, None),
            };
            let left_out = if control.is_none() {
                exclusive_controls(&config.hardware.inputs, name)
            } else {
                Vec::new()
            };
            Some(Origin {
                control,
                positions,
                encoder,
                chain,
                chooses,
                toggle,
                left_out,
                ..Origin::new(input_id(device)?)
            })
        };

        // Where only the presses count, all of them do.
        let find_button = |name: &str| {
            let origin = find_origin(name, None)?;
            Some(Origin {
                toggle: None,
                ..origin
            })
        };

        let first_variable = inputs.len() + groups.len();
        let new_flow = |flow: &config::Flow, to: PortId| {
            let variable = |variable: usize, positions| Origin {
                positions,
                ..Origin::new(PortId(first_variable + variable))
            };
            let (from, origin) = match &flow.from {
                Some(Control::Input(from)) => {
                    (Some(from.as_str()), find_origin(from, flow.positions)?)
                }
                Some(Control::Variable(from)) => (None, variable(*from, flow.positions)),
                // No event comes from there.
                None => (None, Origin::new(PortId(usize::MAX))),
            };
            let live = flow.live.iter().filter_map(|live| {
                let positions = live.options.as_ref().map(Vec::len);
                let positions = positions.and_then(|n| n.try_into().ok());
                let mut origin = match &live.control {
                    Control::Input(name) => find_origin(name, positions)?,
                    Control::Variable(place) => variable(*place, positions),
                };
                origin.start(live.start);
                Some(Live {
                    origin,
                    node: live.node,
                    slot: live.slot,
                    options: live.options.clone(),
                })
            });
            // Its values are finer than most messages, as those of a calculation.
            let is_number = |place: usize| match config.setup.variables[place] {
                config::Variable::Param(value) | config::Variable::Signal(value) => {
                    matches!(value, Value::Number(_) | Value::Bipolar(_))
                }
                config::Variable::Midi => false,
            };
            let combined = flow.through.iter().any(Node::is_combined)
                // What reaches an `arpeggiator` is a key, and not a value.
                || matches!(flow.from, Some(Control::Variable(from)) if is_number(from))
                    && !flow.through.iter().any(|n| matches!(n, Node::Arpeggiator(_)));
            let mut flow = Flow {
                scene: flow.scene,
                origin,
                live: live.collect(),
                through: flow.through.clone(),
                head: head(&flow.through),
                to,
                ends: [None; 2],
                last: None,
                combined: combined.then(Combined::default),
                changed: 0,
                pressed: Pressed::default(),
                pickup: None,
                arpeggiator: None,
                motion: None,
            };
            if flow.combined.is_none()
                && let Some(Input::Adc { pickup: true, .. } | Input::Control { pickup: true, .. }) =
                    from.and_then(|from| config.hardware.inputs.get(from))
                && let Some(input) = from.and_then(input_id)
            {
                flow.pickup = Some(Pickup {
                    input,
                    limits: [0, 127],
                    last: None,
                    waiting: None,
                });
            }
            flow.reserve();
            flow.update_ends();
            Some(flow)
        };
        let list = config.setup.flows.iter().filter_map(|flow| {
            let to = outputs.iter().position(|n| *n == flow.to).map(PortId)?;
            new_flow(flow, to)
        });
        let list: Vec<Flow> = list.collect();
        let variables = &config.setup.variables;
        let is_midi = |variable: &usize| variables[*variable] == config::Variable::Midi;
        let relays: Vec<usize> = (0..variables.len()).filter(is_midi).collect();
        // First, so that what they give at an instant reaches the others in time.
        let feeders = config.setup.setters.iter().filter_map(|setter| {
            let relay = relays.iter().position(|place| *place == setter.variable)?;
            new_flow(&setter.flow, PortId(outputs.len() + relay))
        });
        let mut list: Vec<Flow> = feeders.chain(list).collect();
        let setters = config.setup.setters.iter();
        let setters = setters.filter(|setter| !is_midi(&setter.variable));
        let setters = setters.filter_map(|setter| {
            let mut flow = new_flow(&setter.flow, PortId(first_variable + setter.variable))?;
            flow.combined.get_or_insert_default();
            flow.pickup = None;
            Some(flow)
        });
        let mut setters: Vec<Flow> = setters.collect();
        // Their ids come after those of the variables.
        let first = first_variable + config.setup.variables.len();
        let setter_motions = motions(&mut setters, first, config.setup.start);
        let first = first + setter_motions.len();
        let motions = motions(&mut list, first, config.setup.start);
        let first = first + motions.len();
        // Last, because they keep the places of the flows.
        let arpeggiators = arpeggiators(&mut list, first);
        let triggers = config.setup.triggers.iter().filter_map(|trigger| {
            let positions = trigger.scenes.len().try_into().ok();
            let origin = find_origin(&trigger.control, positions)?;
            Some(Trigger {
                origin: Origin {
                    toggle: None,
                    ..origin
                },
                scenes: trigger.scenes.clone(),
            })
        });
        let triggers = triggers.collect();
        let selectors = groups.iter().enumerate().map(|(i, group)| {
            let buttons = group.buttons.iter();
            Selector {
                name: group.name.clone(),
                id: PortId(inputs.len() + i),
                buttons: buttons
                    .filter_map(|(name, position)| Some((find_button(name)?, *position)))
                    .collect(),
                pressed: None,
            }
        });
        let selectors = selectors.collect();
        let settings = config.setup.sends.iter().filter_map(|send| {
            Some(Settings {
                scene: send.scene,
                to: outputs.iter().position(|n| *n == send.to).map(PortId)?,
                messages: send.messages.clone(),
            })
        });
        let settings = settings.collect();
        let clock = config.setup.clock.as_ref();
        let source = clock.and_then(|clock| input_id(clock.from.as_deref()?));
        let clocked = outputs.iter().enumerate().filter_map(|(i, name)| {
            let to = &clock?.to;
            to.contains(name).then_some(PortId(i))
        });
        let tempo = Tempo::new(clock, source, clocked.collect());
        let play = clock.and_then(|clock| find_button(clock.play.as_deref()?));
        let tempo_control = clock.and_then(|clock| {
            let config::TempoControl { from, out } = clock.control.as_ref()?;
            let mut origin = find_origin(from, None)?;
            // Where an encoder is for the tempo at startup.
            let [first, last] = out.map(|beat| beat.as_secs_f64().ln());
            if last != first {
                let start = (clock.beat.as_secs_f64().ln() - first) / (last - first);
                origin.start(start.clamp(0.0, 1.0));
            }
            Some(TempoControl { origin, out: *out })
        });
        let panic = config.hardware.panic.as_deref().and_then(find_button);
        let stage = config.hardware.live.as_deref();
        let stage = stage.and_then(|name| find_origin(name, None));
        let stage = stage.map(|origin| Stage {
            origin,
            is_on: false,
        });
        let is_relay = |id: PortId| {
            let place = id.0.checked_sub(first_variable);
            place.is_some_and(|place| relays.contains(&place))
        };
        let readers = Readers::new(
            &list,
            |id| matches!(inputs.get(id.0), Some((_, Kind::Midi))) || is_relay(id),
            // They follow the setting `hold`.
            arpeggiators.iter().map(|arpeggiator| arpeggiator.flow),
        );
        let names = config.hardware.inputs.keys().enumerate();
        let controls = names.filter(|(place, _)| !matches!(inputs[*place].1, Kind::Midi));
        let controls =
            controls.filter_map(|(place, name)| Some((PortId(place), find_origin(name, None)?)));
        let buttons = (0..groups.len()).map(|group| PortId(inputs.len() + group));
        let watched: Vec<(PortId, Origin)> = controls
            .chain(buttons.map(|id| (id, Origin::new(id))))
            .collect();
        let mut router = Self {
            flows: Flows {
                readers,
                selectors,
                scene: config.setup.start,
                silent: false,
                triggers,
                // Each may change once for an event, and the variables again when
                // a motion stops in the middle.
                changed: Vec::with_capacity(groups.len() + 2 * setters.len() + 1),
                setters,
                variables: Variables {
                    first: first_variable,
                    list: config
                        .setup
                        .variables
                        .iter()
                        .enumerate()
                        .map(|(place, variable)| {
                            let mut setters = config.setup.setters.iter();
                            let setter = setters.find(|setter| setter.variable == place);
                            let name = setter.map(|setter| setter.flow.to.clone());
                            Variable::new(*variable, name.unwrap_or_default())
                        })
                        .collect(),
                },
                settings,
                outputs: outputs.len(),
                tracker: Tracker::new(outputs.len(), relays.len(), list.len()),
                passing: Vec::with_capacity(if relays.is_empty() { 0 } else { PASSING }),
                relays: relays
                    .into_iter()
                    .map(|place| Relay {
                        port: PortId(first_variable + place),
                        muted: false,
                    })
                    .collect(),
                agenda: Agenda::new(list.len()),
                notes: Vec::with_capacity(if arpeggiators.is_empty() { 0 } else { NOTES }),
                list,
                arpeggiators,
                motions,
                setter_motions,
                tempo,
                tempo_control,
                play,
                served: Vec::with_capacity(outputs.len() + variables.len()),
                waiting: Vec::with_capacity(config.setup.flows.len() + config.setup.setters.len()),
                causes: Causes::default(),
            },
            positions: Positions::new(config),
            gauges: Vec::new(),
            inputs,
            outputs,
            scenes: config.setup.scenes.clone(),
            panic,
            stage,
        };
        router.flows.start();
        router.flows.wake();
        let gauges = watched.into_iter();
        router.gauges = gauges
            .map(|(input, origin)| Gauge::new(input, origin, &router))
            .collect();
        router
    }

    #[must_use]
    pub fn input(&self, name: &str) -> Option<PortId> {
        self.inputs.iter().position(|(n, _)| n == name).map(PortId)
    }

    #[must_use]
    pub fn output(&self, name: &str) -> Option<PortId> {
        self.outputs.iter().position(|n| n == name).map(PortId)
    }

    /// How many inputs there are.
    #[must_use]
    pub const fn inputs(&self) -> usize {
        self.inputs.len()
    }

    #[must_use]
    pub fn input_name(&self, id: PortId) -> &str {
        &self.inputs[id.0].0
    }

    #[must_use]
    pub fn output_name(&self, id: PortId) -> &str {
        &self.outputs[id.0]
    }

    /// The active scene, as a position in [`crate::config::Setup::scenes`].
    #[must_use]
    pub const fn scene(&self) -> Option<usize> {
        self.flows.scene
    }

    /// Tells why each message goes out, while it is being sent.
    #[must_use]
    pub fn causes(&self) -> Causes {
        self.flows.causes.clone()
    }

    /// Selects a scene, a position in [`crate::config::Setup::scenes`], as a
    /// button that does nothing else would.
    pub fn select_scene(&mut self, scene: usize, mut send: impl FnMut(PortId, &Message)) {
        let send: &mut dyn FnMut(PortId, &Message) = &mut send;
        self.flows.waiting.clear();
        self.flows.changed.clear();
        self.flows.select(scene, send);
        self.flows.set_variables(0, None);
        self.flows.because(Cause::Scene(scene), |flows| {
            flows.relayed(send, |flows, send| flows.run(0, None, send));
        });
        self.flows.resume(send);
    }

    /// Runs a MIDI message through the flows of `input`, in order, and
    /// calls `send` for each message to put out.
    pub fn handle(
        &mut self,
        input: PortId,
        message: &Message,
        mut send: impl FnMut(PortId, &Message),
    ) {
        let as_note_off;
        let message = match *message {
            Message::NoteOn {
                channel,
                note,
                velocity: 0,
            } => {
                as_note_off = Message::NoteOff {
                    channel,
                    note,
                    velocity: 0,
                };
                &as_note_off
            }
            _ => message,
        };
        self.positions.receive(input, message);
        let now = self.flows.agenda.now;
        if is_clock(message) && self.flows.tempo.follow(input, message, now) {
            self.flows.send_clock(message, &mut send);
            if *message != Message::RealTime(RealTime::Clock) {
                let started = *message == Message::RealTime(RealTime::Start);
                self.flows.move_steps(started);
            }
        }
        self.dispatch(input, key(message), Event::Midi(message), &mut send);
    }

    fn dispatch(
        &mut self,
        input: PortId,
        key: (u8, u8),
        event: Event<'_>,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        self.flows.dispatch(input, key, event, send);
        self.positions.select(&self.flows.selectors);
    }

    /// A reading of a potentiometer, 0 to 1023.
    pub fn adc(&mut self, input: PortId, raw: u16, mut send: impl FnMut(PortId, &Message)) {
        let Some((_, Kind::Adc { deadband, read })) = self.inputs.get_mut(input.0) else {
            return;
        };
        let event = Event::Raw {
            raw: raw.min(ADC_MAX),
            deadband: *deadband,
            first: !std::mem::replace(read, true),
        };
        self.positions.read(input, raw.min(ADC_MAX));
        self.dispatch(input, (0, 0), event, &mut send);
    }

    /// Sends its settings to an output that has just been connected: those that
    /// do not depend on the scene, then those of the active one.
    pub fn connected(&mut self, output: PortId, mut send: impl FnMut(PortId, &Message)) {
        self.flows.tracker.forget_values(output);
        let scene = self.flows.scene;
        self.flows.because(Cause::Connected, |flows| {
            flows.send_settings(
                |settings| {
                    settings.to == output && (settings.scene.is_none() || settings.scene == scene)
                },
                &mut send,
            );
        });
    }

    /// The controls that have begun to wait during the last event, to report
    /// them.
    pub fn take_waiting(&mut self) -> impl Iterator<Item = Waiting> {
        self.flows.waiting.drain(..)
    }

    /// Whether notes have been ignored because too many events wait in `delay`
    /// nodes. Reported once, until there is room again.
    pub fn take_full(&mut self) -> bool {
        self.flows.agenda.take_full()
    }

    /// The tempo of the clock that is followed, or that a control sets, in beats
    /// per minute, to report it. Only when it has changed by 1 or more.
    pub fn take_tempo(&mut self) -> Option<f64> {
        self.flows.tempo.take_change()
    }

    /// The tempo in beats per minute. `None` without a clock.
    #[must_use]
    pub fn tempo(&self) -> Option<f64> {
        self.flows.tempo.now()
    }

    /// Whether the switch of `live` is on.
    #[must_use]
    pub fn is_on_stage(&self) -> bool {
        self.stage.as_ref().is_some_and(|stage| stage.is_on)
    }

    /// The state of a switch at startup: nothing is sent, but the settings that
    /// follow it take its state, and so do the calculations.
    pub fn init_switch(&mut self, input: PortId, closed: bool) {
        if let Some((_, Kind::Switch(switch))) = self.inputs.get_mut(input.0) {
            switch.reset(closed);
            let state = Event::Initial(closed);
            if let Some(panic) = self.panic.as_mut().filter(|panic| panic.device == input) {
                panic.signal(state);
            }
            if let Some(stage) = &mut self.stage {
                stage.follow(input, state);
            }
            self.flows.read_selectors(input, state);
            self.flows.set_variables(0, Some((input, (0, 0), state)));
            self.flows.changed.push((input, state));
            self.flows.tell();
            self.positions.switch(input);
            self.positions.select(&self.flows.selectors);
        }
    }

    /// A reading of a switch, at time `now`.
    pub fn switch(
        &mut self,
        input: PortId,
        closed: bool,
        now: Duration,
        mut send: impl FnMut(PortId, &Message),
    ) {
        self.flows.advance(now);
        if let Some((_, Kind::Switch(switch))) = self.inputs.get_mut(input.0)
            && let Some(closed) = switch.read(closed, now)
        {
            self.switched(input, closed, &mut send);
        }
    }

    /// The movement of an encoder wired to the Pi, in clicks: positive to the
    /// right.
    pub fn turn(&mut self, input: PortId, clicks: i16, mut send: impl FnMut(PortId, &Message)) {
        if let Some((_, Kind::Encoder)) = self.inputs.get(input.0) {
            self.dispatch(input, (0, 0), Event::Turn(clicks), &mut send);
        }
    }

    /// When [`Self::poll`] must next be called.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Duration> {
        let switches = self.inputs.iter().filter_map(|(_, kind)| match kind {
            Kind::Switch(switch) => switch.deadline(),
            _ => None,
        });
        switches
            .chain(self.flows.agenda.next())
            .chain(self.flows.tempo.next())
            .chain(self.flows.next_step())
            .min()
    }

    /// Moves the time to `now`: sends the ticks of the clock, the steps of the
    /// arpeggios, the motions (see [`Motion`]) and what `delay` nodes held
    /// back until then, and reports the switches that changed while they were
    /// being debounced.
    /// To be called before each event, and at [`Self::next_deadline`].
    pub fn poll(&mut self, now: Duration, mut send: impl FnMut(PortId, &Message)) {
        self.flows.tempo.catch_up(now);
        for arpeggiator in &mut self.flows.arpeggiators {
            arpeggiator.catch_up(now);
        }
        let motions = self.flows.motions.iter_mut();
        for motion in motions.chain(&mut self.flows.setter_motions) {
            motion.catch_up(now);
        }
        while let Some(deadline) = self.next_deadline().filter(|deadline| *deadline <= now) {
            self.flows.advance(deadline);
            if self.flows.tempo.tick(deadline) {
                self.flows
                    .send_clock(&Message::RealTime(RealTime::Clock), &mut send);
            }
            self.flows.resume(&mut send);
            for index in 0..self.inputs.len() {
                if let Kind::Switch(switch) = &mut self.inputs[index].1
                    && switch.deadline().is_some_and(|until| until <= deadline)
                    && let Some(closed) = switch.expire(now)
                {
                    self.flows.causes.set(Cause::Switch);
                    self.switched(PortId(index), closed, &mut send);
                    self.flows.causes.set(Cause::Event);
                }
            }
        }
        self.flows.advance(now);
    }

    fn switched(&mut self, input: PortId, closed: bool, send: &mut dyn FnMut(PortId, &Message)) {
        self.positions.switch(input);
        if let Some(panic) = &mut self.panic
            && panic.device == input
            && let Some(Signal::OnOff(true)) = panic.signal(Event::Switch(closed))
        {
            self.flows.panic(send);
        }
        if let Some(stage) = &mut self.stage {
            stage.follow(input, Event::Switch(closed));
        }
        self.dispatch(input, (0, 0), Event::Switch(closed), send);
    }

    /// Releases the notes, pedals, pitch bends and aftertouch that `input`
    /// holds, when its device is unplugged.
    pub fn unplug(&mut self, input: PortId, mut send: impl FnMut(PortId, &Message)) {
        self.positions.unplug(input);
        if self.flows.tempo.forget(input) {
            self.flows
                .send_clock(&Message::RealTime(RealTime::Stop), &mut send);
            self.flows.move_steps(false);
        }
        self.flows.because(Cause::Unplugged, |flows| {
            flows.relayed(&mut send, |flows, send| flows.unplug(input, send));
        });
    }

    /// Releases every note, pitch bend and aftertouch, then resets sustain and
    /// sounding notes on every channel used since startup.
    pub fn panic(&mut self, mut send: impl FnMut(PortId, &Message)) {
        self.flows.panic(&mut send);
    }

    /// To be called when the engine stops: a panic, once the devices that follow
    /// the clock have stopped.
    pub fn stop(&mut self, mut send: impl FnMut(PortId, &Message)) {
        if self.flows.tempo.end() {
            self.flows
                .send_clock(&Message::RealTime(RealTime::Stop), &mut send);
        }
        self.release(&mut send);
    }

    /// A panic after which nothing moves any more.
    fn release(&mut self, send: &mut dyn FnMut(PortId, &Message)) {
        self.flows.panic(send);
        let motions = self.flows.motions.iter_mut();
        for motion in motions.chain(&mut self.flows.setter_motions) {
            motion.sleep();
        }
    }
}

impl Selector {
    fn read(&mut self, input: PortId, event: Event<'_>) {
        self.pressed = None;
        for (origin, position) in &mut self.buttons {
            if origin.device == input
                && matches!(origin.signal(event), Some(Signal::OnOff(true)))
                && !event.is_first()
            {
                self.pressed = Some(*position);
            }
        }
    }
}

impl Trigger {
    /// The scene that this event selects, if any.
    fn selected(
        &mut self,
        input: PortId,
        event: Event<'_>,
        current: Option<usize>,
    ) -> Option<usize> {
        if self.origin.device != input {
            return None;
        }
        // An encoder starts from the active scene, whatever selected it. A
        // scene may have several positions.
        if self.origin.encoder.is_some() {
            let scene = |position: u8| self.scenes.get(usize::from(position)).copied();
            let place = self.scenes.iter().position(|scene| Some(*scene) == current);
            if let Some(place) = place.and_then(|place| u8::try_from(place).ok())
                && self.origin.state.and_then(scene) != current
                && self.origin.chain.is_empty()
            {
                self.origin.state = Some(place);
            }
            if !self.origin.chain.is_empty() {
                self.origin.seek(|signal| match signal {
                    Signal::Position(position) => (scene(position) == current).then_some(0.0),
                    _ => None,
                });
            }
        }
        match self.origin.signal(event)? {
            Signal::Position(position) => self.scenes.get(usize::from(position)).copied(),
            Signal::OnOff(true) if !event.is_first() => self.scenes.first().copied(),
            _ => None,
        }
    }
}

impl Flow {
    /// Cuts the flow after `node`, which makes a motion. Returns what comes after,
    /// which reads it.
    fn cut(&mut self, node: usize, (port, rest): (PortId, Option<Value>)) -> Self {
        let through = self.through.split_off(node + 1);
        let (before, mut after): (Vec<_>, Vec<_>) = std::mem::take(&mut self.live)
            .into_iter()
            .partition(|live| live.node <= node);
        for live in &mut after {
            live.node -= node + 1;
        }
        self.live = before;
        self.combined = None;
        // The places of the settings have changed.
        self.reserve();
        Self {
            scene: self.scene,
            origin: Origin::new(port),
            through,
            head: 0,
            live: after,
            to: self.to,
            ends: [None; 2],
            last: None,
            // It is at rest until the first key.
            combined: Some(Combined {
                first: rest,
                last: None,
            }),
            changed: 0,
            pressed: Pressed::default(),
            pickup: None,
            arpeggiator: None,
            motion: None,
        }
    }

    /// Gives an event to the motion that ends a flow which sets a variable.
    /// What was there at startup is not a press, but it can be a value.
    fn strike(&mut self, source: Source, event: Event<'_>, active: bool, motion: &mut Motion) {
        let (smooth, initial) = (motion.is_smooth(), matches!(event, Event::Initial(_)));
        if self.origin.device != source.input
            || (initial && !smooth)
            || !self.origin.has_moved(event)
        {
            return;
        }
        let Some(signal) = self.origin.signal(event) else {
            return;
        };
        let mut source = source;
        let (signal, start) = match self.convert(&signal) {
            Converted::Message => (signal, 0),
            Converted::Value(None) => return,
            Converted::Value(Some(value)) => {
                source.key = (0, 0);
                (value, self.head)
            }
        };
        let remade = self.remade().max(start);
        let (before, after) = (&self.through[start..remade], &self.through[remade..]);
        pass(before, signal, &mut |signal| {
            let is_value = smooth && !(event.is_first() && node::is_press(&signal));
            if !smooth && node::is_release(&signal) {
                motion.release(source);
            } else if active && (is_value || !event.is_first()) {
                pass(after, signal, &mut |signal| motion.take(source, &signal));
            }
        });
    }

    /// Updates the settings that follow `input`. Nothing is sent.
    fn follow(&mut self, input: PortId, event: Event<'_>, active: bool) -> Change {
        let mut change = Change::Nothing;
        for live in &mut self.live {
            if live.origin.device != input || live.origin.ignored(active) {
                continue;
            }
            let operand = matches!(live.slot, Slot::With(_));
            if operand && !live.origin.has_moved(event) {
                continue;
            }
            let Some(signal) = live.origin.signal(event) else {
                continue;
            };
            change = change.max(if operand {
                Change::Input
            } else {
                Change::Settings
            });
            self.changed = self.changed.max(live.node);
            let node = &mut self.through[live.node];
            set(node, live.slot, live.options.as_deref(), signal);
        }
        if change != Change::Nothing {
            self.update_ends();
        }
        change
    }

    /// How many of its first nodes decide what is a press and what is a release:
    /// up to the last one that does, or to what interrupts the way.
    fn remade(&self) -> usize {
        let interrupts = |node: &Node| {
            matches!(node, Node::Delay { .. } | Node::Arpeggiator(_)) || Motion::id(node).is_some()
        };
        let nodes = self.through.iter().take_while(|node| !interrupts(node));
        let last = nodes.enumerate().filter(|(_, node)| node.remakes_presses());
        last.last().map_or(0, |(i, _)| i + 1)
    }

    /// What its `from_` nodes make of what it receives.
    fn convert(&self, signal: &Signal<'_>) -> Converted {
        match signal {
            Signal::Midi(message) => convert(&self.through[..self.head], message),
            _ => Converted::Message,
        }
    }

    /// Keeps what a flow that combines several inputs receives on its own.
    /// Returns whether there is something new.
    fn receive(&mut self, input: PortId, event: Event<'_>, active: bool) -> bool {
        let Some(combined) = &mut self.combined else {
            return false;
        };
        if self.origin.device != input
            || self.origin.ignored(active)
            || !self.origin.has_moved(event)
        {
            return false;
        }
        let Some(signal) = self.origin.signal(event) else {
            return false;
        };
        let signal = match &signal {
            Signal::Midi(message) => match convert(&self.through[..self.head], message) {
                Converted::Value(Some(value)) => value,
                _ => return false,
            },
            _ => signal,
        };
        combined.first = value(&signal);
        true
    }

    /// Before it calculates again: the nodes that nothing has changed since must
    /// give their result again, even if it is not new for them.
    /// `still` if nobody has pressed anything for it, as for [`Recall::Still`].
    fn recall(&mut self, still: bool) {
        let changed = std::mem::take(&mut self.changed);
        let new = if still { Recall::Still } else { Recall::New };
        for (i, node) in self.through.iter().enumerate() {
            if let Some(memory) = node.memory() {
                memory.set_mode(if i < changed { Recall::Again } else { new });
            }
        }
    }

    /// Before something runs through the nodes: whether they can take it for a
    /// press.
    fn press(&self, still: bool) {
        if self.through.iter().any(Node::counts) {
            set_mode(
                &self.through,
                if still { Recall::Still } else { Recall::New },
            );
        }
    }

    /// Forgets the last values, so that the next ones are new.
    fn forget(&mut self) {
        for memory in self.through.iter().filter_map(Node::memory) {
            memory.set_last(None);
        }
    }

    /// Whether an envelope or an LFO makes it run through a signal.
    fn reads_motion(&self, variables: &Variables) -> bool {
        let live = self.live.iter().map(|live| &live.origin);
        live.chain([&self.origin]).any(|origin| {
            let place = origin.device.0.checked_sub(variables.first);
            let variable = place.and_then(|place| variables.list.get(place));
            variable.is_some_and(|variable| variable.moves)
        })
    }

    /// Calculates the value of the variable that the flow sets. Returns whether
    /// it is new. `still` is for [`Self::recall`].
    fn set(&mut self, variable: &mut Variable, still: bool) -> bool {
        self.recall(still);
        let first = self.combined.as_ref().and_then(|combined| combined.first);
        let mut is_new = false;
        calculate(&self.through[self.head..], first, &mut |signal| {
            is_new |= variable.take(&signal);
        });
        is_new
    }

    /// The first `delay` from this position of the flow, and its setting when a
    /// beat lasts `beat`.
    fn next_delay(&self, from: usize, beat: Duration) -> Option<(usize, Duration)> {
        let mut nodes = self.through.iter().enumerate().skip(from);
        nodes.find_map(|(i, node)| match node {
            Node::Delay { time } => Some((i, time.at(beat))),
            _ => None,
        })
    }

    /// The nodes, and what checks the messages that come out of them.
    fn exit<'a>(
        &'a mut self,
        mode: Mode,
        source: Source,
        shared: Shared<'a>,
    ) -> (&'a [Node], Exit<'a>) {
        // What positions give is always sent: they only move when they change,
        // and a bank has no effect without its program.
        let unique = !self.origin.gives_positions();
        let encoder = self.origin.encoder.is_some() && self.combined.is_none();
        // The messages that only go through a calculation have a key.
        let is_value = self.head == 0 || source.key == (0, 0);
        let combined = self.combined.as_mut().filter(|_| unique && is_value);
        let exit = Exit {
            mode,
            source,
            to: self.to,
            ends: self.ends,
            fine: None,
            encoder,
            in_scene: self.scene.is_some(),
            key_elsewhere: false,
            pedal_elsewhere: false,
            last: &mut self.last,
            combined: combined.map(|combined| &mut combined.last),
            pickup: self.pickup.as_mut(),
            pedal_up: false,
            at_rest: None,
            motion: None,
            remakes: self
                .origin
                .chain
                .iter()
                .chain(&self.through)
                .any(Node::remakes_presses),
            shared,
        };
        (&self.through, exit)
    }

    /// Sends the result of the calculation if it has changed.
    fn send_combined(
        &mut self,
        index: usize,
        active: bool,
        (agenda, beat): (&mut Agenda, Duration),
        shared: Shared<'_>,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        // Whichever input moves, the flow holds the pedal in the same way.
        let source = Source {
            input: self.origin.device,
            flow: index,
            key: self.origin.key(),
            press: 0,
        };
        self.recall(!active || shared.first);
        let delay = self.next_delay(0, beat);
        let first = self.combined.as_ref().and_then(|combined| combined.first);
        let place = delay.map(|(node, time)| Place::new(source, node, agenda.now, time));
        let mode = if active { Mode::Send } else { Mode::Follow };
        let head = self.head;
        let (through, mut exit) = self.exit(mode, source, shared);
        match place {
            Some(place) => {
                let (before, after) = (&through[head..place.node], &through[place.node..]);
                calculate(before, first, &mut |signal| {
                    // What has begun after the delay also ends after it.
                    if node::is_release(&signal) && agenda.release(place, 0) {
                    } else if !active {
                        pass(after, signal, &mut |signal| exit.give(&signal, send));
                    } else if !exit.shared.first || !node::is_press(&signal) {
                        agenda.hold(place, signal.into_owned());
                    }
                });
                if !active {
                    exit.finish(Some(place), agenda, send);
                }
            }
            None => {
                calculate(&through[head..], first, &mut |signal| {
                    exit.give(&signal, send)
                });
                exit.finish(None, agenda, send);
            }
        }
        // For what comes out of a `delay` later.
        set_mode(&self.through, Recall::New);
    }

    /// Makes an encoder start from the value in use, wherever it came from: the
    /// position that gives this value, or the nearest one.
    fn align(&mut self, tracker: &Tracker) {
        let (to, through) = (self.to, &self.through);
        let probe = Probe::new(through);
        let moved = self.origin.seek(|signal| {
            let mut found = None;
            run(through, signal, &mut |message| {
                if let Some((value, target)) = in_use(tracker, to, message) {
                    found = target.map(|target| value.abs_diff(target).into());
                }
            });
            found
        });
        drop(probe);
        if moved {
            self.settle();
        }
    }

    /// Makes an encoder start from the value of the variable that it sets, as
    /// [`Self::align`] does, when a beat lasts `beat`. In a calculation, it has
    /// its own value.
    fn align_setter(&mut self, variable: &Variable, beat: Duration) {
        if self.through.iter().any(Node::is_combined) || !variable.known {
            return;
        }
        let through = &self.through;
        let probe = Probe::new(through);
        let moved = self.origin.seek(|signal| {
            let mut found = None;
            pass(through, signal, &mut |signal| {
                found = distance(variable.read(&signal), variable.value, beat);
            });
            found
        });
        drop(probe);
        if moved {
            self.settle();
        }
    }

    /// Makes the node that goes to its next position start from the one in use,
    /// wherever it came from. `is_used` tells what comes out of the flow for it.
    /// If there is none, it goes on from its own.
    fn align_next(&self, mut is_used: impl FnMut(Signal<'_>) -> bool) {
        let Some(place) = self.through.iter().position(Node::counts) else {
            return;
        };
        let Node::ToSelector {
            positions, memory, ..
        } = &self.through[place]
        else {
            return;
        };
        let after = &self.through[place + 1..];
        let _probe = Probe::new(after);
        let mut gives = |position: u8| {
            let mut found = false;
            pass(after, Signal::Position(position), &mut |signal| {
                found = is_used(signal);
            });
            found
        };
        if memory.last().is_some_and(&mut gives) {
            return;
        }
        if let Some(position) = (0..*positions).find(|position| gives(*position)) {
            memory.set_last(Some(position));
        }
    }

    /// Makes the nodes remember the place where an encoder has just been put.
    fn settle(&mut self) {
        self.forget();
        if let Some(signal) = self.origin.settle() {
            pass(&self.through, signal, &mut |_| {});
        }
    }

    /// Makes a toggle start from the state that gives the value of the variable.
    fn align_toggle(&mut self, variable: &Variable) {
        let (Some(state), Value::OnOff(_)) = (&mut self.origin.toggle, variable.value) else {
            return;
        };
        let _probe = Probe::new(&self.through);
        let gives = |on: bool| {
            let mut value = None;
            pass(&self.through, Signal::OnOff(on), &mut |signal| {
                value = Some(variable.read(&signal));
            });
            value == Some(variable.value)
        };
        if !gives(*state) && gives(!*state) {
            *state = !*state;
        }
    }

    /// The pitch bend or aftertouch that an encoder moved was reset.
    fn rest(&mut self) {
        if self.origin.encoder.is_some() && self.last.take().is_some() {
            self.origin.start(0.0);
        }
    }

    /// What the control can give at most. Not for a flow that combines several
    /// inputs.
    fn update_ends(&mut self) {
        if self.combined.is_some() {
            return;
        }
        let _probe = Probe::new(&self.through);
        self.ends = [0.0, 1.0].map(|position| {
            let mut value = None;
            self.origin.result(Signal::Number(position), &mut |signal| {
                run(&self.through, signal, &mut |message| {
                    value = control_value(message);
                });
            });
            value
        });
        let Some(pickup) = &mut self.pickup else {
            return;
        };
        let bipolar = self.origin.is_bipolar();
        let mut limits = None;
        // Every value, since a curve can have its highest point anywhere.
        for position in 0..=127 {
            let signal = if bipolar {
                Signal::Bipolar(node::bipolar_from_midi(position))
            } else {
                Signal::Number(node::from_midi(position))
            };
            self.origin.result(signal, &mut |signal| {
                run(&self.through, signal, &mut |message| {
                    if let Message::ControlChange { value, .. } = *message {
                        let [lowest, highest] = limits.unwrap_or([value; 2]);
                        limits = Some([value.min(lowest), value.max(highest)]);
                    }
                });
            });
        }
        pickup.limits = limits.unwrap_or([0, 127]);
    }

    /// Keeps the settings that a key is pressed with, or forgets them when it
    /// is released.
    fn remember(&mut self, key: (u8, u8), down: bool) {
        for (i, live) in self.pressed.live.iter().enumerate() {
            let live = &self.live[*live];
            let mut value = 0;
            let node = &mut self.through[live.node];
            // Twice, to read the value and leave the setting as it was.
            node.exchange(live.slot, &mut value);
            node.exchange(live.slot, &mut { value });
            self.pressed.values[Pressed::start(key) * self.pressed.live.len() + i] =
                down.then_some(value);
        }
    }

    /// Exchanges the current settings with those of a key that is down.
    fn exchange(&mut self, key: (u8, u8)) {
        for (i, live) in self.pressed.live.iter().enumerate() {
            let live = &self.live[*live];
            let place = Pressed::start(key) * self.pressed.live.len() + i;
            if let Some(value) = &mut self.pressed.values[place] {
                self.through[live.node].exchange(live.slot, value);
            }
        }
    }

    /// Makes room for the keys and for the longest chord, so as not to allocate
    /// while playing.
    fn reserve(&mut self) {
        if self.origin.control.is_none() {
            let live = self.live.iter().enumerate().filter(|(_, live)| {
                matches!(
                    (live.slot, &self.through[live.node]),
                    (Slot::Semitones | Slot::First | Slot::Below | Slot::Root, _)
                        | (Slot::Intervals, Node::Scale { .. })
                        | (Slot::Channel, Node::SetChannel { .. })
                )
            });
            self.pressed.live = live.map(|(i, _)| i).collect();
            self.pressed.values = vec![None; self.pressed.live.len() * 16 * 128];
        }
        for live in &self.live {
            if let Node::Chord { intervals } = &mut self.through[live.node] {
                let lengths = live.options.iter().flatten().map(|option| match option {
                    Setting::Intervals(intervals) => intervals.len(),
                    _ => 0,
                });
                intervals.reserve(lengths.max().unwrap_or(0));
            }
        }
    }
}

impl Pressed {
    /// The place of a key, from its channel and its note.
    fn start((channel, note): (u8, u8)) -> usize {
        usize::from(channel - 1) * 128 + usize::from(note)
    }
}

impl Origin {
    /// What an event of a device gives as it is.
    const fn new(device: PortId) -> Self {
        Self {
            device,
            control: None,
            positions: None,
            state: None,
            raw: None,
            encoder: None,
            chain: Vec::new(),
            chooses: false,
            given: None,
            toggle: None,
            moved: false,
            left_out: Vec::new(),
        }
    }

    /// Whether this message belongs to an exclusive control.
    fn leaves_out(&self, message: &Message) -> bool {
        let mut controls = self.left_out.iter();
        controls.any(|(channel, control)| {
            message.channel() == Some(*channel) && control.includes(message)
        })
    }

    /// What this input alone holds down. The same as for its own messages.
    fn key(&self) -> (u8, u8) {
        match self.control {
            Some((channel, ControlMessage::Cc(number), _)) => (channel, number),
            Some((channel, ControlMessage::Note { note, .. }, _)) => (channel, note),
            Some((channel, ..)) => (channel, 0),
            None => (0, 0),
        }
    }

    const fn is_bipolar(&self) -> bool {
        match &self.encoder {
            Some(encoder) => encoder.bipolar,
            None => matches!(self.control, Some((_, _, Reads::Bipolar))),
        }
    }

    /// The value that an encoder starts from, or the state of a toggle.
    fn start(&mut self, value: f64) {
        if let Some(on) = &mut self.toggle {
            *on = value >= 0.5;
        }
        if !self.chain.is_empty() {
            self.seek(|signal| {
                let given = match signal {
                    Signal::Bipolar(given) => given,
                    Signal::Position(position) => position.into(),
                    signal => signal.number()?,
                };
                Some((given - value).abs())
            });
            return;
        }
        if let Some(encoder) = &mut self.encoder {
            encoder.value = value;
            if self.positions.is_some() {
                self.state = Some(value as u8);
            }
        }
    }

    /// Moves an encoder to the position whose result is the nearest to what is
    /// wanted, or leaves it where it is if there is none better. `distance` says
    /// how far that of a position is, if it can tell. Several positions may be as
    /// good: the encoder takes the nearest one. Returns whether it has moved.
    fn seek(&mut self, distance: impl Fn(Signal<'static>) -> Option<f64>) -> bool {
        let Some(encoder) = &mut self.encoder else {
            return false;
        };
        let probe = Probe::new(&self.chain);
        let start = match self.positions {
            Some(_) => self.state.unwrap_or(0).into(),
            None => encoder.value,
        };
        let bipolar = encoder.bipolar;
        let result = |position: f64| {
            let signal = if self.positions.is_some() {
                Signal::Position(position as u8)
            } else {
                Signal::numeric(position, bipolar)
            };
            let mut found = None;
            pass(&self.chain, signal, &mut |signal| found = distance(signal));
            found
        };
        let mut nearest = (result(start).unwrap_or(f64::INFINITY), 0.0);
        if nearest.0 < SAME {
            return false;
        }
        let mut moved = false;
        for place in 0..self.positions.unwrap_or(128) {
            let position = match self.positions {
                Some(_) => place.into(),
                None if bipolar => node::bipolar_from_midi(place),
                None => node::from_midi(place),
            };
            let Some(distance) = result(position) else {
                continue;
            };
            let candidate = (distance, (position - start).abs());
            if candidate < nearest {
                nearest = candidate;
                moved = true;
                match self.positions {
                    Some(_) => self.state = Some(place),
                    None => encoder.value = position,
                }
            }
        }
        drop(probe);
        if moved {
            self.forget();
        }
        moved
    }

    /// What its nodes give for this value.
    fn result(&self, signal: Signal<'_>, give: &mut dyn FnMut(Signal<'_>)) {
        let _probe = Probe::new(&self.chain);
        pass(&self.chain, signal, &mut |signal| give(signal));
    }

    const fn gives_positions(&self) -> bool {
        if self.chain.is_empty() {
            self.positions.is_some()
        } else {
            self.chooses
        }
    }

    /// Forgets the last values, so that the next ones are new.
    fn forget(&mut self) {
        self.given = None;
        for memory in self.chain.iter().filter_map(Node::memory) {
            memory.set_last(None);
        }
    }

    /// What an encoder gives where it is. Its nodes take it as their last value,
    /// so that only a movement gives something new.
    fn settle(&mut self) -> Option<Signal<'static>> {
        let encoder = self.encoder.as_ref()?;
        let signal = match self.positions {
            Some(_) => Signal::Position(self.state.unwrap_or(0)),
            None => Signal::numeric(encoder.value, encoder.bipolar),
        };
        let mut result = None;
        pass(&self.chain, signal, &mut |signal| result = Some(signal));
        self.given = result.as_ref().and_then(state).or(self.given);
        result
    }

    /// An encoder only moves what is active, since it can move the rest later
    /// from where it was.
    const fn ignored(&self, active: bool) -> bool {
        self.encoder.is_some() && !active
    }

    /// Moves what this encoder controls.
    fn turn(&mut self, clicks: i16) -> Option<Signal<'static>> {
        if clicks == 0 {
            return None;
        }
        self.moved = true;
        if let Some(positions) = self.positions {
            let last = self.state.unwrap_or(0);
            let position = (i16::from(last) + clicks).clamp(0, i16::from(positions) - 1) as u8;
            self.state = Some(position);
            return (position != last).then_some(Signal::Position(position));
        }
        let encoder = self.encoder.as_mut()?;
        encoder.turn(clicks);
        Some(Signal::numeric(encoder.value, encoder.bipolar))
    }

    /// Leaves out the noise of a potentiometer. With nodes, [`Self::signal`]
    /// does it.
    fn has_moved(&mut self, event: Event<'_>) -> bool {
        !self.chain.is_empty() || self.is_beyond_noise(event)
    }

    /// The ends of a potentiometer stay reachable.
    fn is_beyond_noise(&mut self, event: Event<'_>) -> bool {
        let Event::Raw { raw, deadband, .. } = event else {
            return true;
        };
        // A position has its own margin.
        if self.positions.is_some() {
            return true;
        }
        let moved = self.raw.is_none_or(|last| {
            raw != last && (raw.abs_diff(last) >= deadband || raw == 0 || raw == ADC_MAX)
        });
        if moved {
            self.raw = Some(raw);
        }
        moved
    }

    /// Whether an event of the device comes from this encoder.
    fn is_from(&self, event: Event<'_>) -> bool {
        matches!(
            (event, self.control),
            (
                Event::Midi(Message::ControlChange { channel, number, .. }),
                Some((own, ControlMessage::Cc(n), _)),
            ) if *channel == own && *number == n
        ) || matches!(event, Event::Turn(_))
    }

    /// What an event of the device gives, if anything.
    fn signal<'a>(&mut self, event: Event<'a>) -> Option<Signal<'a>> {
        let signal = if self.chain.is_empty() {
            self.reading(event)?
        } else {
            if !self.is_beyond_noise(event) {
                return None;
            }
            self.settle();
            let signal = self.reading(event)?;
            let mut result = None;
            pass(&self.chain, signal, &mut |signal| result = Some(signal));
            let result = result?;
            if let Some(state) = state(&result)
                && self.given.replace(state) == Some(state)
            {
                return None;
            }
            result
        };
        match (&mut self.toggle, signal) {
            (Some(on), Signal::OnOff(down)) => {
                // What is already down at startup has not been pressed.
                let pressed = down && !matches!(event, Event::Initial(_)) && !event.is_first();
                *on ^= pressed;
                self.moved |= pressed;
                pressed.then_some(Signal::OnOff(*on))
            }
            (_, signal) => Some(signal),
        }
    }

    /// What an event of the device gives before the nodes of the control.
    fn reading<'a>(&mut self, event: Event<'a>) -> Option<Signal<'a>> {
        match (event, self.control) {
            (Event::Midi(message), None) => {
                (!self.leaves_out(message)).then_some(Signal::Midi(Cow::Borrowed(message)))
            }
            (Event::Known(_), None) => None,
            (Event::Midi(message) | Event::Known(message), Some((channel, control, reads))) => {
                // An encoder does not say where it is.
                let is_movement = self.encoder.is_none() || matches!(event, Event::Midi(_));
                if message.channel() != Some(channel) || !is_movement {
                    return None;
                }
                match (control, message) {
                    (ControlMessage::Cc(n), Message::ControlChange { number, value, .. })
                        if n == *number =>
                    {
                        match self.encoder.as_ref().and_then(|encoder| encoder.relative) {
                            Some(relative) => self.turn(relative.clicks(*value)),
                            None => self.read(reads, *value),
                        }
                    }
                    (ControlMessage::Aftertouch, Message::ChannelPressure { value, .. }) => {
                        self.read(reads, *value)
                    }
                    (ControlMessage::PitchBend, Message::PitchBend { value, .. }) => {
                        self.read_bend(reads, *value)
                    }
                    (
                        ControlMessage::Note { note: n, .. },
                        Message::NoteOn { note, velocity, .. },
                    ) if n == *note => match reads {
                        Reads::OnOff => self.press(true),
                        _ => Some(Signal::Number(node::from_midi(*velocity))),
                    },
                    (
                        ControlMessage::Note {
                            note: n,
                            release_to_zero,
                        },
                        Message::NoteOff { note, .. },
                    ) if n == *note => match reads {
                        Reads::OnOff => self.press(false),
                        _ => release_to_zero.then_some(Signal::Number(0.0)),
                    },
                    // Already the number of a position. Those the patch does
                    // not have do nothing.
                    (ControlMessage::Program, Message::ProgramChange { number, .. }) => {
                        (*number < self.positions? && self.changed(*number))
                            .then_some(Signal::Position(*number))
                    }
                    _ => None,
                }
            }
            (Event::Raw { raw, deadband, .. }, _) => match self.positions {
                None => Some(Signal::Number(f64::from(raw) / f64::from(ADC_MAX))),
                Some(positions) => {
                    let position = adc_position(raw, positions, self.state, deadband);
                    self.changed(position).then_some(Signal::Position(position))
                }
            },
            (Event::Switch(closed) | Event::Initial(closed), _) => Some(Signal::OnOff(closed)),
            (Event::Turn(clicks), _) => self.turn(clicks),
            (Event::Set(value), _) => match value {
                Value::Position(position) => (position < self.positions? && self.changed(position))
                    .then_some(Signal::Position(position)),
                value => Some(value.into()),
            },
        }
    }

    /// A value from 0 to 127.
    fn read(&mut self, reads: Reads, value: u8) -> Option<Signal<'static>> {
        match reads {
            Reads::Unipolar => Some(Signal::Number(node::from_midi(value))),
            Reads::Bipolar => Some(Signal::Bipolar(node::bipolar_from_midi(value))),
            Reads::OnOff => self.press(value >= 64),
            Reads::Selector => {
                let position = zone(value.into(), self.positions?, 128);
                self.changed(position).then_some(Signal::Position(position))
            }
        }
    }

    /// -8192 to 8191, 0 at rest.
    fn read_bend(&mut self, reads: Reads, value: i16) -> Option<Signal<'static>> {
        let raw = u16::try_from(value.saturating_add(8192)).unwrap_or(0);
        match reads {
            Reads::Bipolar => Some(Signal::Bipolar(node::bipolar_from_bend(value))),
            Reads::Unipolar => Some(Signal::Number(f64::from(raw) / 16383.0)),
            Reads::Selector => {
                let position = zone(raw, self.positions?, 16384);
                self.changed(position).then_some(Signal::Position(position))
            }
            // Refused in the configuration.
            Reads::OnOff => None,
        }
    }

    /// A button goes down or up, if it was not there already.
    fn press(&mut self, down: bool) -> Option<Signal<'static>> {
        self.changed(down.into()).then_some(Signal::OnOff(down))
    }

    /// Records a state, and says if it differs from the last one.
    fn changed(&mut self, state: u8) -> bool {
        self.state.replace(state) != Some(state)
    }
}

/// The nodes of a control, how many positions it is read with, and whether they
/// give the position of a selector. `positions` is the number that is expected
/// from it.
fn chain(hardware: &Hardware, name: &str, positions: Option<u8>) -> (Vec<Node>, Option<u8>, bool) {
    let Some(mut chain) = hardware.through.get(name).cloned() else {
        return (Vec::new(), positions, false);
    };
    let input = hardware.inputs.get(name);
    let is_selector =
        input.is_some_and(|input| input.produces() == TypeSet::of(&[ValueType::Selector]));
    // A `map` says how many it has.
    let own = chain.iter().find_map(|node| match node {
        Node::Map { from, .. } => last_position(from).map(|last| last + 1),
        _ => None,
    });
    let read = own.or(positions).filter(|_| is_selector);
    let mut given = read;
    for node in &mut chain {
        given = node.take_positions(given);
    }
    (chain, read, given.is_some())
}

/// Gives a setting of a node what its control gives.
fn set(node: &mut Node, slot: Slot, options: Option<&[Setting]>, signal: Signal<'_>) {
    // Only a calculation takes what goes beyond the usual values.
    let operand = matches!(slot, Slot::With(_));
    let signal = match signal {
        Signal::Number(value) if !operand => Signal::Number(value.clamp(0.0, 1.0)),
        Signal::Bipolar(value) if !operand => Signal::Bipolar(value.clamp(-1.0, 1.0)),
        signal => signal,
    };
    if let (Signal::Position(position), Some(options)) = (&signal, options) {
        node.set(slot, &options[usize::from(*position)]);
    } else if let (Signal::OnOff(on), Slot::Hold | Slot::Retrigger | Slot::OneShot) =
        (&signal, slot)
    {
        node.set(slot, &Setting::OnOff(*on));
    } else if let Signal::Bipolar(number) = signal {
        node.set(slot, &Setting::Number(number));
    } else if let Signal::Duration(duration) = signal {
        node.set(slot, &Setting::Duration(duration));
    } else if let Some(number) = signal.number() {
        node.set(slot, &Setting::Number(number));
    }
}

/// What a calculation keeps of a signal.
fn value(signal: &Signal<'_>) -> Option<Value> {
    match signal {
        Signal::Bipolar(value) => Some(Value::Bipolar(*value)),
        Signal::Position(position) => Some(Value::Position(*position)),
        Signal::OnOff(on) => Some(Value::OnOff(*on)),
        signal => signal.number().map(Value::Number),
    }
}

/// The state or the position in a value that has one.
const fn state(signal: &Signal<'_>) -> Option<u8> {
    match signal {
        Signal::OnOff(on) => Some(*on as u8),
        Signal::Position(position) => Some(*position),
        _ => None,
    }
}

/// The travel of `size` values is divided into equal zones.
fn zone(value: u16, positions: u8, size: u16) -> u8 {
    let position = u32::from(value) * u32::from(positions) / u32::from(size);
    u8::try_from(position).unwrap_or(u8::MAX).min(positions - 1)
}

/// A potentiometer leaves its position only when it is past the border by
/// `deadband`, so that noise cannot make it hesitate. Both ends are exempt, to
/// stay reachable.
fn adc_position(raw: u16, positions: u8, last: Option<u8>, deadband: u16) -> u8 {
    let zone = |raw| zone(raw, positions, ADC_MAX + 1);
    let position = zone(raw);
    match last {
        Some(last) if raw != 0 && raw != ADC_MAX => {
            let lowest = zone(raw.saturating_sub(deadband));
            let highest = zone(raw.saturating_add(deadband).min(ADC_MAX));
            last.clamp(lowest, highest)
        }
        _ => position,
    }
}

impl Flows {
    /// Begins to handle an event.
    fn read_selectors(&mut self, input: PortId, event: Event<'_>) {
        self.changed.clear();
        for selector in &mut self.selectors {
            selector.read(input, event);
            if let Some(position) = selector.pressed {
                let event = Event::Set(Value::Position(position));
                self.changed.push((selector.id, event));
            }
        }
    }

    /// Runs the flows that set a variable, and moves their motions. Nothing is
    /// sent. They read what has changed from the place `known`, then this event
    /// with its key.
    fn set_variables(&mut self, known: usize, event: Option<(PortId, (u8, u8), Event<'_>)>) {
        let given = event.map(|(input, _, event)| (input, event));
        let now = self.agenda.now;
        // While some go to rest, the others wait: one that begins again would
        // hide it.
        let settling = self.setter_motions.iter().any(|motion| motion.halted);
        for index in 0..self.setters.len() {
            let mut motions = self.setter_motions.iter_mut();
            // The flows before this one have told it which keys are down.
            let level = motions.find(|e| e.reader == index).and_then(|motion| {
                if std::mem::take(&mut motion.halted) {
                    return Some((motion.port, Event::Set(motion.rest()?)));
                }
                let node = self.setters[motion.flow].through.last()?;
                if settling || !motion.is_due(node, now) {
                    return None;
                }
                let value = motion.advance_setter(node, &self.tempo, now)?;
                Some((motion.port, Event::Set(value)))
            });
            let setter = &mut self.setters[index];
            let active = setter.scene.is_none() || setter.scene == self.scene;
            let changed = self.changed[known..].iter().chain(&given).chain(&level);
            if let Some(motion) = setter.motion {
                for (id, event) in changed {
                    setter.follow(*id, *event, active);
                }
                let signals = self.changed[known..].iter();
                let signals = signals.map(|(id, event)| (*id, (0, 0), *event));
                let motion = &mut self.setter_motions[motion];
                let place = setter.to.0 - self.variables.first;
                let is_signal = self.variables.list[place].is_signal;
                for (input, key, event) in signals.chain(event) {
                    // A signal would send it.
                    let was_there = self.silent || matches!(event, Event::Initial(_));
                    if motion.is_smooth() && is_signal && was_there {
                        continue;
                    }
                    let source = Source {
                        input,
                        flow: index,
                        key,
                        press: 0,
                    };
                    setter.strike(source, event, active, motion);
                }
                continue;
            }
            let variable = &mut self.variables.list[setter.to.0 - self.variables.first];
            if let Some((input, event)) = given
                && setter.origin.device == input
                && setter.origin.is_from(event)
            {
                setter.align_setter(variable, self.tempo.beat);
            }
            // The same for a toggle: the variable may have changed since.
            setter.align_toggle(variable);
            // A new configuration has not got its values yet.
            if variable.known && !self.silent {
                setter.align_next(|signal| variable.read(&signal) == variable.value);
            }
            let mut change = Change::Nothing;
            setter.changed = 0;
            for (id, event) in changed {
                change = change.max(setter.follow(*id, *event, active));
                if setter.receive(*id, *event, active) {
                    change = Change::Input;
                }
            }
            match change {
                Change::Input => variable.mover = Some(index),
                // Another control may have moved the parameter since. A signal
                // only moves with what it comes from, like what a flow sends.
                Change::Settings if !variable.is_signal && variable.mover == Some(index) => {}
                _ => continue,
            }
            // The state of a switch at startup is not a press.
            let was_there =
                |(_, event): (_, Event)| event.is_first() || matches!(event, Event::Initial(_));
            if setter.set(variable, !active || given.is_some_and(was_there)) {
                self.changed.push((setter.to, Event::Set(variable.value)));
            }
        }
    }

    /// Gives a value to the signals that come from an envelope or an LFO, which
    /// is at rest.
    fn start(&mut self) {
        for (index, setter) in self.setters.iter_mut().enumerate() {
            let mut motions = self.setter_motions.iter();
            let motion = motions.find(|motion| motion.reader == index);
            let rest = motion.and_then(|motion| Some((motion.port, Event::Set(motion.rest()?))));
            let mut moved = false;
            for (id, event) in self.changed.iter().chain(&rest) {
                moved |= setter.follow(*id, *event, true) == Change::Input;
                moved |= setter.receive(*id, *event, true);
            }
            if !moved || setter.motion.is_some() {
                continue;
            }
            let variable = &mut self.variables.list[setter.to.0 - self.variables.first];
            // A parameter starts from the value of the route.
            if variable.is_signal && setter.set(variable, true) {
                variable.moves = true;
                variable.mover = Some(index);
                self.changed.push((setter.to, Event::Set(variable.value)));
            }
        }
        self.tell();
    }

    /// Tells the flows that send what has changed, without sending anything.
    fn tell(&mut self) {
        for flow in &mut self.list {
            for (id, event) in &self.changed {
                flow.follow(*id, *event, true);
                flow.receive(*id, *event, true);
            }
            flow.changed = 0;
        }
        self.changed.clear();
    }

    /// Does something, then passes on what the `midi` signals have received from
    /// it, one message after the other. No signal depends on itself, so there is
    /// an end.
    fn relayed(
        &mut self,
        send: &mut dyn FnMut(PortId, &Message),
        action: impl FnOnce(&mut Self, &mut dyn FnMut(PortId, &Message)),
    ) {
        if self.relays.is_empty() {
            return action(self, send);
        }
        let outputs = self.outputs;
        let mut passing = std::mem::take(&mut self.passing);
        let mut give = |to: PortId, message: &Message| {
            if to.0 < outputs {
                send(to, message);
            } else {
                passing.push((to, message.clone()));
            }
        };
        action(self, &mut give);
        let mut next = 0;
        while let Some((to, message)) = passing.get_mut(next) {
            next += 1;
            let to = *to;
            // What is left in its place is never read.
            let message = std::mem::replace(message, Message::RealTime(RealTime::Clock));
            let relay = &self.relays[to.0 - outputs];
            if relay.muted {
                continue;
            }
            let event = (relay.port, key(&message), Event::Midi(&message));
            self.update_variables(Some(event), &mut |to, message| {
                if to.0 < outputs {
                    send(to, message);
                } else {
                    passing.push((to, message.clone()));
                }
            });
        }
        passing.clear();
        self.passing = passing;
        for relay in &mut self.relays {
            relay.muted = false;
        }
    }

    /// Runs the flows that a motion or a signal moves: those that read a parameter
    /// only take its value.
    fn update_variables(
        &mut self,
        event: Option<(PortId, (u8, u8), Event<'_>)>,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        let known = self.changed.len();
        self.set_variables(known, event);
        self.run(known, event, send);
        self.changed.truncate(known);
    }

    /// Moves together the motions that set a variable. `false` if none is due.
    fn move_setters(&mut self, send: &mut dyn FnMut(PortId, &Message)) -> bool {
        let now = self.agenda.now;
        let mut motions = self.setter_motions.iter();
        let due = motions.find_map(|motion| {
            let node = self.setters[motion.flow].through.last()?;
            motion.is_due(node, now).then(|| Cause::of(node))
        });
        if let Some(cause) = due {
            self.causes.set(cause);
            self.update_variables(None, send);
        }
        due.is_some()
    }

    /// Moves to rest, together, those of these motions that have been halted.
    fn settle(&mut self, send: &mut dyn FnMut(PortId, &Message)) {
        if self.setter_motions.iter().any(|motion| motion.halted) {
            self.update_variables(None, send);
        }
        while let Some(port) = self.setter_motions.iter_mut().find_map(Motion::take_lost) {
            self.unplug(port, send);
        }
    }

    /// The signals that `input` moved last hold nothing any more, nor do those
    /// whose messages all come from it. The others receive the releases.
    fn unplug_signals(&mut self, input: PortId, send: &mut dyn FnMut(PortId, &Message)) {
        for index in 0..self.relays.len() {
            let to = PortId(self.outputs + index);
            let mut feeders = self.list.iter().filter(|flow| flow.to == to).peekable();
            if feeders.peek().is_some() && feeders.all(|flow| flow.origin.device == input) {
                self.relays[index].muted = true;
                self.unplug(self.relays[index].port, send);
            }
        }
        for index in 0..self.variables.list.len() {
            let variable = &mut self.variables.list[index];
            let port = PortId(self.variables.first + index);
            let comes_from = |flow: &Flow| flow.to == port && flow.origin.device == input;
            let is_unplugged = match variable.mover {
                Some(mover) => comes_from(&self.setters[mover]),
                // A flow may already hold something with its other inputs.
                None => self.setters.iter().any(comes_from),
            };
            if variable.is_signal && is_unplugged {
                // Its next value is always new.
                variable.known = false;
                self.unplug(port, send);
            }
        }
    }

    /// Releases what `input` holds. It may be a signal that comes from the device.
    fn unplug(&mut self, input: PortId, send: &mut dyn FnMut(PortId, &Message)) {
        self.agenda.forget(input);
        self.tracker.release(input, send);
        self.release_motions(input, send);
        for index in 0..self.setter_motions.len() {
            let motion = &mut self.setter_motions[index];
            if motion.forget(input) {
                motion.halt();
            }
        }
        self.settle(send);
        for index in 0..self.arpeggiators.len() {
            let arpeggiator = &mut self.arpeggiators[index];
            if arpeggiator.forget(input) {
                arpeggiator.cut();
                let port = arpeggiator.port;
                self.agenda.forget(port);
                self.tracker.release(port, send);
                self.release_motions(port, send);
            }
        }
        self.forget(|origin| origin.device == input);
        self.unplug_signals(input, send);
    }

    /// Forgets where the controls of a device that is gone were: they may be
    /// elsewhere when it comes back. What they control stays as it is.
    fn forget(&mut self, is_gone: impl Fn(&Origin) -> bool) {
        for flow in &mut self.list {
            if is_gone(&flow.origin) {
                flow.pressed.values.fill(None);
                flow.rest();
                // A pitch bend that was reset here must be able to come back.
                flow.last = None;
                // It may be turned while it is unplugged.
                if let Some(pickup) = &mut flow.pickup {
                    pickup.last = None;
                }
                // A pedal that was released here must be able to go down again.
                if let Some(combined) = &mut flow.combined {
                    combined.last = None;
                }
            }
        }
        for flow in self.list.iter_mut().chain(&mut self.setters) {
            if is_gone(&flow.origin) {
                flow.forget();
            }
        }
        // Its buttons may be in another state when it comes back.
        let flows = self.list.iter_mut().chain(&mut self.setters);
        let flows = flows.flat_map(|flow| {
            let live = flow.live.iter_mut().map(|live| &mut live.origin);
            live.chain([&mut flow.origin])
        });
        let triggers = self.triggers.iter_mut();
        let selectors = self.selectors.iter_mut();
        let buttons = selectors.flat_map(|selector| &mut selector.buttons);
        for origin in flows
            .chain(&mut self.play)
            .chain(triggers.map(|trigger| &mut trigger.origin))
            .chain(buttons.map(|(origin, _)| origin))
        {
            // An encoder has no state of its own.
            if is_gone(origin) && origin.encoder.is_none() {
                origin.state = None;
                origin.forget();
            }
        }
    }

    /// Moves the time, which never goes back.
    fn advance(&mut self, now: Duration) {
        self.agenda.now = self.agenda.now.max(now);
    }

    fn panic(&mut self, send: &mut dyn FnMut(PortId, &Message)) {
        self.because(Cause::Panic, |flows| flows.silence(send));
    }

    fn silence(&mut self, send: &mut dyn FnMut(PortId, &Message)) {
        self.relayed(send, Self::rest);
        self.agenda.clear();
        self.arpeggiators.iter_mut().for_each(Arpeggiator::clear);
        self.relayed(send, |flows, send| {
            // The outputs of the flows that read them are reset too.
            for relay in &mut flows.relays {
                relay.muted = true;
            }
            flows.tracker.panic(send);
        });
        self.list.iter_mut().for_each(Flow::rest);
    }

    /// Puts every motion back to 0.
    fn rest(&mut self, send: &mut dyn FnMut(PortId, &Message)) {
        for index in 0..self.motions.len() {
            self.motions[index].clear();
            self.stop_motion(index, send);
        }
        for motion in &mut self.setter_motions {
            motion.clear();
            motion.halt();
        }
        self.settle(send);
    }

    fn send_clock(&self, message: &Message, send: &mut dyn FnMut(PortId, &Message)) {
        for to in &self.tempo.to {
            send(*to, message);
        }
    }

    /// What this event changes in our own clock.
    fn control_clock(
        &mut self,
        input: PortId,
        event: Event<'_>,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        if let Some(control) = &mut self.tempo_control
            && control.origin.device == input
            && control.origin.has_moved(event)
            && let Some(position) = control.origin.signal(event).and_then(|s| s.number())
        {
            self.tempo.set(control.beat(position.clamp(0.0, 1.0)));
        }
        if let Some(play) = &mut self.play
            && play.device == input
            && let Some(Signal::OnOff(true)) = play.signal(event)
            && !event.is_first()
        {
            let message = self.tempo.play();
            self.send_clock(&Message::RealTime(message), send);
            self.move_steps(message == RealTime::Start);
        }
    }

    fn send_settings(
        &mut self,
        wanted: impl Fn(&Settings) -> bool,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        for settings in self.settings.iter().filter(|settings| wanted(settings)) {
            for message in &settings.messages {
                self.tracker.mark(settings.to, message);
                send(settings.to, message);
            }
        }
    }

    /// Stops the motions of the active scene, and wakes those of the `selected`
    /// one.
    fn leave_scene(&mut self, selected: Option<usize>, send: &mut dyn FnMut(PortId, &Message)) {
        for index in 0..self.motions.len() {
            let motion = &mut self.motions[index];
            let scene = self.list[motion.flow].scene;
            if scene.is_some() && scene == selected {
                motion.wake();
                // The settings of another scene may have changed it.
                let reader = &mut self.list[motion.reader];
                reader.combined.iter_mut().for_each(|c| c.last = None);
                reader.forget();
            } else if scene.is_some() {
                motion.sleep();
                self.stop_motion(index, send);
            }
        }
        // The settings of another scene may have changed what these send.
        let variables = &self.variables;
        for flow in &mut self.list {
            if flow.scene.is_some() && flow.scene == selected && flow.reads_motion(variables) {
                flow.combined.iter_mut().for_each(|c| c.last = None);
                flow.forget();
            }
        }
        let setters = &self.setters;
        let scene = |motion: &Motion| setters[motion.flow].scene;
        for motion in &mut self.setter_motions {
            if scene(motion).is_some() && scene(motion) != selected {
                motion.sleep();
                motion.halt();
            }
        }
        self.settle(send);
        let setters = &self.setters;
        for motion in &mut self.setter_motions {
            if selected.is_some() && setters[motion.flow].scene == selected {
                motion.wake();
            }
        }
    }

    fn dispatch(
        &mut self,
        input: PortId,
        key: (u8, u8),
        event: Event<'_>,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        self.waiting.clear();
        self.served.clear();
        // These outputs receive no other clock.
        if matches!(event, Event::Midi(message) if is_clock(message)) {
            self.served.extend_from_slice(&self.tempo.to);
        }
        self.read_selectors(input, event);
        let mut selected = None;
        for trigger in &mut self.triggers {
            for (id, event) in &self.changed {
                selected = trigger.selected(*id, *event, self.scene).or(selected);
            }
            selected = trigger.selected(input, event, self.scene).or(selected);
        }
        if let Some(scene) = selected {
            self.select(scene, send);
        }
        self.control_clock(input, event, send);
        self.set_variables(0, Some((input, key, event)));
        self.relayed(send, |flows, send| {
            flows.run(0, Some((input, key, event)), send);
        });
        // A `delay` of 0 holds nothing back.
        self.resume(send);
    }

    /// The flows of the scene that has just begun react to everything. In the
    /// others, some only release what they still hold.
    fn wake(&mut self) {
        let flows = self.list.iter().enumerate();
        let active = flows.filter(|(_, flow)| flow.scene.is_none() || flow.scene == self.scene);
        let held = (self.tracker.keys())
            .chain(self.tracker.pedals())
            .chain(self.tracker.springs())
            .chain(self.agenda.keys())
            .chain(self.agenda.sources())
            .chain(self.arpeggiators.iter().flat_map(Arpeggiator::keys))
            .chain(self.motions.iter().flat_map(Motion::keys));
        let held = held.map(|source| source.flow);
        self.readers
            .wake(active.map(|(index, _)| index).chain(held));
    }

    /// Selecting the active scene again only sends its settings.
    fn select(&mut self, scene: usize, send: &mut dyn FnMut(PortId, &Message)) {
        self.because(Cause::Scene(scene), |flows| flows.change_scene(scene, send));
    }

    fn change_scene(&mut self, scene: usize, send: &mut dyn FnMut(PortId, &Message)) {
        let selected = Some(scene);
        if selected != self.scene {
            let flows = &self.list;
            let active = |flow: usize| flows[flow].scene.is_none_or(|s| Some(s) == selected);
            self.agenda.outdate(active);
            for arpeggiator in &mut self.arpeggiators {
                if !active(arpeggiator.flow) {
                    arpeggiator.sleep();
                }
            }
            // Before the settings of the new scene, which have the last word.
            self.relayed(send, |flows, send| flows.leave_scene(selected, send));
        }
        if selected != self.scene {
            self.scene = selected;
            self.wake();
        }
        self.send_settings(|settings| settings.scene == selected, send);
    }

    /// Runs the flows that send, once the scene and the variables are set. They
    /// read what has changed from the place `known`, then this event with its
    /// key.
    fn run(
        &mut self,
        known: usize,
        event: Option<(PortId, (u8, u8), Event<'_>)>,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        let current = self.scene;
        let first = event.is_some_and(|(.., event)| event.is_first());
        let changed = &self.changed[known..];
        let silent = self.silent;
        let active = |scene: Option<usize>| !silent && (scene.is_none() || scene == current);
        let (tracker, agenda) = (&mut self.tracker, &mut self.agenda);
        let arpeggiators = &mut self.arpeggiators;
        let motions = &mut self.motions;
        let beat = self.tempo.beat;
        let (served, waiting) = (&mut self.served, &mut self.waiting);
        // A key or pedal pressed in another scene is released there only.
        let elsewhere = |source: Source| {
            let is_from = event
                .is_some_and(|(input, key, _)| (source.input, source.key) == (input, key))
                || changed.iter().any(|(id, _)| *id == source.input);
            is_from && !active(self.list[source.flow].scene)
        };
        let key_elsewhere = (tracker.keys())
            .chain(agenda.keys())
            .chain(arpeggiators.iter().flat_map(Arpeggiator::keys))
            .chain(motions.iter().flat_map(Motion::keys))
            .any(elsewhere);
        let pedal_elsewhere = tracker.pedals().any(elsewhere);
        let given = event.map(|(input, _, event)| (input, event));
        let events = given.iter().chain(changed).copied();
        for index in self.readers.find(events) {
            crate::cost::add();
            let flow = &mut self.list[index];
            let active = active(flow.scene);
            // What it has just sent may not have come out yet.
            if active && !agenda.is_busy(index) {
                let to = flow.to;
                flow.align_next(|signal| match signal {
                    Signal::Midi(message) => in_use(tracker, to, &message)
                        .is_some_and(|(value, target)| target == Some(value)),
                    _ => false,
                });
            }
            let mut moved = false;
            flow.changed = 0;
            for (id, event) in given.iter().chain(changed) {
                moved |= flow.follow(*id, *event, active) == Change::Input;
            }
            if let Some(arpeggiator) = flow.arpeggiator
                && let arpeggiator = &mut arpeggiators[arpeggiator]
                && arpeggiator.flow == index
                && let Node::Arpeggiator(settings) = &flow.through[arpeggiator.node]
            {
                arpeggiator.set_hold(settings.hold);
            }
            if flow.combined.is_some() {
                let mut received = false;
                for (id, event) in given.iter().chain(changed) {
                    received |= flow.receive(*id, *event, active);
                }
                if moved || received {
                    let shared = Shared {
                        tracker,
                        served,
                        waiting,
                        first,
                    };
                    flow.send_combined(index, active, (agenda, beat), shared, send);
                }
                // A message that is not a value only goes through.
                if flow.head == 0 || received {
                    continue;
                }
            }
            // A flow that reads a selector or a signal gets its value instead.
            let device = flow.origin.device;
            let read = changed.iter().find(|(id, _)| *id == device);
            let read = read.map(|(id, value)| (*id, (0, 0), *value));
            let given = event.filter(|(input, ..)| *input == device);
            let Some((input, key, event)) = read.or(given) else {
                continue;
            };
            let delay = flow.next_delay(0, beat);
            if flow.origin.encoder.is_some() {
                if !active || !flow.origin.is_from(event) {
                    continue;
                }
                // What it has just sent may not have come out yet.
                if delay.is_none() || !agenda.is_busy(index) {
                    flow.align(tracker);
                }
            }
            // Noise must not fill the agenda, nor cross a border again and again.
            let has_borders = || flow.through.iter().any(Node::has_borders);
            if (delay.is_some() || flow.motion.is_some() || has_borders())
                && !flow.origin.has_moved(event)
            {
                continue;
            }
            let Some(signal) = flow.origin.signal(event) else {
                continue;
            };
            flow.press(!active || first);
            let converted = flow.convert(&signal);
            let is_value = matches!(converted, Converted::Value(_));
            // Only what becomes a value can become a press.
            let (signal, head, start) = match converted {
                Converted::Message if flow.head > 0 => (signal, 0, 0),
                Converted::Message => (signal, 0, flow.remade()),
                Converted::Value(None) => continue,
                Converted::Value(Some(value)) => (value, flow.head, flow.remade().max(flow.head)),
            };
            let mut remade = None;
            pass(&flow.through[head..start], signal, &mut |signal| {
                remade = Some(signal);
            });
            let Some(signal) = remade else { continue };
            let source = Source {
                input,
                flow: index,
                // All the messages move the same value.
                key: if is_value { (0, 0) } else { key },
                press: 0,
            };
            let mut place = delay.map(|(node, time)| Place::new(source, node, agenda.now, time));
            if let Event::Midi(Message::NoteOn { .. }) = event {
                flow.remember(key, true);
            }
            // The settings may have changed since the key was pressed, so its
            // notes are released as they were played.
            let released = match &signal {
                Signal::Midi(message) => match **message {
                    Message::NoteOff { velocity, .. } => Some(velocity),
                    _ => None,
                },
                Signal::OnOff(false) => Some(0),
                _ => None,
            };
            let mut arpeggiator = flow.arpeggiator.map(|index| &mut arpeggiators[index]);
            let mut motion = flow.motion.map(|index| &mut motions[index]);
            if let Some(velocity) = released
                && (place.is_some_and(|place| agenda.release(place, velocity))
                    || tracker.release_key(source, velocity, send)
                    || arpeggiator.as_mut().is_some_and(|a| a.release(source))
                    || motion.as_mut().is_some_and(|e| e.release(source)))
            {
                if let Event::Midi(Message::NoteOff { .. }) = event {
                    flow.remember(key, false);
                }
                continue;
            }
            // Its pressure, and its release in the flows where it plays nothing,
            // take the settings of its note on.
            let pressed = match event {
                Event::Midi(&Message::NoteOff { .. }) => Some(key),
                Event::Midi(&Message::PolyPressure { channel, note, .. }) => Some((channel, note)),
                _ => None,
            };
            // The reading and deadband of what is finer than most messages:
            // values that give the same one again are not sent.
            let fine = match event {
                // It has just changed, and may give several messages.
                _ if matches!(signal, Signal::Position(_) | Signal::OnOff(_)) => None,
                // These nodes only give what has changed.
                _ if flow
                    .through
                    .iter()
                    .chain(&flow.origin.chain)
                    .any(|node| node.memory().is_some()) =>
                {
                    None
                }
                Event::Raw { raw, deadband, .. } => Some((raw, deadband)),
                Event::Midi(Message::PitchBend { .. })
                | Event::Known(Message::PitchBend { .. })
                    if flow.origin.control.is_some() || is_value =>
                {
                    Some((0, 0))
                }
                _ => None,
            };
            if let Some(place) = &mut place {
                place.fine = fine.is_some();
            }
            if let Some(key) = pressed {
                flow.exchange(key);
            }
            let mode = if active { Mode::Send } else { Mode::Follow };
            let shared = Shared {
                tracker,
                served,
                waiting,
                first,
            };
            let only_passes = flow.head > 0 && !is_value;
            let (through, mut exit) = flow.exit(mode, source, shared);
            if only_passes {
                exit.combined = None;
            }
            exit.fine = fine;
            exit.motion = motion;
            exit.key_elsewhere = key_elsewhere;
            exit.pedal_elsewhere = pedal_elsewhere;
            exit.run((through, start), signal, arpeggiator, place, agenda, send);
            if let Some(key) = pressed {
                flow.exchange(key);
            }
            if released.is_some()
                && let Event::Midi(Message::NoteOff { .. }) = event
            {
                flow.remember(key, false);
            }
        }
    }

    /// Moves the motions that set a variable, sends what `delay` nodes held
    /// back and is now due, plays the steps of the arpeggios, then moves the other
    /// motions. A note ends before another begins.
    fn resume(&mut self, send: &mut dyn FnMut(PortId, &Message)) {
        loop {
            for index in 0..self.arpeggiators.len() {
                if let Some(ended) = self.arpeggiators[index].end(self.agenda.now) {
                    self.because(Cause::Arpeggiator, |flows| {
                        flows.relayed(send, |flows, send| flows.end_step(index, ended, send));
                    });
                }
            }
            // The motions say themselves which node moves them.
            let moved = self.does(Cause::Event, send, Self::move_setters)
                || self.does(Cause::Delay, send, Self::leave_delay)
                || self.does(Cause::Arpeggiator, send, Self::play_step)
                || self.does(Cause::Event, send, Self::move_motion);
            if !moved {
                return;
            }
        }
    }

    /// Does one of the things that are due, with what the signals pass on.
    /// `false` if there is none.
    fn does(
        &mut self,
        cause: Cause,
        send: &mut dyn FnMut(PortId, &Message),
        action: impl FnOnce(&mut Self, &mut dyn FnMut(PortId, &Message)) -> bool,
    ) -> bool {
        let mut done = false;
        self.because(cause, |flows| {
            flows.relayed(send, |flows, send| done = action(flows, send));
        });
        done
    }

    /// Goes on with the first event that is due. `false` if there is none.
    fn leave_delay(&mut self, send: &mut dyn FnMut(PortId, &Message)) -> bool {
        let Some(Entry { due, place, held }) = self.agenda.pop() else {
            return false;
        };
        let source = place.source;
        let flow = &mut self.list[source.flow];
        let active = flow.scene.is_none_or(|scene| Some(scene) == self.scene);
        let stale = place.stale || !active;
        let mut start = place.node + 1;
        let (mut place, mut held) = (place, held);
        if let Held::Pass(Signal::Midi(message)) = &held {
            let after = &flow.through[start..];
            let head = head(after);
            match convert(&after[..head], message) {
                Converted::Message => {}
                Converted::Value(None) => return true,
                Converted::Value(Some(value)) => {
                    held = Held::Pass(value);
                    place.source.key = (0, 0);
                    start += head;
                }
            }
        }
        let source = place.source;
        flow.press(stale);
        let next = flow
            .next_delay(place.node + 1, self.tempo.beat)
            .map(|(node, time)| Place {
                node,
                at: due,
                time,
                stale,
                ..place
            });
        let shared = Shared {
            tracker: &mut self.tracker,
            served: &mut self.served,
            waiting: &mut self.waiting,
            first: false,
        };
        let mode = if stale { Mode::Leave } else { Mode::Send };
        let mut arpeggiator = flow.arpeggiator.map(|index| &mut self.arpeggiators[index]);
        let motion = flow.motion.map(|index| &mut self.motions[index]);
        let (through, mut exit) = flow.exit(mode, source, shared);
        exit.motion = motion;
        exit.fine = place.fine.then_some((0, 0));
        let signal = match held {
            Held::Pass(signal) => signal,
            Held::Release { velocity, switch } => {
                if next.is_some_and(|next| self.agenda.release(next, velocity))
                    || exit.shared.tracker.release_key(source, velocity, send)
                    || arpeggiator.as_mut().is_some_and(|a| a.release(source))
                    || exit.motion.as_mut().is_some_and(|e| e.release(source))
                    || !switch
                {
                    return true;
                }
                // It may move something else than a note.
                Signal::OnOff(false)
            }
            Held::Rest { pedal, spring } => {
                exit.pedal_up = pedal;
                exit.at_rest = spring.map(|spring| (spring, 0));
                exit.finish(next, &mut self.agenda, send);
                return true;
            }
        };
        exit.run(
            (through, start),
            signal,
            arpeggiator,
            next,
            &mut self.agenda,
            send,
        );
        true
    }

    /// Plays the first step that is due. `false` if there is none.
    fn play_step(&mut self, send: &mut dyn FnMut(PortId, &Message)) -> bool {
        for index in 0..self.arpeggiators.len() {
            let arpeggiator = &mut self.arpeggiators[index];
            let (flow, node, input) = (arpeggiator.flow, arpeggiator.node, arpeggiator.port);
            let Node::Arpeggiator(settings) = self.list[flow].through[node] else {
                continue;
            };
            let Some(at) = arpeggiator.due(&settings, &self.tempo, self.agenda.now) else {
                continue;
            };
            // The clock may be faster than expected.
            if let Some((source, _)) = arpeggiator.cut() {
                self.end_step(index, (source, at), send);
            }
            let source = Source {
                input,
                flow,
                key: (0, 0),
                press: self.agenda.new_press(),
            };
            let arpeggiator = &mut self.arpeggiators[index];
            let chosen = arpeggiator.play(&settings, &self.tempo, at, source, &mut self.notes);
            let flow = &mut self.list[flow];
            let next = flow.next_delay(node + 1, self.tempo.beat);
            let next = next.map(|(node, time)| Place::new(source, node, at, time));
            for note in &self.notes[chosen] {
                let shared = Shared {
                    tracker: &mut self.tracker,
                    served: &mut self.served,
                    waiting: &mut self.waiting,
                    first: false,
                };
                let motion = flow.motion.map(|index| &mut self.motions[index]);
                let (through, mut exit) = flow.exit(Mode::Send, source, shared);
                exit.motion = motion;
                let signal = Signal::Midi(Cow::Owned(note.message()));
                let agenda = &mut self.agenda;
                exit.run((through, node + 1), signal, None, next, agenda, send);
            }
            return true;
        }
        false
    }

    /// Releases the notes of a step.
    fn end_step(
        &mut self,
        index: usize,
        (source, at): (Source, Duration),
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        let Arpeggiator { flow, node, .. } = self.arpeggiators[index];
        let delay = self.list[flow].next_delay(node + 1, self.tempo.beat);
        let place = delay.map(|(node, time)| Place::new(source, node, at, time));
        if place.is_some_and(|place| self.agenda.release(place, 0)) {
            return;
        }
        match self.list[flow].motion {
            Some(motion) => _ = self.motions[motion].release(source),
            None => _ = self.tracker.release_key(source, 0, send),
        }
    }

    /// When an arpeggio plays or ends a note, or a motion moves.
    fn next_step(&self) -> Option<Duration> {
        let arpeggiators = self.arpeggiators.iter();
        let steps = arpeggiators.filter_map(|a| a.next(&self.tempo));
        let motions = self.motions.iter();
        let moves = motions.filter_map(|m| m.next(self.list[m.flow].through.last()?));
        let motions = self.setter_motions.iter();
        let variables = motions.filter_map(|m| m.next(self.setters[m.flow].through.last()?));
        steps.chain(moves).chain(variables).min()
    }

    /// Moves the first motion that is due. `false` if there is none.
    fn move_motion(&mut self, send: &mut dyn FnMut(PortId, &Message)) -> bool {
        let now = self.agenda.now;
        for index in 0..self.motions.len() {
            let motion = &mut self.motions[index];
            let Some(node) = self.list[motion.flow].through.last() else {
                continue;
            };
            if !motion.is_due(node, now) {
                continue;
            }
            self.causes.set(Cause::of(node));
            if let Some(value) = motion.advance(node, &self.tempo, now) {
                self.give_value(index, value, send);
            }
            return true;
        }
        false
    }

    /// Runs the flow that reads a motion, as when a control moves.
    fn give_value(&mut self, index: usize, value: Value, send: &mut dyn FnMut(PortId, &Message)) {
        let Motion { reader, port, .. } = self.motions[index];
        let shared = Shared {
            tracker: &mut self.tracker,
            served: &mut self.served,
            waiting: &mut self.waiting,
            first: false,
        };
        let flow = &mut self.list[reader];
        if flow.receive(port, Event::Set(value), true) {
            let time = (&mut self.agenda, self.tempo.beat);
            flow.send_combined(reader, true, time, shared, send);
        }
    }

    /// Puts a motion back to 0 at once. A `smooth` lets go of what it holds.
    fn stop_motion(&mut self, index: usize, send: &mut dyn FnMut(PortId, &Message)) {
        if self.motions[index].stop() {
            match self.motions[index].rest() {
                Some(rest) => self.give_value(index, rest, send),
                None => self.unplug(self.motions[index].port, send),
            }
        }
    }

    /// Stops the motions that only `input` held.
    fn release_motions(&mut self, input: PortId, send: &mut dyn FnMut(PortId, &Message)) {
        for index in 0..self.motions.len() {
            if self.motions[index].forget(input) {
                self.stop_motion(index, send);
            }
        }
    }

    /// The clock has started, stopped or moved: so do the steps.
    fn move_steps(&mut self, started: bool) {
        for arpeggiator in &mut self.arpeggiators {
            let node = &self.list[arpeggiator.flow].through[arpeggiator.node];
            if let Node::Arpeggiator(settings) = node {
                arpeggiator.follow(settings, &self.tempo, self.agenda.now, started);
            }
        }
    }
}

/// Makes the arpeggiators of the flows, whose ids begin at `first`.
fn arpeggiators(flows: &mut [Flow], first: usize) -> Vec<Arpeggiator> {
    let mut list = Vec::new();
    // What the flows that share one have in common.
    let mut shared = Vec::new();
    for (index, flow) in flows.iter_mut().enumerate() {
        let mut nodes = flow.through.iter().enumerate();
        let found = nodes.find_map(|(i, node)| match node {
            Node::Arpeggiator(settings) => Some((i, settings.id)),
            _ => None,
        });
        let Some((node, id)) = found else { continue };
        let known = shared.iter().position(|other| *other == (id, flow.to));
        flow.arpeggiator = Some(known.unwrap_or_else(|| {
            let port = PortId(first + list.len());
            list.push(Arpeggiator::new(index, node, port, id));
            shared.push((id, flow.to));
            list.len() - 1
        }));
    }
    list
}

/// Cuts each flow that makes a motion after the node that does. The first part
/// moves the value, and the second one, placed after all those that share it,
/// reads it as a control. The ids of these controls begin at `first`, and `scene`
/// is the active one.
fn motions(flows: &mut Vec<Flow>, first: usize, scene: Option<usize>) -> Vec<Motion> {
    let mut list: Vec<Motion> = Vec::new();
    // The second part of the last one, and what the flows that share it have in
    // common.
    let mut last: Option<((usize, PortId), Flow)> = None;
    let mut cut = Vec::with_capacity(flows.len());
    for mut flow in flows.drain(..) {
        let mut nodes = flow.through.iter().enumerate();
        let found = nodes.find_map(|(i, node)| Some((i, (Motion::id(node)?, flow.to))));
        // Those that share one follow one another.
        let shared = last.as_ref().map(|(shared, _)| *shared);
        let known = shared.is_some() && shared == found.map(|(_, shared)| shared);
        if !known && let Some((_, reader)) = last.take() {
            cut.push(reader);
        }
        if let Some((node, shared)) = found {
            let port = PortId(first + list.len() - usize::from(known));
            let active = flow.scene.is_none() || flow.scene == scene;
            if let Some(motion) = Motion::new(&flow.through[node], cut.len(), port, active) {
                let reader = flow.cut(node, (port, motion.rest()));
                if !known {
                    last = Some((shared, reader));
                    list.push(motion);
                }
            }
            flow.motion = Some(list.len() - 1);
        }
        cut.push(flow);
    }
    cut.extend(last.map(|(_, reader)| reader));
    for motion in &mut list {
        let reads = |flow: &Flow| flow.origin.device == motion.port;
        motion.reader = cut.iter().position(reads).unwrap_or(motion.flow);
    }
    *flows = cut;
    list
}

/// What `from_` nodes make of a message.
enum Converted {
    /// None of them reads it: it goes on, through all the nodes.
    Message,
    /// A value, unless another node has stopped it.
    Value(Option<Signal<'static>>),
}

/// How many of these nodes come before the value of their `from_` nodes: up to
/// the last one, or to what interrupts the way.
fn head(nodes: &[Node]) -> usize {
    let interrupts = |node: &Node| {
        node.is_combined()
            || matches!(node, Node::Delay { .. } | Node::Arpeggiator(_))
            || Motion::id(node).is_some()
    };
    let nodes = nodes.iter().take_while(|node| !interrupts(node));
    let last = nodes.enumerate().filter(|(_, node)| node.reads_messages());
    last.last().map_or(0, |(i, _)| i + 1)
}

/// Runs the nodes of a [`head`], if they make a value of this message.
fn convert(head: &[Node], message: &Message) -> Converted {
    if head.is_empty() {
        return Converted::Message;
    }
    let run = |give: &mut dyn FnMut(Signal<'_>)| {
        pass(head, Signal::Midi(Cow::Borrowed(message)), &mut |signal| {
            if !matches!(signal, Signal::Midi(_)) {
                give(signal);
            }
        });
    };
    let mut is_value = false;
    let probe = Probe::new(head);
    run(&mut |_| is_value = true);
    drop(probe);
    if !is_value {
        return Converted::Message;
    }
    let mut value = None;
    run(&mut |signal| value = Some(signal.into_owned()));
    Converted::Value(value)
}

fn set_mode(nodes: &[Node], mode: Recall) {
    for memory in nodes.iter().filter_map(Node::memory) {
        memory.set_mode(mode);
    }
}

/// While it exists, these nodes say what they would give, and remember nothing.
struct Probe<'a>(&'a [Node]);

impl<'a> Probe<'a> {
    fn new(nodes: &'a [Node]) -> Self {
        set_mode(nodes, Recall::Probe);
        Self(nodes)
    }
}

impl Drop for Probe<'_> {
    fn drop(&mut self) {
        set_mode(self.0, Recall::New);
    }
}

/// The value of a message that leaves one in use on an output, and this one.
fn in_use(tracker: &Tracker, to: PortId, message: &Message) -> Option<(u8, Option<u8>)> {
    match *message {
        Message::ControlChange {
            channel,
            number,
            value,
        } => Some((value, tracker.controller(to, channel, number))),
        Message::ProgramChange { channel, number } => Some((number, tracker.program(to, channel))),
        _ => None,
    }
}

/// What becomes of the messages that come out of a flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Send,
    /// The scene is not active: the flow only keeps up with the controls.
    Follow,
    /// They were held back when the scene changed: only notes are sent.
    Leave,
}

/// What the flows have in common to send a message.
struct Shared<'a> {
    tracker: &'a mut Tracker,
    served: &'a mut Vec<PortId>,
    waiting: &'a mut Vec<Waiting>,
    /// What the event gives is not a press, as for [`Event::Raw`].
    first: bool,
}

/// Checks what comes out of a flow before it is sent.
struct Exit<'a> {
    mode: Mode,
    source: Source,
    to: PortId,
    ends: [Option<i16>; 2],
    /// For what is finer than most messages: its reading and its deadband.
    fine: Option<(u16, u16)>,
    encoder: bool,
    in_scene: bool,
    /// The key or the pedal is held by another scene.
    key_elsewhere: bool,
    pedal_elsewhere: bool,
    last: &'a mut Option<(u16, i16)>,
    /// The last message of a calculation.
    combined: Option<&'a mut Option<Message>>,
    pickup: Option<&'a mut Pickup>,
    /// What the control has just let go, even if no message says so.
    pedal_up: bool,
    at_rest: Option<(Spring, i16)>,
    /// What comes out goes to it instead.
    motion: Option<&'a mut Motion>,
    /// A node turns presses into releases, or makes one of either: what the
    /// control does is not enough to know which notes to release.
    remakes: bool,
    shared: Shared<'a>,
}

impl Exit<'_> {
    /// Runs the nodes from a position, as far as `delay` if the flow has one.
    /// The notes stop at the `arpeggiator` in between.
    fn run(
        mut self,
        (through, start): (&[Node], usize),
        signal: Signal<'_>,
        arpeggiator: Option<&mut Arpeggiator>,
        delay: Option<Place>,
        agenda: &mut Agenda,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        let first = self.shared.first;
        let (source, holds) = (self.source, self.mode == Mode::Send && !first);
        match &signal {
            Signal::Midi(message) => {
                self.pedal_up = is_pedal_up(message);
                // The pitch bend or aftertouch that is back to 0.
                self.at_rest = Spring::of(message);
            }
            Signal::OnOff(closed) if !through[start..].iter().any(Node::remakes_presses) => {
                self.pedal_up = !closed;
            }
            _ => {}
        }
        let Some(place) = delay.filter(|_| self.mode != Mode::Follow) else {
            pass_others(
                through,
                start..through.len(),
                signal,
                (arpeggiator, source, holds),
                &mut |signal| {
                    self.give(&signal, send);
                },
            );
            return self.finish(delay, agenda, send);
        };
        let mut held = false;
        pass_others(
            through,
            start..place.node,
            signal,
            (arpeggiator, source, holds),
            &mut |signal| {
                match &signal {
                    // The clock cannot wait: another flow may bring it at once.
                    Signal::Midi(message) if message.channel().is_none() => {
                        self.give(&signal, send)
                    }
                    Signal::Midi(message) if self.is_useless(message) => {}
                    _ if first && node::is_press(&signal) => {}
                    _ => {
                        held = true;
                        agenda.hold(place, signal.into_owned());
                    }
                }
            },
        );
        // What is held will do it.
        if !held {
            self.finish(delay, agenda, send);
        }
    }

    fn give(&mut self, signal: &Signal<'_>, send: &mut dyn FnMut(PortId, &Message)) {
        if self.shared.first && node::is_press(signal) {
            return;
        }
        if let Some(motion) = &mut self.motion {
            if self.mode == Mode::Send {
                motion.take(self.source, signal);
            }
            return;
        }
        // Only MIDI reaches an output: a valid configuration leaves nothing
        // else.
        let Signal::Midi(message) = signal else {
            return;
        };
        let message = &**message;
        // The settings may have changed since its notes began.
        if self.remakes && node::is_release(signal) {
            // The same note can begin again.
            if let Some(last) = &mut self.combined {
                **last = None;
            }
            return self.shared.tracker.release_presses(self.source, send);
        }
        if self.mode != Mode::Leave && self.is_repeated(message) {
            return;
        }
        self.pedal_up |= is_pedal_up(message);
        self.at_rest = Spring::of(message).or(self.at_rest);
        if self.mode != Mode::Leave && self.must_wait(message) {
            return;
        }
        let note = matches!(message, Message::NoteOn { .. } | Message::NoteOff { .. });
        if self.mode == Mode::Follow
            || self.mode == Mode::Leave && !note
            || self.is_useless(message)
        {
            return;
        }
        // No node changes a message without a channel. A second copy from another
        // flow would double the speed of a clock.
        if message.channel().is_none() {
            if self.shared.served.contains(&self.to) {
                return;
            }
            self.shared.served.push(self.to);
        }
        if self.shared.tracker.record(self.to, self.source, message) {
            send(self.to, message);
        }
    }

    /// Whether a control gives the same value again, or only its noise.
    fn is_repeated(&mut self, message: &Message) -> bool {
        if let Some(last) = &mut self.combined {
            if last.as_ref() == Some(message) {
                return true;
            }
            **last = Some(message.clone());
        }
        let Some(value) = control_value(message) else {
            return false;
        };
        if let Some((raw, deadband)) = self.fine {
            if let Some((last_raw, last_value)) = *self.last {
                let moved = raw.abs_diff(last_raw) >= deadband;
                // The ends and the centre of a pitch bend stay reachable.
                let centred = matches!(message, Message::PitchBend { value: 0, .. });
                let exempt = centred || self.ends.contains(&Some(value));
                if value == last_value || !(moved || exempt) {
                    return true;
                }
            }
            *self.last = Some((raw, value));
        }
        // Clicks that change nothing, such as those beyond the ends.
        if self.encoder {
            let known = if let Message::ControlChange {
                channel, number, ..
            } = *message
            {
                let known = self.shared.tracker.controller(self.to, channel, number);
                known.map(i16::from)
            } else {
                self.last.replace((0, value)).map(|(_, value)| value)
            };
            return known == Some(value);
        }
        false
    }

    /// Whether `pickup` holds a CC back.
    fn must_wait(&mut self, message: &Message) -> bool {
        let Some(pickup) = &mut self.pickup else {
            return false;
        };
        let Message::ControlChange {
            channel,
            number,
            value,
        } = *message
        else {
            return false;
        };
        let target = self.shared.tracker.controller(self.to, channel, number);
        if pickup.reaches(value, target) || self.mode == Mode::Follow {
            pickup.waiting = None;
            return false;
        }
        if let Some(target) = target
            && pickup.waiting.replace(target) != Some(target)
            // Several may come out of a `delay` before they are reported.
            && self.shared.waiting.len() < self.shared.waiting.capacity()
        {
            self.shared.waiting.push(Waiting {
                input: pickup.input,
                target: Message::ControlChange {
                    channel,
                    number,
                    value: target,
                },
                value,
            });
        }
        true
    }

    /// Whether another scene holds what this releases. This flow does not, or it
    /// would be released.
    fn is_useless(&self, message: &Message) -> bool {
        let source = self.source;
        self.in_scene
            && match message {
                Message::NoteOff { .. } => self.key_elsewhere,
                _ if is_pedal_up(message) => {
                    let tracker = &self.shared.tracker;
                    self.pedal_elsewhere && !tracker.holds_pedal(source)
                }
                _ => false,
            }
    }

    /// Releases the pedal, the pitch bend or the aftertouch that the control
    /// held elsewhere, because a setting such as the channel has changed. A
    /// `delay` holds this back too.
    fn finish(
        self,
        delay: Option<Place>,
        agenda: &mut Agenda,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        let (tracker, source) = (self.shared.tracker, self.source);
        let spring = self.at_rest.filter(|(_, value)| *value == 0);
        let spring = spring.map(|(spring, _)| spring);
        if !self.pedal_up && spring.is_none() {
            return;
        }
        if let Some(place) = delay {
            if tracker.holds(source) || agenda.is_busy(source.flow) {
                agenda.rest(place, self.pedal_up, spring);
            }
            return;
        }
        if self.pedal_up {
            tracker.release_pedal(source, send);
        }
        if let Some(spring) = spring {
            tracker.release_spring(spring, source, send);
        }
    }
}

const fn is_pedal_up(message: &Message) -> bool {
    matches!(message, Message::ControlChange { number: SUSTAIN, value, .. } if *value < 64)
}

/// The value of a message that a control moves.
fn control_value(message: &Message) -> Option<i16> {
    match message {
        Message::ControlChange { value, .. } | Message::ChannelPressure { value, .. } => {
            Some((*value).into())
        }
        Message::PitchBend { value, .. } => Some(*value),
        _ => None,
    }
}

/// Runs a flow that combines several inputs, with their current values.
fn calculate(through: &[Node], first: Option<Value>, give: &mut dyn FnMut(Signal<'_>)) {
    if let Some(first) = first {
        return pass(through, first.into(), give);
    }
    // The nodes before the first calculation have nothing to work on.
    for (i, node) in through.iter().enumerate() {
        let Node::Combine {
            operation,
            with,
            bipolar,
        } = node
        else {
            continue;
        };
        match node::combine(*operation, None, with) {
            Some(value) => {
                return pass(&through[i + 1..], Signal::numeric(value, *bipolar), give);
            }
            None if *operation == Operation::Diff => return,
            None => {}
        }
    }
}

/// What tells apart the keys, pedals and buttons of one device: the channel, and
/// the note or controller number.
fn key(message: &Message) -> (u8, u8) {
    match *message {
        Message::NoteOn { channel, note, .. } | Message::NoteOff { channel, note, .. } => {
            (channel, note)
        }
        Message::ControlChange {
            channel, number, ..
        } => (channel, number),
        _ => (message.channel().unwrap_or(0), 0),
    }
}

/// The clock, and what goes with it: Start, Continue, Stop and the position in
/// the song.
fn is_clock(message: &Message) -> bool {
    node::type_of(message) == Some(MessageType::Clock)
}

/// Only MIDI reaches an output: a valid configuration leaves nothing else.
fn run<'a>(through: &[Node], signal: Signal<'a>, send: &mut dyn FnMut(&Message)) {
    pass(through, signal, &mut |signal| {
        if let Signal::Midi(message) = signal {
            send(&message);
        }
    });
}

/// Gives what comes out of the last node.
fn pass<'a>(through: &[Node], signal: Signal<'a>, give: &mut dyn FnMut(Signal<'a>)) {
    match through.split_first() {
        Some((first, rest)) => node::apply(first, signal, &mut |signal| pass(rest, signal, give)),
        None => give(signal),
    }
}

/// Runs these nodes. The notes that reach the arpeggiator go no further: it
/// takes them for `source`, or only their releases unless it `holds`.
fn pass_others<'a>(
    through: &[Node],
    nodes: Range<usize>,
    signal: Signal<'a>,
    (arpeggiator, source, holds): (Option<&mut Arpeggiator>, Source, bool),
    give: &mut dyn FnMut(Signal<'a>),
) {
    let Some(arpeggiator) = arpeggiator.filter(|a| nodes.contains(&a.node)) else {
        return pass(&through[nodes], signal, give);
    };
    let node = arpeggiator.node;
    pass(
        &through[nodes.start..node],
        signal,
        &mut |signal| match &signal {
            Signal::Midi(message)
                if matches!(**message, Message::NoteOn { .. } | Message::NoteOff { .. }) =>
            {
                match **message {
                    Message::NoteOff { .. } => {
                        arpeggiator.release(source);
                    }
                    _ if holds => arpeggiator.take(source, message),
                    _ => {}
                }
            }
            _ => pass(&through[node + 1..nodes.end], signal, give),
        },
    );
}

/// The value that a flow gives to a variable of the type of `last`.
fn converted(signal: &Signal<'_>, last: Value) -> Value {
    match (last, signal) {
        (Value::Bipolar(_), Signal::Bipolar(value)) => Value::Bipolar(*value),
        (Value::OnOff(_), Signal::OnOff(on)) => Value::OnOff(*on),
        (Value::Position(_), Signal::Position(position)) => Value::Position(*position),
        (Value::Duration(_), Signal::Duration(duration)) => Value::Duration(*duration),
        (Value::Number(_), signal) => signal.number().map_or(last, Value::Number),
        _ => last,
    }
}

/// How far apart two values of the same type are, when a beat lasts `beat`.
fn distance(value: Value, target: Value, beat: Duration) -> Option<f64> {
    Some(match (value, target) {
        (Value::Number(value), Value::Number(target))
        | (Value::Bipolar(value), Value::Bipolar(target)) => (value - target).abs(),
        (Value::Position(value), Value::Position(target)) => value.abs_diff(target).into(),
        (Value::OnOff(value), Value::OnOff(target)) => f64::from(value != target),
        (Value::Duration(value), Value::Duration(target)) => {
            value.at(beat).abs_diff(target.at(beat)).as_secs_f64()
        }
        _ => return None,
    })
}

/// The value within the limits of its type.
const fn limited(value: Value) -> Value {
    match value {
        Value::Number(value) => Value::Number(value.clamp(0.0, 1.0)),
        Value::Bipolar(value) => Value::Bipolar(value.clamp(-1.0, 1.0)),
        value => value,
    }
}
