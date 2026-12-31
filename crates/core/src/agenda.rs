//! What the `delay` nodes hold back, until it is due.
//!
//! A key that goes down is remembered with the delay that its notes take. Its
//! release waits as long, so each note keeps its length.

use std::collections::VecDeque;
use std::time::Duration;

use crate::chains::{Chains, Id};
use crate::midi::Message;
use crate::node::Signal;
use crate::notes::{Source, Spring};
use crate::router::PortId;

/// How many events can wait, including the release of each key that is down.
const CAPACITY: usize = 1024;
/// More room for the values that cannot replace one of the same control, so
/// that a pedal is not left down.
const SPARE: usize = 64;

#[derive(Debug)]
pub(crate) enum Held {
    Pass(Signal<'static>),
    /// A key or a switch went up: what it started stops.
    Release {
        velocity: u8,
        switch: bool,
    },
    /// A control went back to 0 without giving a message.
    Rest {
        pedal: bool,
        spring: Option<Spring>,
    },
}

impl Held {
    /// Notes may overtake each other, since each has its own release. The rest
    /// must not: an old value would come last, and stay.
    fn is_note(&self) -> bool {
        match self {
            Self::Pass(Signal::Midi(message)) => {
                matches!(**message, Message::NoteOn { .. } | Message::NoteOff { .. })
            }
            Self::Release { switch, .. } => !switch,
            _ => false,
        }
    }

    /// Whether a new value makes the one that waits useless.
    fn replaces(&self, old: &Self) -> bool {
        use Message::{ChannelPressure, ControlChange, PitchBend, PolyPressure, ProgramChange};
        match (self, old) {
            (Self::Pass(Signal::Midi(new)), Self::Pass(Signal::Midi(old))) => {
                new.channel() == old.channel()
                    && match (&**new, &**old) {
                        (ControlChange { number: new, .. }, ControlChange { number: old, .. })
                        | (PolyPressure { note: new, .. }, PolyPressure { note: old, .. }) => {
                            new == old
                        }
                        (PitchBend { .. }, PitchBend { .. })
                        | (ChannelPressure { .. }, ChannelPressure { .. })
                        | (ProgramChange { .. }, ProgramChange { .. }) => true,
                        _ => false,
                    }
            }
            (
                Self::Pass(Signal::Number(_) | Signal::Bipolar(_) | Signal::Position(_)),
                Self::Pass(Signal::Number(_) | Signal::Bipolar(_) | Signal::Position(_)),
            ) => true,
            (
                Self::Rest { pedal, spring },
                Self::Rest {
                    pedal: old_pedal,
                    spring: old_spring,
                },
            ) => (pedal, spring) == (old_pedal, old_spring),
            _ => false,
        }
    }
}

/// Where an event is held, and when it got there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    pub source: Source,
    /// The position of the `delay` in its flow.
    pub node: usize,
    pub at: Duration,
    /// The setting of the `delay`.
    pub time: Duration,
    /// The scene has changed since: only notes go on, and what goes back to 0.
    pub stale: bool,
    /// It is finer than most messages: once out, a value that gives the same
    /// message again is not sent.
    pub fine: bool,
}

impl Place {
    pub const fn new(source: Source, node: usize, at: Duration, time: Duration) -> Self {
        Self {
            source,
            node,
            at,
            time,
            stale: false,
            fine: false,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Entry {
    /// What [`Place::at`] becomes for the next `delay`.
    pub due: Duration,
    pub place: Place,
    pub held: Held,
}

/// A key or a switch that is down, as seen by one `delay`.
#[derive(Clone, Copy, Debug)]
struct Key {
    source: Source,
    node: usize,
    delay: Duration,
    /// When the last note that it started comes out.
    due: Duration,
    switch: bool,
}

#[derive(Debug)]
pub(crate) struct Agenda {
    pub now: Duration,
    /// By time, then in the order they came.
    entries: VecDeque<Entry>,
    keys: Chains<Key>,
    /// Tells apart the notes of a key pressed again before the first ones have
    /// come out.
    press: u32,
    full: Full,
}

/// Whether a note was ignored for lack of room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Full {
    No,
    ToReport,
    Reported,
}

impl Agenda {
    pub fn new(flows: usize) -> Self {
        Self {
            now: Duration::ZERO,
            // Never grows while playing.
            entries: VecDeque::with_capacity(CAPACITY + SPARE),
            keys: Chains::new(flows, CAPACITY),
            press: 0,
            full: Full::No,
        }
    }

    pub fn next(&self) -> Option<Duration> {
        self.entries.front().map(|entry| entry.due)
    }

    /// The next event, if it is due.
    pub fn pop(&mut self) -> Option<Entry> {
        let entry = self.entries.pop_front_if(|entry| entry.due <= self.now)?;
        if self.used() < CAPACITY / 2 && self.full == Full::Reported {
            self.full = Full::No;
        }
        Some(entry)
    }

    /// Whether notes were ignored for lack of room, once each time it happens.
    pub fn take_full(&mut self) -> bool {
        let report = self.full == Full::ToReport;
        if report {
            self.full = Full::Reported;
        }
        report
    }

    /// A [`Source::press`] that no other note has.
    pub fn new_press(&mut self) -> u32 {
        self.press = self.press.wrapping_add(1).max(1);
        self.press
    }

    /// Whether something that comes from this flow waits.
    pub fn is_busy(&self, flow: usize) -> bool {
        self.entries.iter().any(|e| e.place.source.flow == flow)
    }

    /// The keys that are down.
    pub fn keys(&self) -> impl Iterator<Item = Source> {
        self.keys.iter().map(|key| key.source)
    }

    /// Where what waits comes from.
    pub fn sources(&self) -> impl Iterator<Item = Source> {
        self.entries.iter().map(|entry| entry.place.source)
    }

    pub fn hold(&mut self, mut place: Place, signal: Signal<'static>) {
        let switch = matches!(signal, Signal::OnOff(true));
        let starts = switch
            || matches!(&signal, Signal::Midi(message) if matches!(**message, Message::NoteOn { .. }));
        let held = Held::Pass(signal);
        let due = self.due(place, place.time, &held);
        if !starts {
            return self.insert(due, place, held);
        }

        let key = self.key(place.source, place.node);
        // The release of a new key also needs room.
        if self.used() + 1 + usize::from(key.is_none()) > CAPACITY {
            if self.full == Full::No {
                self.full = Full::ToReport;
            }
            return;
        }
        let delay = due.saturating_sub(place.at);
        if let Some(key) = key {
            let key = self.keys.get_mut(key);
            place.source.press = key.source.press;
            key.delay = delay;
            key.due = key.due.max(due);
        } else {
            if place.source.press == 0 {
                place.source.press = self.new_press();
            }
            self.keys.push(
                place.source.flow,
                Key {
                    source: place.source,
                    node: place.node,
                    delay,
                    due,
                    switch,
                },
            );
        }
        self.insert(due, place, held);
    }

    /// Holds the release of a key as long as its notes. `false` if it started
    /// nothing here.
    pub fn release(&mut self, mut place: Place, velocity: u8) -> bool {
        let Some(id) = self.key(place.source, place.node) else {
            return false;
        };
        let key = *self.keys.get_mut(id);
        self.keys.remove(id);
        place.source = key.source;
        let held = Held::Release {
            velocity,
            switch: key.switch,
        };
        let due = self.due(place, key.delay, &held).max(key.due);
        self.insert(due, place, held);
        true
    }

    /// A control is back to 0, but gives no message.
    pub fn rest(&mut self, place: Place, pedal: bool, spring: Option<Spring>) {
        let held = Held::Rest { pedal, spring };
        self.insert(self.due(place, place.time, &held), place, held);
    }

    /// The scene has changed: what waits in the flows that are not `active` is
    /// out of date, except the notes.
    pub fn outdate(&mut self, active: impl Fn(usize) -> bool) {
        for entry in &mut self.entries {
            entry.place.stale |= !active(entry.place.source.flow);
        }
    }

    /// Drops everything that comes from `input`.
    pub fn forget(&mut self, input: PortId) {
        self.entries.retain(|e| e.place.source.input != input);
        self.keys
            .remove_all(None, |key| key.source.input == input, |_| ());
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.keys.clear();
    }

    /// Any press of the key, unless `source` says which.
    fn key(&self, source: Source, node: usize) -> Option<Id> {
        let mut own = self.keys.of(source.flow);
        let found = own.find(|(_, key)| {
            let press = if source.press == 0 {
                0
            } else {
                key.source.press
            };
            key.node == node
                && Source {
                    press,
                    ..key.source
                } == source
        });
        found.map(|(id, _)| id)
    }

    fn used(&self) -> usize {
        self.entries.len() + self.keys.len()
    }

    fn due(&self, place: Place, delay: Duration, held: &Held) -> Duration {
        let due = place.at.saturating_add(delay);
        if held.is_note() {
            return due;
        }
        let last = self.entries.iter().rfind(|entry| {
            (entry.place.source.flow, entry.place.node) == (place.source.flow, place.node)
                && !entry.held.is_note()
        });
        last.map_or(due, |last| due.max(last.due))
    }

    fn insert(&mut self, due: Duration, place: Place, held: Held) {
        // There is always room for the release of a key.
        if self.used() >= CAPACITY && !matches!(held, Held::Release { .. }) {
            let old = self.entries.iter_mut().rfind(|entry| {
                (entry.place.source, entry.place.node) == (place.source, place.node)
                    && held.replaces(&entry.held)
            });
            if let Some(old) = old {
                old.held = held;
                old.place.stale = place.stale;
                return;
            }
            if held.is_note() || self.used() >= CAPACITY + SPARE {
                return;
            }
        }
        let next = self.entries.partition_point(|entry| entry.due <= due);
        self.entries.insert(next, Entry { due, place, held });
    }
}
