//! Which flows an event may concern: with many routes, most of them read
//! something else.
//!
//! This only spares looks at flows that would do nothing. Those found here
//! still check what they receive.

use std::collections::BTreeMap;

use super::{ControlMessage, Event, Flow, Message, Node, Origin, PortId};

#[derive(Debug)]
pub(super) struct Readers {
    /// For each device, the flows that follow all its events.
    devices: Vec<Set>,
    /// For each device, the flows that have nothing to do in another scene, unless
    /// they still hold something.
    sleepers: Vec<Set>,
    /// The flows that follow a control of a MIDI device.
    controls: BTreeMap<(PortId, u8, Heard), Set>,
    /// Those that every event concerns.
    always: Set,
    /// Those of the active scene, and those that still hold something.
    awake: Set,
    /// Those that the event being handled may concern.
    found: Set,
}

/// What tells apart the messages of the controls of a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Heard {
    Cc(u8),
    Note(u8),
    PitchBend,
    Aftertouch,
    Program,
}

impl Heard {
    const fn control(control: ControlMessage) -> Self {
        match control {
            ControlMessage::Cc(number) => Self::Cc(number),
            ControlMessage::Note { note, .. } => Self::Note(note),
            ControlMessage::PitchBend => Self::PitchBend,
            ControlMessage::Aftertouch => Self::Aftertouch,
            ControlMessage::Program => Self::Program,
        }
    }

    const fn message(message: &Message) -> Option<Self> {
        Some(match *message {
            Message::ControlChange { number, .. } => Self::Cc(number),
            Message::NoteOn { note, .. } | Message::NoteOff { note, .. } => Self::Note(note),
            Message::PitchBend { .. } => Self::PitchBend,
            Message::ChannelPressure { .. } => Self::Aftertouch,
            Message::ProgramChange { .. } => Self::Program,
            _ => return None,
        })
    }
}

/// Flows, one bit for each.
#[derive(Clone, Debug)]
struct Set(Vec<u64>);

impl Set {
    fn new(flows: usize) -> Self {
        Self(vec![0; flows.div_ceil(64)])
    }

    fn insert(&mut self, flow: usize) {
        self.0[flow / 64] |= 1 << (flow % 64);
    }

    fn add(&mut self, other: &Self) {
        for (own, other) in self.0.iter_mut().zip(&other.0) {
            *own |= other;
        }
    }

    fn add_common(&mut self, first: &Self, second: &Self) {
        for (own, (first, second)) in self.0.iter_mut().zip(first.0.iter().zip(&second.0)) {
            *own |= first & second;
        }
    }

    /// In order.
    fn iter(&self) -> impl Iterator<Item = usize> {
        self.0.iter().enumerate().flat_map(|(place, bits)| {
            let next = |bits: &u64| Some(bits & (bits - 1)).filter(|bits| *bits != 0);
            let bits = std::iter::successors(Some(*bits).filter(|bits| *bits != 0), next);
            bits.map(move |bits| place * 64 + bits.trailing_zeros() as usize)
        })
    }
}

impl Readers {
    /// `gives_messages` says whether a device only gives MIDI messages. The flows
    /// in `always` do something at every event.
    pub fn new(
        flows: &[Flow],
        gives_messages: impl Fn(PortId) -> bool,
        always: impl Iterator<Item = usize>,
    ) -> Self {
        let set = Set::new(flows.len());
        let mut readers = Self {
            devices: Vec::new(),
            sleepers: Vec::new(),
            controls: BTreeMap::new(),
            always: set.clone(),
            awake: set.clone(),
            found: set.clone(),
        };
        always.for_each(|flow| readers.always.insert(flow));
        for (index, flow) in flows.iter().enumerate() {
            for live in &flow.live {
                readers.follow(index, &live.origin, false, &set);
            }
            let sleeps = gives_messages(flow.origin.device) && flow.keeps_nothing();
            readers.follow(index, &flow.origin, sleeps, &set);
        }
        readers
    }

    fn follow(&mut self, flow: usize, origin: &Origin, sleeps: bool, empty: &Set) {
        let device = origin.device;
        if let Some((channel, control, _)) = origin.control {
            let key = (device, channel, Heard::control(control));
            let readers = self.controls.entry(key);
            readers.or_insert_with(|| empty.clone()).insert(flow);
            return;
        }
        // No event comes from there.
        if device.0 == usize::MAX {
            return;
        }
        let all = if sleeps {
            &mut self.sleepers
        } else {
            &mut self.devices
        };
        if all.len() <= device.0 {
            all.resize(device.0 + 1, empty.clone());
        }
        all[device.0].insert(flow);
    }

    /// The scene has changed. `awake` gives the flows that are active, and those
    /// that hold something.
    pub fn wake(&mut self, awake: impl Iterator<Item = usize>) {
        self.awake.0.fill(0);
        awake.for_each(|flow| self.awake.insert(flow));
    }

    /// The flows that these events may concern, in order.
    pub fn find<'a>(
        &mut self,
        events: impl Iterator<Item = (PortId, Event<'a>)>,
    ) -> impl Iterator<Item = usize> {
        self.found.0.copy_from_slice(&self.always.0);
        for (device, event) in events {
            if let Some(readers) = self.devices.get(device.0) {
                self.found.add(readers);
            }
            if let Some(readers) = self.sleepers.get(device.0) {
                self.found.add_common(readers, &self.awake);
            }
            if let Event::Midi(message) | Event::Known(message) = event
                && let Some(channel) = message.channel()
                && let Some(heard) = Heard::message(message)
                && let Some(readers) = self.controls.get(&(device, channel, heard))
            {
                self.found.add(readers);
            }
        }
        self.found.iter()
    }
}

impl Flow {
    /// Whether a message changes nothing in it when its scene is not active,
    /// except for what it still holds.
    fn keeps_nothing(&self) -> bool {
        self.combined.is_none()
            && self.pickup.is_none()
            && self.pressed.live.is_empty()
            && !self.through.iter().any(|node| Node::memory(node).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_gives_its_flows_in_order() {
        let mut set = Set::new(200);
        assert_eq!(set.iter().count(), 0);
        for flow in [199, 0, 64, 63, 5, 128, 5] {
            set.insert(flow);
        }
        assert!(set.iter().eq([0, 5, 63, 64, 128, 199]));
    }
}
