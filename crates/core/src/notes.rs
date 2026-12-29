//! What the engine currently holds down on the outputs: notes and sustain
//! pedals. A note off is sent only when nothing holds the note any more.

use crate::midi::Message;
use crate::router::PortId;

pub(crate) const SUSTAIN: u8 = 64;
const ALL_NOTES_OFF: u8 = 123;
/// The most note offs sent for one note. A drum machine may never send any, and
/// would otherwise cause an endless burst.
const MAX_STRIKES: u8 = 16;

/// The key or pedal that is held, as seen by one flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Source {
    pub input: PortId,
    pub flow: usize,
    /// Channel, and note or controller number, before the nodes.
    pub key: (u8, u8),
}

/// A note on an output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    output: PortId,
    channel: u8,
    note: u8,
}

#[derive(Debug)]
pub(crate) struct Tracker {
    /// In the order the notes started.
    notes: Vec<(Target, Source)>,
    /// How many note ons each sounding note received.
    strikes: Vec<(Target, u8)>,
    /// Pedals that are down: output, channel and what holds them.
    sustain: Vec<(PortId, u8, Source)>,
    /// For each output, one bit per channel that received a message.
    used: Vec<u16>,
}

impl Tracker {
    pub fn new(outputs: usize) -> Self {
        Self {
            // Large enough not to grow while playing.
            notes: Vec::with_capacity(1024),
            strikes: Vec::with_capacity(1024),
            sustain: Vec::with_capacity(64),
            used: vec![0; outputs],
        }
    }

    /// Records a message about to be sent. `false` means it must not be sent.
    pub fn record(&mut self, output: PortId, source: Source, message: &Message) -> bool {
        if let Some(channel) = message.channel() {
            self.used[output.index()] |= 1 << (channel - 1);
        }
        match *message {
            Message::NoteOn { channel, note, .. } => {
                let held = (
                    Target {
                        output,
                        channel,
                        note,
                    },
                    source,
                );
                match self.strikes.iter_mut().find(|(t, _)| *t == held.0) {
                    Some((_, count)) => *count = MAX_STRIKES.min(*count + 1),
                    None => self.strikes.push((held.0, 1)),
                }
                // A repeated note on from the same key counts once.
                if !self.notes.contains(&held) {
                    self.notes.push(held);
                }
            }
            Message::NoteOff { channel, note, .. } => {
                let target = Target {
                    output,
                    channel,
                    note,
                };
                if let Some(i) = self.notes.iter().position(|n| *n == (target, source)) {
                    self.notes.remove(i);
                }
                return !self.notes.iter().any(|(held, _)| *held == target);
            }
            Message::ControlChange {
                channel,
                number: SUSTAIN,
                value,
            } => {
                let pedal = (output, channel, source);
                self.sustain.retain(|held| *held != pedal);
                if value >= 64 {
                    self.sustain.push(pedal);
                }
            }
            _ => {}
        }
        true
    }

    /// Whether a matching key holds a note.
    pub fn holds_note(&self, matches: impl Fn(Source) -> bool) -> bool {
        self.notes.iter().any(|(_, source)| matches(*source))
    }

    /// The channel and the note that a key plays, if it plays only one.
    pub fn only_note(&self, key: Source) -> Option<(u8, u8)> {
        let mut played = self.notes.iter().filter(|(_, source)| *source == key);
        match (played.next(), played.next()) {
            (Some((target, _)), None) => Some((target.channel, target.note)),
            _ => None,
        }
    }

    /// Whether a matching pedal is down.
    pub fn holds_pedal(&self, matches: impl Fn(Source) -> bool) -> bool {
        self.sustain.iter().any(|(_, _, source)| matches(*source))
    }

    /// Releases what `input` holds and nothing else holds.
    pub fn release(&mut self, input: PortId, send: &mut dyn FnMut(PortId, &Message)) {
        self.release_notes(|source| source.input == input, 0, send);
        self.release_pedals(|source| source.input == input, send);
    }

    /// Releases the notes started by a key. `false` if there is none.
    pub fn release_key(
        &mut self,
        key: Source,
        velocity: u8,
        send: &mut dyn FnMut(PortId, &Message),
    ) -> bool {
        self.release_notes(|source| source == key, velocity, send)
    }

    /// Releases the pedals that `pedal` still holds.
    pub fn release_pedal(&mut self, pedal: Source, send: &mut dyn FnMut(PortId, &Message)) {
        self.release_pedals(|source| source == pedal, send);
    }

    /// `false` if no note matches.
    fn release_notes(
        &mut self,
        matches: impl Fn(Source) -> bool,
        velocity: u8,
        send: &mut dyn FnMut(PortId, &Message),
    ) -> bool {
        let mut found = false;
        let mut i = 0;
        while i < self.notes.len() {
            let (target, source) = self.notes[i];
            if !matches(source) {
                i += 1;
                continue;
            }
            found = true;
            self.notes.remove(i);
            if !self.notes.iter().any(|(held, _)| *held == target) {
                self.silence(target, velocity, send);
            }
        }
        found
    }

    /// Sends as many note offs as there were note ons: a synthesizer may have
    /// started a voice for each.
    fn silence(&mut self, target: Target, velocity: u8, send: &mut dyn FnMut(PortId, &Message)) {
        if let Some(i) = self.strikes.iter().position(|(t, _)| *t == target) {
            for _ in 0..self.strikes.swap_remove(i).1 {
                send(target.output, &note_off(target, velocity));
            }
        }
    }

    fn release_pedals(
        &mut self,
        matches: impl Fn(Source) -> bool,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        let mut i = 0;
        while i < self.sustain.len() {
            let (output, channel, source) = self.sustain[i];
            if !matches(source) {
                i += 1;
                continue;
            }
            self.sustain.remove(i);
            let still_held = self
                .sustain
                .iter()
                .any(|&(o, c, _)| (o, c) == (output, channel));
            if !still_held {
                send(output, &control_change(channel, SUSTAIN));
            }
        }
    }

    /// Releases every note, then resets every channel that was used.
    pub fn panic(&mut self, send: &mut dyn FnMut(PortId, &Message)) {
        while let Some((target, _)) = self.notes.first().copied() {
            self.notes.retain(|(held, _)| *held != target);
            self.silence(target, 0, send);
        }
        self.sustain.clear();

        for (output, used) in self.used.iter().enumerate() {
            for channel in (1..=16).filter(|channel| used & (1 << (channel - 1)) != 0) {
                for number in [SUSTAIN, ALL_NOTES_OFF] {
                    send(PortId::new(output), &control_change(channel, number));
                }
            }
        }
    }
}

const fn note_off(target: Target, velocity: u8) -> Message {
    Message::NoteOff {
        channel: target.channel,
        note: target.note,
        velocity,
    }
}

/// A controller set to 0.
const fn control_change(channel: u8, number: u8) -> Message {
    Message::ControlChange {
        channel,
        number,
        value: 0,
    }
}
