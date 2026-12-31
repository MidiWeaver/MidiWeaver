//! Where the controls are, for those who watch them.

use super::reload::{Positions, Reading, message_of};
use super::{Event, Flow, Flows, Kind, Origin, PortId, Router, Signal, Value, value};

/// A control as somebody who watches it reads it: like the first thing that
/// follows it.
#[derive(Debug)]
pub(super) struct Gauge {
    /// The input that it shows.
    input: PortId,
    origin: Origin,
    /// Where its last movement is, in [`Positions`]. `None` for an encoder.
    position: Option<usize>,
}

impl Gauge {
    /// `origin` is what this input gives as it is.
    pub fn new(input: PortId, origin: Origin, router: &Router) -> Self {
        // This one knows how many positions a selector has.
        let mut others = router.flows.origins();
        let reader = others.find(|other| {
            other.is_same(&origin) && other.toggle.is_some() == origin.toggle.is_some()
        });
        Self {
            input,
            position: router.positions.find(origin.device, message_of(&origin)),
            origin: reader.cloned().unwrap_or(origin),
        }
    }

    /// `None` if nothing tells where the control is.
    fn value(
        &mut self,
        flows: &Flows,
        positions: &Positions,
        inputs: &[(String, Kind)],
    ) -> Option<Value> {
        if self.origin.is_by_hand() {
            return flows.reader(&self.origin)?.held();
        }
        // What the control gives now, and not whether it is new.
        self.origin.state = None;
        self.origin.raw = None;
        self.origin.forget();
        let event = match positions.reading(self.position?)? {
            Reading::Message(message) => Event::Known(message),
            Reading::Raw(raw) => Event::Raw {
                raw: *raw,
                deadband: 0,
                first: true,
            },
            Reading::Switch => match &inputs[self.input.0].1 {
                Kind::Switch(switch) => Event::Initial(switch.is_closed()),
                _ => return None,
            },
            Reading::Position(position) => return Some(Value::Position(*position)),
        };
        value(&self.origin.signal(event)?)
    }
}

impl Origin {
    fn is_same(&self, other: &Self) -> bool {
        self.device == other.device && message_of(self) == message_of(other)
    }

    /// Where an encoder or a toggle is, once somebody has moved it.
    fn held(&self) -> Option<Value> {
        if !self.moved {
            return None;
        }
        if let Some(on) = self.toggle {
            return Some(Value::OnOff(on));
        }
        let encoder = self.encoder.as_ref()?;
        let signal = match self.positions {
            Some(_) => Signal::Position(self.state.unwrap_or(0)),
            None => Signal::numeric(encoder.value, encoder.bipolar),
        };
        let mut held = None;
        self.result(signal, &mut |signal| held = value(&signal));
        held
    }
}

impl Flow {
    fn origins(&self) -> impl Iterator<Item = &Origin> {
        let live = self.live.iter().map(|live| &live.origin);
        [&self.origin].into_iter().chain(live)
    }
}

impl Flows {
    /// What follows the controls, the flows of the active scene first.
    fn origins(&self) -> impl Iterator<Item = &Origin> {
        let all = |active| {
            let flows = self.setters.iter().chain(&self.list);
            let is_active = |flow: &&Flow| flow.scene.is_none() || flow.scene == self.scene;
            let flows = flows.filter(move |flow| is_active(flow) == active);
            flows.flat_map(Flow::origins)
        };
        let triggers = self.triggers.iter().map(|trigger| &trigger.origin);
        let tempo = self.tempo_control.iter().map(|control| &control.origin);
        all(true).chain(tempo).chain(triggers).chain(all(false))
    }

    /// The first one that follows the same encoder, or the same toggle.
    fn reader(&self, origin: &Origin) -> Option<&Origin> {
        let mut origins = self.origins();
        origins.find(|other| other.is_same(origin) && other.is_by_hand())
    }
}

impl Router {
    /// Gives the value of each control and of each group of buttons, with its
    /// place among the inputs, then the groups, in alphabetical order. `None` if
    /// it has not moved since the start, or since its device was connected.
    pub fn values(&mut self, mut give: impl FnMut(usize, Option<Value>)) {
        for gauge in &mut self.gauges {
            let value = gauge.value(&self.flows, &self.positions, &self.inputs);
            give(gauge.input.0, value);
        }
    }
}
