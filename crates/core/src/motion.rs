//! A value that moves with time: what an `envelope` or an `lfo` node remembers.
//! The flow is cut in two after this node, and the second part reads the value
//! as a control.

use std::time::Duration;

use crate::config::Node;
use crate::envelope::Envelope;
use crate::keys::Keys;
use crate::lfo::Lfo;
use crate::node::Signal;
use crate::notes::Source;
use crate::router::PortId;
use crate::tempo::Tempo;
use crate::value::Value;

/// The time between two values while it moves.
pub(crate) const STEP: Duration = Duration::from_millis(5);

#[derive(Debug)]
pub(crate) struct Motion {
    /// The flow that gives the settings, with its last node. Others may bring
    /// keys.
    pub flow: usize,
    /// The flow that reads the value.
    pub reader: usize,
    /// Stands for the input of this flow.
    pub port: PortId,
    bipolar: bool,
    /// It has been stopped, and what reads it does not know yet.
    pub halted: bool,
    /// What starts it. Always empty for an `lfo` that runs by itself.
    keys: Keys,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    Envelope(Envelope),
    Lfo(Lfo),
}

impl Motion {
    /// `None` for the other nodes. An `lfo` runs from the start if its scene is
    /// `active`.
    pub fn new(node: &Node, flow: usize, port: PortId, active: bool) -> Option<Self> {
        let (kind, bipolar) = match node {
            Node::Envelope(_) => (Kind::Envelope(Envelope::new()), false),
            Node::Lfo(settings) => {
                let lfo = Lfo::new(settings, active);
                (Kind::Lfo(lfo), settings.bipolar)
            }
            _ => return None,
        };
        Some(Self {
            flow,
            reader: flow,
            port,
            bipolar,
            halted: false,
            keys: Keys::new(),
            kind,
        })
    }

    /// The nodes that share one have the same `id`. `None` for the other nodes.
    pub const fn id(node: &Node) -> Option<usize> {
        match node {
            Node::Envelope(settings) => Some(settings.id),
            Node::Lfo(settings) => Some(settings.id),
            _ => None,
        }
    }

    /// The value when nothing moves it.
    pub const fn rest(&self) -> Value {
        self.value(0.0)
    }

    const fn value(&self, level: f64) -> Value {
        if self.bipolar {
            Value::Bipolar(level)
        } else {
            Value::Number(level)
        }
    }

    /// A key goes down.
    pub fn take(&mut self, source: Source, signal: &Signal<'_>) {
        self.keys.take(source, signal);
    }

    /// A key goes up. `false` if it is not down here.
    pub fn release(&mut self, source: Source) -> bool {
        self.keys.release(source)
    }

    /// The device of `input` is unplugged. Returns whether its keys were the
    /// last ones: the value must then go to rest.
    pub fn forget(&mut self, input: PortId) -> bool {
        self.keys.forget(input)
    }

    /// Whether a matching key is down.
    pub fn holds_key(&self, matches: impl Fn(Source) -> bool) -> bool {
        self.keys.holds(matches)
    }

    /// Forgets the keys.
    pub fn clear(&mut self) {
        self.keys.clear();
    }

    /// Its scene begins.
    pub const fn wake(&mut self) {
        if let Kind::Lfo(lfo) = &mut self.kind {
            lfo.wake();
        }
    }

    /// Its scene ends. [`Self::stop`] puts the value to rest.
    pub fn sleep(&mut self) {
        self.keys.sleep();
        if let Kind::Lfo(lfo) = &mut self.kind {
            lfo.sleep();
        }
    }

    /// Goes to rest at once. Returns whether it was elsewhere. An `lfo` that
    /// runs by itself begins again just after.
    pub const fn stop(&mut self) -> bool {
        self.keys.settle();
        match &mut self.kind {
            Kind::Envelope(envelope) => envelope.stop(),
            Kind::Lfo(lfo) => lfo.stop(),
        }
    }

    /// Goes to rest, for a motion that others may accompany.
    pub const fn halt(&mut self) {
        self.halted |= self.stop();
    }

    /// When [`Self::advance`] must next be called. `node` has the settings.
    pub fn next(&self, node: &Node) -> Option<Duration> {
        match (&self.kind, node) {
            (Kind::Envelope(envelope), Node::Envelope(settings)) => {
                envelope.next(settings, &self.keys)
            }
            (Kind::Lfo(lfo), _) => lfo.next(&self.keys),
            _ => None,
        }
    }

    pub fn is_due(&self, node: &Node, now: Duration) -> bool {
        self.next(node).is_some_and(|next| next <= now)
    }

    /// After a long interruption, only the present value counts.
    pub fn catch_up(&mut self, now: Duration) {
        let next = match &mut self.kind {
            Kind::Envelope(envelope) => &mut envelope.next,
            Kind::Lfo(lfo) => &mut lfo.next,
        };
        if next.saturating_add(STEP) < now {
            *next = now;
        }
    }

    /// Moves to `now`. Returns the value if it has changed.
    pub fn advance(&mut self, node: &Node, tempo: &Tempo, now: Duration) -> Option<Value> {
        let level = match (&mut self.kind, node) {
            (Kind::Envelope(envelope), Node::Envelope(settings)) => {
                envelope.advance(settings, &mut self.keys, tempo.beat, now)
            }
            (Kind::Lfo(lfo), Node::Lfo(settings)) => {
                lfo.advance(settings, &mut self.keys, tempo, now)
            }
            _ => None,
        };
        level.map(|level| self.value(level))
    }

    /// The same, but a key that goes down always gives a value: a parameter may
    /// have been moved elsewhere.
    pub fn advance_setter(&mut self, node: &Node, tempo: &Tempo, now: Duration) -> Option<Value> {
        let struck = self.keys.is_struck();
        let value = self.advance(node, tempo, now);
        value.or_else(|| {
            let level = match &self.kind {
                Kind::Envelope(envelope) => envelope.level(),
                Kind::Lfo(lfo) => lfo.level(),
            };
            struck.then(|| self.value(level))
        })
    }
}
