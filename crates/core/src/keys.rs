//! The keys that hold a value that moves: see [`crate::motion`].

use crate::midi::Message;
use crate::node::{self, Signal};
use crate::notes::Source;
use crate::router::PortId;

/// How many can be down.
const KEYS: usize = 128;

#[derive(Debug)]
struct Key {
    source: Source,
    /// `false` when it was down before the scene changed: only its release
    /// belongs here.
    awake: bool,
}

/// A key that has just gone down.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Strike {
    pub velocity: f64,
    /// No other key was down.
    pub first: bool,
}

#[derive(Debug)]
pub(crate) struct Keys {
    list: Vec<Key>,
    /// The last key that went down since the value moved.
    strike: Option<Strike>,
    /// A key went up since the value moved.
    released: bool,
}

impl Keys {
    pub fn new() -> Self {
        Self {
            list: Vec::with_capacity(KEYS),
            strike: None,
            released: false,
        }
    }

    /// What reaches the node: a note on or a button that is on goes down. The
    /// releases go through [`Self::release`].
    pub fn take(&mut self, source: Source, signal: &Signal<'_>) {
        let velocity = match signal {
            Signal::OnOff(true) => 1.0,
            Signal::Midi(message) => match **message {
                Message::NoteOn { velocity, .. } => node::from_midi(velocity),
                _ => return,
            },
            _ => return,
        };
        let first = !self.is_held() || self.strike.is_some_and(|strike| strike.first);
        self.strike = Some(Strike { velocity, first });
        self.list.retain(|key| key.source != source);
        if self.list.len() < KEYS {
            self.list.push(Key {
                source,
                awake: true,
            });
        }
    }

    /// A key goes up. `false` if it is not down here.
    pub fn release(&mut self, source: Source) -> bool {
        let found = self.remove(|key| key.source == source);
        self.released |= found;
        found
    }

    /// The device of `input` is unplugged. Returns whether its keys were the
    /// last ones.
    pub fn forget(&mut self, input: PortId) -> bool {
        let was_held = self.is_held();
        self.remove(|key| key.source.input == input);
        was_held && !self.is_held()
    }

    fn remove(&mut self, matches: impl Fn(&Key) -> bool) -> bool {
        let count = self.list.len();
        self.list.retain(|key| !matches(key));
        self.list.len() < count
    }

    pub fn is_held(&self) -> bool {
        self.list.iter().any(|key| key.awake)
    }

    /// Whether a matching key is down.
    pub fn holds(&self, matches: impl Fn(Source) -> bool) -> bool {
        self.list.iter().any(|key| matches(key.source))
    }

    /// The scene has changed: the keys that are down do nothing more.
    pub fn sleep(&mut self) {
        for key in &mut self.list {
            key.awake = false;
        }
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    /// Whether a key has moved since the last call of [`Self::settle`].
    pub const fn have_moved(&self) -> bool {
        self.strike.is_some() || self.released
    }

    pub const fn is_struck(&self) -> bool {
        self.strike.is_some()
    }

    /// Returns the last key that went down, and forgets what has moved.
    pub const fn settle(&mut self) -> Option<Strike> {
        self.released = false;
        self.strike.take()
    }
}
