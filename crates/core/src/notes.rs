//! What the engine currently holds down on the outputs: notes and sustain
//! pedals. A note off is sent only when nothing holds the note any more.

use crate::midi::Message;
use crate::router::PortId;

const SUSTAIN: u8 = 64;
const ALL_NOTES_OFF: u8 = 123;

/// The key that started a note, as seen by one route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Source {
    pub input: PortId,
    pub route: usize,
    /// Channel and note before the nodes.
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
    /// Pedals that are down: output, channel and the input holding them.
    sustain: Vec<(PortId, u8, PortId)>,
    /// For each output, one bit per channel that received a message.
    used: Vec<u16>,
}

impl Tracker {
    pub fn new(outputs: usize) -> Self {
        Self {
            // Large enough not to grow while playing.
            notes: Vec::with_capacity(1024),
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
                let pedal = (output, channel, source.input);
                self.sustain.retain(|held| *held != pedal);
                if value >= 64 {
                    self.sustain.push(pedal);
                }
            }
            _ => {}
        }
        true
    }

    /// Releases what `input` holds and nothing else holds.
    pub fn release(&mut self, input: PortId, send: &mut dyn FnMut(PortId, &Message)) {
        let mut i = 0;
        while i < self.notes.len() {
            let (target, source) = self.notes[i];
            if source.input != input {
                i += 1;
                continue;
            }
            self.notes.remove(i);
            if !self.notes.iter().any(|(held, _)| *held == target) {
                send(target.output, &note_off(target));
            }
        }

        let mut i = 0;
        while i < self.sustain.len() {
            let (output, channel, holder) = self.sustain[i];
            if holder != input {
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
        for (i, (target, _)) in self.notes.iter().enumerate() {
            if !self.notes[..i].iter().any(|(earlier, _)| earlier == target) {
                send(target.output, &note_off(*target));
            }
        }
        self.notes.clear();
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

const fn note_off(target: Target) -> Message {
    Message::NoteOff {
        channel: target.channel,
        note: target.note,
        velocity: 0,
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
