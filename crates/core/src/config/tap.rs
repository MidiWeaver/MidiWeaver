//! What goes through one point of a flow, for a [trial](crate::trial).

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::node::Memory;
use crate::midi::Message;
use crate::value::Value;

/// How many kinds of messages are kept.
const LAST: usize = 4;

/// The messages that went through a point.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    /// The channels and the numbers of the notes that are held.
    held: BTreeSet<(u8, u8)>,
    /// Those that began since the last look, over or not.
    begun: BTreeSet<(u8, u8)>,
    /// The other ones, the last one first. A CC takes the place of the same CC.
    pub last: Vec<Message>,
}

impl Traffic {
    pub(crate) fn add(&mut self, message: &Message) {
        match *message {
            Message::NoteOn { channel, note, .. } => {
                self.held.insert((channel, note));
                self.begun.insert((channel, note));
            }
            Message::NoteOff { channel, note, .. } => {
                self.held.remove(&(channel, note));
            }
            // The clock would hide the others.
            _ if message.channel().is_none() => {}
            _ => {
                let kind = |message: &Message| match *message {
                    Message::ControlChange { number, .. } => Some(number),
                    Message::PolyPressure { note, .. } => Some(note),
                    _ => None,
                };
                let same = |other: &Message| {
                    std::mem::discriminant(other) == std::mem::discriminant(message)
                        && other.channel() == message.channel()
                        && kind(other) == kind(message)
                };
                self.last.retain(|other| !same(other));
                self.last.insert(0, message.clone());
                self.last.truncate(LAST);
            }
        }
    }

    /// The notes that have sounded since the last call, even for an instant.
    pub fn take_notes(&mut self) -> BTreeSet<(u8, u8)> {
        let mut notes = std::mem::take(&mut self.begun);
        notes.extend(&self.held);
        notes
    }
}

/// What a point has seen.
#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    Value(Value),
    Messages(Traffic),
}

/// A point between two nodes. No file can name it. Cloning gives another handle
/// on the same point.
#[derive(Clone, Debug, Default)]
pub struct Tap {
    seen: Arc<Mutex<Option<Seen>>>,
    /// Only tells when nothing must be remembered.
    pub(super) memory: Memory,
}

/// It says nothing of the configuration.
impl PartialEq for Tap {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Tap {
    pub(crate) fn see(&self, value: Value) {
        *self.lock() = Some(Seen::Value(value));
    }

    pub(crate) fn see_message(&self, message: &Message) {
        let mut seen = self.lock();
        if !matches!(*seen, Some(Seen::Messages(_))) {
            *seen = Some(Seen::Messages(Traffic::default()));
        }
        if let Some(Seen::Messages(traffic)) = &mut *seen {
            traffic.add(message);
        }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Option<Seen>> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
