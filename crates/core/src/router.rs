//! Sends what comes from each input along the routes of the scene, and keeps
//! track of the notes that are held down.
//!
//! Time is given by the caller, as a duration since any fixed origin.

use std::borrow::Cow;
use std::time::Duration;

use crate::config::{Config, Input, Node};
use crate::midi::Message;
use crate::node::{self, Signal};
use crate::notes::{Source, Tracker};
use crate::switch::Switch;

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

#[derive(Debug)]
pub struct Router {
    inputs: Vec<(String, Kind)>,
    outputs: Vec<String>,
    /// The switch that triggers panic.
    panic: Option<PortId>,
    routes: Routes,
}

#[derive(Debug)]
enum Kind {
    Midi,
    Adc { deadband: u16 },
    Switch(Switch),
}

#[derive(Debug)]
struct Routes {
    list: Vec<Route>,
    tracker: Tracker,
}

#[derive(Debug)]
struct Route {
    from: PortId,
    through: Vec<Node>,
    to: PortId,
    /// Values sent with the potentiometer at both ends, exempt from the
    /// deadband.
    ends: [Option<u8>; 2],
    /// Raw reading and value of the last CC sent for a potentiometer.
    last: Option<(u16, u8)>,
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
                    Input::Midi { .. } => Kind::Midi,
                    Input::Adc { deadband, .. } => Kind::Adc {
                        deadband: *deadband,
                    },
                    Input::Switch { debounce_ms, .. } => {
                        Kind::Switch(Switch::new(Duration::from_millis((*debounce_ms).into())))
                    }
                };
                (name.clone(), kind)
            })
            .collect();
        let outputs: Vec<String> = config.hardware.outputs.keys().cloned().collect();
        let input_id = |name: &str| inputs.iter().position(|(n, _)| n == name).map(PortId);

        let mut list = Vec::new();
        for route in &config.patch.routes {
            // A valid configuration only names known ports.
            let from = input_id(&route.from);
            let to = outputs.iter().position(|n| *n == route.to).map(PortId);
            let Some((from, to)) = from.zip(to) else {
                continue;
            };
            let ends = [0.0, 1.0].map(|position| {
                let mut value = None;
                run(&route.through, Signal::Number(position), &mut |message| {
                    value = cc_value(message);
                });
                value
            });
            list.push(Route {
                from,
                through: route.through.clone(),
                to,
                ends,
                last: None,
            });
        }
        let panic = config.hardware.panic.as_deref().and_then(input_id);
        Self {
            routes: Routes {
                list,
                tracker: Tracker::new(outputs.len()),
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

    /// Runs a MIDI message through the routes of `input`, in file order, and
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
            _ => (0, 0),
        };
        let signal = || Signal::Midi(Cow::Borrowed(message));
        self.routes.dispatch(input, key, signal, None, &mut send);
    }

    /// A reading of a potentiometer, 0 to 1023.
    pub fn adc(&mut self, input: PortId, raw: u16, mut send: impl FnMut(PortId, &Message)) {
        let Some((_, Kind::Adc { deadband })) = self.inputs.get(input.0) else {
            return;
        };
        let raw = raw.min(ADC_MAX);
        let signal = || Signal::Number(f64::from(raw) / f64::from(ADC_MAX));
        let reading = Some((raw, *deadband));
        self.routes
            .dispatch(input, (0, 0), signal, reading, &mut send);
    }

    /// The state of a switch at startup: nothing is sent.
    pub fn init_switch(&mut self, input: PortId, closed: bool) {
        if let Some((_, Kind::Switch(switch))) = self.inputs.get_mut(input.0) {
            switch.reset(closed);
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
            self.routes.tracker.panic(send);
        }
        let signal = || Signal::OnOff(closed);
        self.routes.dispatch(input, (0, 0), signal, None, send);
    }

    /// Releases the notes and pedals that `input` holds, when its device is
    /// unplugged.
    pub fn unplug(&mut self, input: PortId, mut send: impl FnMut(PortId, &Message)) {
        self.routes.tracker.release(input, &mut send);
    }

    /// Releases every note, then resets sustain and sounding notes on every
    /// channel used since startup. Also meant to run when the engine stops.
    pub fn panic(&mut self, mut send: impl FnMut(PortId, &Message)) {
        self.routes.tracker.panic(&mut send);
    }
}

impl Routes {
    /// `reading` is the raw value and deadband of a potentiometer.
    fn dispatch<'a>(
        &mut self,
        input: PortId,
        key: (u8, u8),
        signal: impl Fn() -> Signal<'a>,
        reading: Option<(u16, u16)>,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        let tracker = &mut self.tracker;
        for (index, route) in self.list.iter_mut().enumerate() {
            if route.from != input {
                continue;
            }
            let source = Source {
                input,
                route: index,
                key,
            };
            let (to, ends, last) = (route.to, route.ends, &mut route.last);
            run(&route.through, signal(), &mut |message| {
                if let Some((raw, deadband)) = reading
                    && let Some(value) = cc_value(message)
                {
                    if let Some((last_raw, last_value)) = *last {
                        let moved = raw.abs_diff(last_raw) >= deadband;
                        if value == last_value || !(moved || ends.contains(&Some(value))) {
                            return;
                        }
                    }
                    *last = Some((raw, value));
                }
                if tracker.record(to, source, message) {
                    send(to, message);
                }
            });
        }
    }
}

const fn cc_value(message: &Message) -> Option<u8> {
    match message {
        Message::ControlChange { value, .. } => Some(*value),
        _ => None,
    }
}

/// Only MIDI reaches an output: a valid configuration leaves nothing else.
fn run<'a>(through: &[Node], signal: Signal<'a>, send: &mut dyn FnMut(&Message)) {
    match through.split_first() {
        Some((first, rest)) => node::apply(first, signal, &mut |signal| run(rest, signal, send)),
        None => {
            if let Signal::Midi(message) = signal {
                send(&message);
            }
        }
    }
}
