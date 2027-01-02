//! Why a message goes out, for whoever shows what is sent.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::Flows;
use crate::config::Node;

/// What makes a message go out. When several nodes hold it back one after the
/// other, it is the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// The event being handled.
    Event,
    /// The state of a switch once its bounces are over.
    Switch,
    Delay,
    Arpeggiator,
    Envelope,
    Lfo,
    Smooth,
    /// The output has just been connected.
    Connected,
    /// The input has just been unplugged: what it held stops.
    Unplugged,
    Panic,
    /// This scene begins: what the last one held stops, and its settings go out.
    Scene(usize),
}

impl Cause {
    /// Without the scenes, which come after them.
    const ALL: [Self; 10] = [
        Self::Event,
        Self::Switch,
        Self::Delay,
        Self::Arpeggiator,
        Self::Envelope,
        Self::Lfo,
        Self::Smooth,
        Self::Connected,
        Self::Unplugged,
        Self::Panic,
    ];

    fn number(self) -> usize {
        let place = Self::ALL.iter().position(|cause| *cause == self);
        match self {
            Self::Scene(scene) => Self::ALL.len() + scene,
            _ => place.unwrap_or(0),
        }
    }

    fn numbered(number: usize) -> Self {
        let cause = Self::ALL.get(number).copied();
        cause.unwrap_or_else(|| Self::Scene(number - Self::ALL.len()))
    }

    /// That of what this node moves.
    pub(super) const fn of(node: &Node) -> Self {
        match node {
            Node::Envelope(_) => Self::Envelope,
            Node::Lfo(_) => Self::Lfo,
            _ => Self::Smooth,
        }
    }
}

/// The cause of the message being sent, to read from the function that sends it.
/// Cloning gives another handle on the same one. Only one thread changes it.
#[derive(Clone, Debug, Default)]
pub struct Causes(Arc<AtomicUsize>);

impl Causes {
    #[must_use]
    pub fn now(&self) -> Cause {
        Cause::numbered(self.0.load(Ordering::Relaxed))
    }

    pub(super) fn set(&self, cause: Cause) {
        self.0.store(cause.number(), Ordering::Relaxed);
    }
}

impl Flows {
    /// Does something whose messages have this cause, unless it finds a closer
    /// one.
    pub(super) fn because<T>(&mut self, cause: Cause, action: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.causes.now();
        self.causes.set(cause);
        let result = action(self);
        self.causes.set(before);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cause_is_read_as_it_was_set() {
        let causes = Causes::default();
        assert_eq!(causes.now(), Cause::Event);
        let scenes = [0, 7].map(Cause::Scene);
        for cause in Cause::ALL.into_iter().chain(scenes) {
            causes.set(cause);
            assert_eq!(causes.now(), cause);
        }
    }
}
