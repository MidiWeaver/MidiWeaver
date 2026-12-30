//! Sends what comes from each input along the flows of the setup, and keeps
//! track of the notes that are held down.
//!
//! Time is given by the caller, as a duration since any fixed origin.

use std::borrow::Cow;
use std::time::Duration;

use crate::config::{
    self, Config, Control, ControlMessage, Input, Node, Operation, Reads, Relative, Setting, Slot,
};
use crate::midi::Message;
use crate::node::{self, Signal};
use crate::notes::{SUSTAIN, Source, Spring, Tracker};
use crate::switch::Switch;
use crate::value::Value;

/// Position of an input or output name in alphabetical order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    /// The switch that triggers panic.
    panic: Option<PortId>,
    flows: Flows,
}

#[derive(Debug)]
enum Kind {
    Midi,
    /// Its value comes with the messages of a MIDI input.
    Control,
    Adc {
        deadband: u16,
    },
    Switch(Switch),
    Encoder,
}

#[derive(Debug)]
struct Flows {
    selectors: Vec<Selector>,
    /// The active scene.
    scene: Option<usize>,
    triggers: Vec<Trigger>,
    list: Vec<Flow>,
    /// The flows that set a parameter. They run before those of `list`.
    setters: Vec<Flow>,
    params: Params,
    /// The selectors and parameters that the event being handled changes.
    changed: Vec<(PortId, Event<'static>)>,
    settings: Vec<Settings>,
    tracker: Tracker,
    /// The outputs that have received the message being handled, if it has no
    /// channel.
    served: Vec<PortId>,
    /// Since the last call of [`Router::take_waiting`].
    waiting: Vec<Waiting>,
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

/// What an output receives when a scene starts, or when it is connected.
#[derive(Debug)]
struct Settings {
    /// `None` for those that do not depend on the scene.
    scene: Option<usize>,
    to: PortId,
    messages: Vec<Message>,
}

/// The parameters that flows set.
#[derive(Debug)]
struct Params {
    /// The id of the first one. They come after those of the selectors.
    first: usize,
    values: Vec<Value>,
    /// The flow of `setters` that moved each of them last.
    movers: Vec<Option<usize>>,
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
    /// Comes after those of the inputs. Flows and settings read it as a device.
    id: PortId,
    /// With the position that each selects.
    buttons: Vec<(Origin, u8)>,
    /// The position that the event being handled selects.
    pressed: Option<u8>,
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
    live: Vec<Live>,
    /// An output, or for a setter the id of its parameter.
    to: PortId,
    /// Values sent with the potentiometer at both ends, exempt from the
    /// deadband.
    ends: [Option<i16>; 2],
    /// Raw reading and value of the last message sent for a potentiometer or a pitch
    /// bend, or that would have been sent if the scene were active.
    last: Option<(u16, i16)>,
    /// For a flow that combines several inputs, or that sets a parameter.
    combined: Option<Combined>,
    pressed: Pressed,
    /// Only for a control with `pickup` that is not combined with others.
    pickup: Option<Pickup>,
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
#[derive(Debug)]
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
}

/// An encoder has no position of its own: this one belongs to what it moves.
/// That of a selector is the state of its [`Origin`].
#[derive(Debug)]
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
    /// A potentiometer reading.
    Raw {
        raw: u16,
        deadband: u16,
    },
    Switch(bool),
    /// The clicks of an encoder wired to the Pi.
    Turn(i16),
    /// A button of a [`Selector`] was pressed, or a flow set a parameter.
    Set(Value),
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
                    device: PortId(inputs.len() + group),
                    control: None,
                    positions,
                    state: None,
                    raw: None,
                    encoder: None,
                });
            }
            let mut encoder = None;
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
            Some(Origin {
                device: input_id(device)?,
                control,
                positions,
                state: None,
                raw: None,
                encoder,
            })
        };

        let first_param = inputs.len() + groups.len();
        let new_flow = |flow: &config::Flow, to: PortId| {
            let from = flow.from.as_str();
            let origin = find_origin(from, flow.positions)?;
            let live = flow.live.iter().filter_map(|live| {
                let positions = live.options.as_ref().map(Vec::len);
                let positions = positions.and_then(|n| n.try_into().ok());
                let mut origin = match &live.control {
                    Control::Input(name) => find_origin(name, positions)?,
                    Control::Param(param) => Origin {
                        device: PortId(first_param + param),
                        control: None,
                        positions,
                        state: None,
                        raw: None,
                        encoder: None,
                    },
                };
                origin.start(live.start);
                Some(Live {
                    origin,
                    node: live.node,
                    slot: live.slot,
                    options: live.options.clone(),
                })
            });
            let mut flow = Flow {
                scene: flow.scene,
                origin,
                live: live.collect(),
                through: flow.through.clone(),
                to,
                ends: [None; 2],
                last: None,
                combined: flow
                    .through
                    .iter()
                    .any(Node::is_combined)
                    .then(Combined::default),
                pressed: Pressed::default(),
                pickup: None,
            };
            if flow.combined.is_none()
                && let Some(Input::Adc { pickup: true, .. } | Input::Control { pickup: true, .. }) =
                    config.hardware.inputs.get(from)
                && let Some(input) = input_id(from)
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
        let list = list.collect();
        let setters = config.setup.setters.iter().filter_map(|setter| {
            let mut flow = new_flow(&setter.flow, PortId(first_param + setter.param))?;
            flow.combined.get_or_insert_default();
            flow.pickup = None;
            Some(flow)
        });
        let setters: Vec<Flow> = setters.collect();
        let triggers = config.setup.triggers.iter().filter_map(|trigger| {
            let positions = trigger.scenes.len().try_into().ok();
            Some(Trigger {
                origin: find_origin(&trigger.control, positions)?,
                scenes: trigger.scenes.clone(),
            })
        });
        let triggers = triggers.collect();
        let selectors = groups.iter().enumerate().map(|(i, group)| {
            let buttons = group.buttons.iter();
            Selector {
                id: PortId(inputs.len() + i),
                buttons: buttons
                    .filter_map(|(name, position)| Some((find_origin(name, None)?, *position)))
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
        let panic = config.hardware.panic.as_deref().and_then(input_id);
        Self {
            flows: Flows {
                selectors,
                scene: config.setup.start,
                triggers,
                list,
                // Each may change once for an event.
                changed: Vec::with_capacity(groups.len() + setters.len()),
                setters,
                params: Params {
                    first: first_param,
                    values: config.setup.params.clone(),
                    movers: vec![None; config.setup.params.len()],
                },
                settings,
                tracker: Tracker::new(outputs.len()),
                served: Vec::with_capacity(outputs.len()),
                waiting: Vec::with_capacity(config.setup.flows.len()),
            },
            inputs,
            outputs,
            panic,
        }
    }

    #[must_use]
    pub fn input(&self, name: &str) -> Option<PortId> {
        self.inputs.iter().position(|(n, _)| n == name).map(PortId)
    }

    #[must_use]
    pub fn output(&self, name: &str) -> Option<PortId> {
        self.outputs.iter().position(|n| n == name).map(PortId)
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
        let key = match *message {
            Message::NoteOn { channel, note, .. } | Message::NoteOff { channel, note, .. } => {
                (channel, note)
            }
            // Tells apart the pedals and buttons of one device.
            Message::ControlChange {
                channel, number, ..
            } => (channel, number),
            _ => (message.channel().unwrap_or(0), 0),
        };
        self.flows
            .dispatch(input, key, Event::Midi(message), &mut send);
    }

    /// A reading of a potentiometer, 0 to 1023.
    pub fn adc(&mut self, input: PortId, raw: u16, mut send: impl FnMut(PortId, &Message)) {
        let Some((_, Kind::Adc { deadband })) = self.inputs.get(input.0) else {
            return;
        };
        let event = Event::Raw {
            raw: raw.min(ADC_MAX),
            deadband: *deadband,
        };
        self.flows.dispatch(input, (0, 0), event, &mut send);
    }

    /// Sends its settings to an output that has just been connected: those that
    /// do not depend on the scene, then those of the active one.
    pub fn connected(&mut self, output: PortId, mut send: impl FnMut(PortId, &Message)) {
        self.flows.tracker.forget_values(output);
        let scene = self.flows.scene;
        self.flows.send_settings(
            |settings| {
                settings.to == output && (settings.scene.is_none() || settings.scene == scene)
            },
            &mut send,
        );
    }

    /// The controls that have begun to wait during the last event, to report
    /// them.
    pub fn take_waiting(&mut self) -> impl Iterator<Item = Waiting> {
        self.flows.waiting.drain(..)
    }

    /// The state of a switch at startup: nothing is sent, but the settings that
    /// follow it take its state, and so do the calculations.
    pub fn init_switch(&mut self, input: PortId, closed: bool) {
        if let Some((_, Kind::Switch(switch))) = self.inputs.get_mut(input.0) {
            switch.reset(closed);
            self.flows.read_selectors(input, Event::Switch(closed));
            self.flows.set_params(input, Event::Switch(closed));
            for flow in &mut self.flows.list {
                flow.follow(input, Event::Switch(closed), true);
                for (id, event) in &self.flows.changed {
                    flow.follow(*id, *event, true);
                }
                flow.receive(input, Event::Switch(closed), true);
            }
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
            self.flows
                .dispatch(input, (0, 0), Event::Turn(clicks), &mut send);
        }
    }

    /// When [`Self::poll`] must next be called.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Duration> {
        self.inputs
            .iter()
            .filter_map(|(_, kind)| match kind {
                Kind::Switch(switch) => switch.deadline(),
                _ => None,
            })
            .min()
    }

    /// Reports the switches that changed while they were being debounced.
    pub fn poll(&mut self, now: Duration, mut send: impl FnMut(PortId, &Message)) {
        for index in 0..self.inputs.len() {
            if let Kind::Switch(switch) = &mut self.inputs[index].1
                && let Some(closed) = switch.expire(now)
            {
                self.switched(PortId(index), closed, &mut send);
            }
        }
    }

    fn switched(&mut self, input: PortId, closed: bool, send: &mut dyn FnMut(PortId, &Message)) {
        if closed && self.panic == Some(input) {
            self.flows.panic(send);
        }
        self.flows
            .dispatch(input, (0, 0), Event::Switch(closed), send);
    }

    /// Releases the notes, pedals, pitch bends and aftertouch that `input`
    /// holds, when its device is unplugged.
    pub fn unplug(&mut self, input: PortId, mut send: impl FnMut(PortId, &Message)) {
        self.flows.tracker.release(input, &mut send);
        for flow in &mut self.flows.list {
            if flow.origin.device == input {
                flow.pressed.values.fill(None);
                flow.rest();
                // A pitch bend that was reset here must be able to come back.
                flow.last = None;
                // It may be turned while it is unplugged.
                if let Some(pickup) = &mut flow.pickup {
                    pickup.last = None;
                }
            }
            if flow.origin.device == input
                && let Some(combined) = &mut flow.combined
            {
                // A pedal that was released here must be able to go down again.
                combined.last = None;
            }
        }
        // Its buttons may be in another state when it comes back.
        let flows = self.flows.list.iter_mut().chain(&mut self.flows.setters);
        let flows = flows.map(|flow| &mut flow.origin);
        let triggers = self.flows.triggers.iter_mut();
        let selectors = self.flows.selectors.iter_mut();
        let buttons = selectors.flat_map(|selector| &mut selector.buttons);
        for origin in flows
            .chain(triggers.map(|trigger| &mut trigger.origin))
            .chain(buttons.map(|(origin, _)| origin))
        {
            // An encoder has no state of its own.
            if origin.device == input && origin.encoder.is_none() {
                origin.state = None;
            }
        }
    }

    /// Releases every note, pitch bend and aftertouch, then resets sustain and
    /// sounding notes on every channel used since startup. Also meant to run when the engine stops.
    pub fn panic(&mut self, mut send: impl FnMut(PortId, &Message)) {
        self.flows.panic(&mut send);
    }
}

impl Selector {
    fn read(&mut self, input: PortId, event: Event<'_>) {
        self.pressed = None;
        for (origin, position) in &mut self.buttons {
            if origin.device == input && matches!(origin.signal(event), Some(Signal::OnOff(true))) {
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
            {
                self.origin.state = Some(place);
            }
        }
        match self.origin.signal(event)? {
            Signal::Position(position) => self.scenes.get(usize::from(position)).copied(),
            Signal::OnOff(true) => self.scenes.first().copied(),
            _ => None,
        }
    }
}

impl Flow {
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
            let node = &mut self.through[live.node];
            if let (Signal::Position(position), Some(options)) = (&signal, &live.options) {
                node.set(live.slot, &options[usize::from(*position)]);
            } else if let Signal::Bipolar(number) = signal {
                node.set(live.slot, &Setting::Number(number));
            } else if let Some(number) = signal.number() {
                node.set(live.slot, &Setting::Number(number));
            }
        }
        if change != Change::Nothing {
            self.update_ends();
        }
        change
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
        combined.first = match self.origin.signal(event) {
            Some(Signal::Bipolar(value)) => Some(Value::Bipolar(value)),
            Some(Signal::Position(position)) => Some(Value::Position(position)),
            Some(signal) => signal.number().map(Value::Number),
            None => return false,
        };
        true
    }

    /// Runs a flow that combines several inputs, with their current values.
    fn calculate(&self, give: &mut dyn FnMut(Signal<'_>)) {
        let first = self.combined.as_ref().and_then(|combined| combined.first);
        if let Some(first) = first {
            let signal = match first {
                Value::Number(value) => Signal::Number(value),
                Value::Bipolar(value) => Signal::Bipolar(value),
                Value::Position(position) => Signal::Position(position),
            };
            return pass(&self.through, signal, give);
        }
        // The nodes before the first calculation have nothing to work on.
        for (i, node) in self.through.iter().enumerate() {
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
                    return pass(
                        &self.through[i + 1..],
                        Signal::numeric(value, *bipolar),
                        give,
                    );
                }
                None if *operation == Operation::Diff => return,
                None => {}
            }
        }
    }

    /// Sends the result of the calculation if it has changed. What positions
    /// give is always sent: they only move when they change, and a bank has no
    /// effect without its program.
    fn send_combined(
        &mut self,
        index: usize,
        active: bool,
        tracker: &mut Tracker,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        let last = self.combined.as_mut().and_then(|c| c.last.take());
        let positions = self.origin.positions.is_some();
        let to = self.to;
        // Whichever input moves, the flow holds the pedal in the same way.
        let source = Source {
            input: self.origin.device,
            flow: index,
            key: self.origin.key(),
        };
        let mut new = None;
        self.calculate(&mut |signal| {
            let Signal::Midi(message) = &signal else {
                return;
            };
            let message = &**message;
            if !positions && last.as_ref() == Some(message) {
                return;
            }
            if active && tracker.record(to, source, message) {
                send(to, message);
            }
            if is_pedal_up(message) {
                tracker.release_pedal(source, send);
            }
            if let Some((spring, 0)) = Spring::of(message) {
                tracker.release_spring(spring, source, send);
            }
            new = Some(message.clone());
        });
        if let Some(combined) = &mut self.combined {
            combined.last = new.or(last);
        }
    }

    /// Makes an encoder start from the value in use, wherever it came from: the
    /// position that gives this value, or the nearest one.
    fn align(&mut self, tracker: &Tracker) {
        let (to, through) = (self.to, &self.through);
        if let Some(positions) = self.origin.positions {
            let mut known = None;
            let current = Signal::Position(self.origin.state.unwrap_or(0));
            run(through, current, &mut |message| {
                if let Message::ProgramChange { channel, .. } = *message {
                    known = tracker.program(to, channel);
                }
            });
            if let Some(known) = known {
                self.origin.state = Some(known.min(positions - 1));
            }
            return;
        }
        let bipolar = self.origin.is_bipolar();
        let Some(encoder) = &mut self.origin.encoder else {
            return;
        };
        let cc = |position| {
            let mut found = None;
            run(
                through,
                Signal::numeric(position, bipolar),
                &mut |message| {
                    if let Message::ControlChange {
                        channel,
                        number,
                        value,
                    } = *message
                    {
                        found = Some((channel, number, value));
                    }
                },
            );
            found
        };
        let start = encoder.value;
        let Some((channel, number, value)) = cc(start) else {
            return;
        };
        let Some(target) = tracker.controller(to, channel, number) else {
            return;
        };
        let mut nearest = (value.abs_diff(target), 0.0);
        if nearest.0 == 0 {
            return;
        }
        for position in 0..=127 {
            let position = if bipolar {
                node::bipolar_from_midi(position)
            } else {
                node::from_midi(position)
            };
            let Some((.., value)) = cc(position) else {
                continue;
            };
            // Several positions may give the same value.
            let distance = (value.abs_diff(target), (position - start).abs());
            if distance < nearest {
                nearest = distance;
                encoder.value = position;
            }
        }
    }

    /// Makes an encoder start from the value of the parameter that it sets, as
    /// [`Self::align`] does. In a calculation, it has its own value.
    fn align_param(&mut self, target: Value) {
        if self.through.iter().any(Node::is_combined) {
            return;
        }
        if let Value::Position(position) = target {
            if self.origin.encoder.is_some() {
                self.origin.state = Some(position);
            }
            return;
        }
        let bipolar = self.origin.is_bipolar();
        let Some(encoder) = &mut self.origin.encoder else {
            return;
        };
        let distance = |position| {
            let mut found = f64::INFINITY;
            let signal = Signal::numeric(position, bipolar);
            pass(&self.through, signal, &mut |signal| {
                if let (Value::Number(target), Value::Number(value))
                | (Value::Bipolar(target), Value::Bipolar(value)) =
                    (target, limited(&signal, target))
                {
                    found = (value - target).abs();
                }
            });
            found
        };
        let start = encoder.value;
        let mut nearest = (distance(start), 0.0);
        if nearest.0 < SAME {
            return;
        }
        for position in 0..=127 {
            let position = if bipolar {
                node::bipolar_from_midi(position)
            } else {
                node::from_midi(position)
            };
            // Several positions may give the same value.
            let candidate = (distance(position), (position - start).abs());
            if candidate < nearest {
                nearest = candidate;
                encoder.value = position;
            }
        }
    }

    /// The pitch bend or aftertouch that an encoder moved was reset.
    fn rest(&mut self) {
        if let Some(encoder) = &mut self.origin.encoder
            && self.last.take().is_some()
        {
            encoder.value = 0.0;
        }
    }

    /// What the control can give at most. Not for a flow that combines several
    /// inputs.
    fn update_ends(&mut self) {
        if self.combined.is_some() {
            return;
        }
        self.ends = [0.0, 1.0].map(|position| {
            let mut value = None;
            run(&self.through, Signal::Number(position), &mut |message| {
                value = control_value(message);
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
            run(&self.through, signal, &mut |message| {
                if let Message::ControlChange { value, .. } = *message {
                    let [lowest, highest] = limits.unwrap_or([value; 2]);
                    limits = Some([value.min(lowest), value.max(highest)]);
                }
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

    /// The value that an encoder starts from.
    fn start(&mut self, value: f64) {
        if let Some(encoder) = &mut self.encoder {
            encoder.value = value;
            if self.positions.is_some() {
                self.state = Some(value as u8);
            }
        }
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

    /// Leaves out the noise of a potentiometer, whose ends stay reachable.
    fn has_moved(&mut self, event: Event<'_>) -> bool {
        let Event::Raw { raw, deadband } = event else {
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
        match (event, self.control) {
            (Event::Midi(message), None) => Some(Signal::Midi(Cow::Borrowed(message))),
            (Event::Midi(message), Some((channel, control, reads))) => {
                if message.channel() != Some(channel) {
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
                        Reads::OnOff => self.changed(1).then_some(Signal::OnOff(true)),
                        _ => Some(Signal::Number(node::from_midi(*velocity))),
                    },
                    (
                        ControlMessage::Note {
                            note: n,
                            release_to_zero,
                        },
                        Message::NoteOff { note, .. },
                    ) if n == *note => match reads {
                        Reads::OnOff => self.changed(0).then_some(Signal::OnOff(false)),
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
            (Event::Raw { raw, deadband }, _) => match self.positions {
                None => Some(Signal::Number(f64::from(raw) / f64::from(ADC_MAX))),
                Some(positions) => {
                    let position = adc_position(raw, positions, self.state, deadband);
                    self.changed(position).then_some(Signal::Position(position))
                }
            },
            (Event::Switch(closed), _) => Some(Signal::OnOff(closed)),
            (Event::Turn(clicks), _) => self.turn(clicks),
            (Event::Set(value), _) => match value {
                Value::Position(position) => (position < self.positions? && self.changed(position))
                    .then_some(Signal::Position(position)),
                Value::Number(value) => Some(Signal::Number(value)),
                Value::Bipolar(value) => Some(Signal::Bipolar(value)),
            },
        }
    }

    /// A value from 0 to 127.
    fn read(&mut self, reads: Reads, value: u8) -> Option<Signal<'static>> {
        match reads {
            Reads::Unipolar => Some(Signal::Number(node::from_midi(value))),
            Reads::Bipolar => Some(Signal::Bipolar(node::bipolar_from_midi(value))),
            Reads::OnOff => {
                let on = value >= 64;
                self.changed(on.into()).then_some(Signal::OnOff(on))
            }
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

    /// Records a state, and says if it differs from the last one.
    fn changed(&mut self, state: u8) -> bool {
        self.state.replace(state) != Some(state)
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

    /// Runs the flows that set a parameter. Nothing is sent.
    fn set_params(&mut self, input: PortId, event: Event<'_>) {
        for (index, setter) in self.setters.iter_mut().enumerate() {
            let active = setter.scene.is_none() || setter.scene == self.scene;
            let param = setter.to.0 - self.params.first;
            let value = &mut self.params.values[param];
            let mover = &mut self.params.movers[param];
            if setter.origin.device == input && setter.origin.is_from(event) {
                setter.align_param(*value);
            }
            let mut change = Change::Nothing;
            for (id, event) in self.changed.iter().chain([&(input, event)]) {
                change = change.max(setter.follow(*id, *event, active));
                if setter.receive(*id, *event, active) {
                    change = Change::Input;
                }
            }
            match change {
                Change::Input => *mover = Some(index),
                // Another control may have moved the parameter since.
                Change::Settings if *mover == Some(index) => {}
                _ => continue,
            }
            let last = *value;
            setter.calculate(&mut |signal| *value = limited(&signal, last));
            if *value != last {
                self.changed.push((setter.to, Event::Set(*value)));
            }
        }
    }

    fn panic(&mut self, send: &mut dyn FnMut(PortId, &Message)) {
        self.tracker.panic(send);
        self.list.iter_mut().for_each(Flow::rest);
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

    fn dispatch(
        &mut self,
        input: PortId,
        key: (u8, u8),
        event: Event<'_>,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        self.read_selectors(input, event);
        let mut selected = None;
        for trigger in &mut self.triggers {
            for (id, event) in &self.changed {
                selected = trigger.selected(*id, *event, self.scene).or(selected);
            }
            selected = trigger.selected(input, event, self.scene).or(selected);
        }
        // Selecting the active scene again only sends its settings.
        if selected.is_some() {
            self.scene = selected;
            self.send_settings(|settings| settings.scene == selected, send);
        }
        self.set_params(input, event);
        let current = self.scene;
        let changed = &self.changed;
        let active = |scene: Option<usize>| scene.is_none() || scene == current;
        let tracker = &mut self.tracker;
        let served = &mut self.served;
        served.clear();
        let waiting = &mut self.waiting;
        waiting.clear();
        // A key or pedal pressed in another scene is released there only.
        let elsewhere = |source: Source| {
            (source.input, source.key) == (input, key) && !active(self.list[source.flow].scene)
        };
        let key_elsewhere = tracker.holds_note(elsewhere);
        let pedal_elsewhere = tracker.holds_pedal(elsewhere);
        for (index, flow) in self.list.iter_mut().enumerate() {
            let active = active(flow.scene);
            let mut moved = flow.follow(input, event, active) == Change::Input;
            for (id, event) in changed {
                moved |= flow.follow(*id, *event, active) == Change::Input;
            }
            if flow.combined.is_some() {
                moved |= flow.receive(input, event, active);
                for (id, event) in changed {
                    moved |= flow.receive(*id, *event, active);
                }
                if moved {
                    flow.send_combined(index, active, tracker, send);
                }
                continue;
            }
            // A flow that reads a selector gets its position instead.
            let device = flow.origin.device;
            let (input, key, event) = match changed.iter().find(|(id, _)| *id == device) {
                Some((id, position)) => (*id, (0, 0), *position),
                None if device == input => (input, key, event),
                None => continue,
            };
            let encoder = flow.origin.encoder.is_some();
            if encoder {
                if !active || !flow.origin.is_from(event) {
                    continue;
                }
                flow.align(tracker);
            }
            let Some(signal) = flow.origin.signal(event) else {
                continue;
            };
            let source = Source {
                input,
                flow: index,
                key,
            };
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
            if let Some(velocity) = released
                && tracker.release_key(source, velocity, send)
            {
                if let Event::Midi(_) = event {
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
            let mut pedal_up = match &signal {
                Signal::Midi(message) => is_pedal_up(message),
                Signal::OnOff(closed) => !closed,
                _ => false,
            };
            // The pitch bend or aftertouch that is back to 0.
            let mut at_rest = match &signal {
                Signal::Midi(message) => Spring::of(message),
                _ => None,
            };
            // The reading and deadband of what is finer than most messages:
            // values that give the same one again are not sent.
            let fine = match event {
                // It has just changed, and may give several messages.
                _ if flow.origin.positions.is_some() => None,
                Event::Raw { raw, deadband } => Some((raw, deadband)),
                Event::Midi(Message::PitchBend { .. }) if flow.origin.control.is_some() => {
                    Some((0, 0))
                }
                _ => None,
            };
            if let Some(key) = pressed {
                flow.exchange(key);
            }
            let (to, ends, last) = (flow.to, flow.ends, &mut flow.last);
            let pickup = &mut flow.pickup;
            let muted = !active;
            let in_scene = flow.scene.is_some();
            run(&flow.through, signal, &mut |message| {
                if let Some((raw, deadband)) = fine
                    && let Some(value) = control_value(message)
                {
                    if let Some((last_raw, last_value)) = *last {
                        let moved = raw.abs_diff(last_raw) >= deadband;
                        // The ends and the centre of a pitch bend stay reachable.
                        let centred = matches!(message, Message::PitchBend { value: 0, .. });
                        let exempt = centred || ends.contains(&Some(value));
                        if value == last_value || !(moved || exempt) {
                            return;
                        }
                    }
                    *last = Some((raw, value));
                }
                // Clicks that change nothing, such as those beyond the ends.
                if encoder && let Some(value) = control_value(message) {
                    let known = if let Message::ControlChange {
                        channel, number, ..
                    } = *message
                    {
                        tracker.controller(to, channel, number).map(i16::from)
                    } else {
                        last.replace((0, value)).map(|(_, value)| value)
                    };
                    if known == Some(value) {
                        return;
                    }
                }
                pedal_up |= is_pedal_up(message);
                at_rest = Spring::of(message).or(at_rest);
                if let Some(pickup) = pickup
                    && let Message::ControlChange {
                        channel,
                        number,
                        value,
                    } = *message
                {
                    let target = tracker.controller(to, channel, number);
                    if pickup.reaches(value, target) || muted {
                        pickup.waiting = None;
                    } else {
                        if let Some(target) = target
                            && pickup.waiting.replace(target) != Some(target)
                        {
                            waiting.push(Waiting {
                                input: pickup.input,
                                target: Message::ControlChange {
                                    channel,
                                    number,
                                    value: target,
                                },
                                value,
                            });
                        }
                        return;
                    }
                }
                // The flows of the other scenes only keep up with the controls.
                if muted {
                    return;
                }
                // This flow does not hold the key, or it would be released.
                let useless = match message {
                    Message::NoteOff { .. } => key_elsewhere,
                    _ if is_pedal_up(message) => {
                        pedal_elsewhere && !tracker.holds_pedal(|held| held == source)
                    }
                    _ => false,
                };
                if in_scene && useless {
                    return;
                }
                // No node changes a message without a channel. A second copy
                // from another flow would double the speed of a clock.
                if message.channel().is_none() {
                    if served.contains(&to) {
                        return;
                    }
                    served.push(to);
                }
                if tracker.record(to, source, message) {
                    send(to, message);
                }
            });
            if let Some(key) = pressed {
                flow.exchange(key);
            }
            if released.is_some()
                && let Event::Midi(_) = event
            {
                flow.remember(key, false);
            }
            // For the same reason, on another channel.
            if pedal_up {
                tracker.release_pedal(source, send);
            }
            if let Some((spring, 0)) = at_rest {
                tracker.release_spring(spring, source, send);
            }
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

/// The value that a flow gives to a parameter of the type of `last`, within the
/// range of this type.
fn limited(signal: &Signal<'_>, last: Value) -> Value {
    match (last, signal) {
        (Value::Bipolar(_), Signal::Bipolar(value)) => Value::Bipolar(value.clamp(-1.0, 1.0)),
        (Value::Position(_), Signal::Position(position)) => Value::Position(*position),
        (Value::Number(_), signal) => signal
            .number()
            .map_or(last, |value| Value::Number(value.clamp(0.0, 1.0))),
        _ => last,
    }
}
