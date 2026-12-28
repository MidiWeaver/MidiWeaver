//! The nodes of a route, applied to one signal at a time.

use std::borrow::Cow;

use crate::config::{MessageType, Node};
use crate::midi::Message;

/// What travels between two nodes.
#[derive(Debug)]
pub(crate) enum Signal<'a> {
    Midi(Cow<'a, Message>),
    /// A potentiometer position, 0 to 1.
    Number(f64),
    OnOff(bool),
}

impl Signal<'_> {
    /// `None` for MIDI, which is not a single value.
    const fn number(&self) -> Option<f64> {
        match self {
            Self::Midi(_) => None,
            Self::Number(value) => Some(*value),
            Self::OnOff(closed) => Some(if *closed { 1.0 } else { 0.0 }),
        }
    }
}

/// Passes each result of `node` to `next`; a signal the node does not accept
/// passes unchanged. Does not allocate: only channel messages are copied.
pub(crate) fn apply<'a>(node: &Node, signal: Signal<'a>, next: &mut dyn FnMut(Signal<'a>)) {
    match node {
        Node::Filter {
            message,
            channels,
            cc,
        } => match signal {
            Signal::Midi(midi) if !keeps(*message, channels.as_deref(), cc.as_deref(), &midi) => {}
            _ => next(signal),
        },
        Node::SetChannel { channel: new } => match signal {
            Signal::Midi(mut midi) => {
                if midi.channel().is_some_and(|old| old != *new)
                    && let Some(channel) = midi.to_mut().channel_mut()
                {
                    *channel = *new;
                }
                next(Signal::Midi(midi));
            }
            _ => next(signal),
        },
        Node::Range { out: [low, high] } => match signal.number() {
            Some(value) => next(Signal::Number(low + value * (high - low))),
            None => next(signal),
        },
        Node::ToCc { cc, channel } => match signal.number() {
            Some(value) => next(Signal::Midi(Cow::Owned(Message::ControlChange {
                channel: *channel,
                number: *cc,
                value: to_midi(value),
            }))),
            None => next(signal),
        },
        Node::ToNote {
            note,
            channel,
            velocity,
        } => match signal {
            Signal::OnOff(closed) => {
                let (channel, note) = (*channel, *note);
                next(Signal::Midi(Cow::Owned(if closed {
                    Message::NoteOn {
                        channel,
                        note,
                        // 0 would mean note off.
                        velocity: to_midi(*velocity).max(1),
                    }
                } else {
                    Message::NoteOff {
                        channel,
                        note,
                        velocity: 0,
                    }
                })));
            }
            _ => next(signal),
        },
        Node::Chord { intervals } => match signal {
            Signal::Midi(midi) => chord(intervals, midi, &mut |midi| next(Signal::Midi(midi))),
            _ => next(signal),
        },
    }
}

/// 0 to 1 on the 7-bit scale of MIDI.
fn to_midi(value: f64) -> u8 {
    (value * 127.0).round().clamp(0.0, 127.0) as u8
}

fn chord<'a>(intervals: &[i8], message: Cow<'a, Message>, next: &mut dyn FnMut(Cow<'a, Message>)) {
    let (Message::NoteOn { note, .. } | Message::NoteOff { note, .. }) = *message else {
        return next(message);
    };
    for &interval in intervals {
        // Results outside 0..=127 are dropped.
        let Some(shifted) = note.checked_add_signed(interval).filter(|n| *n <= 127) else {
            continue;
        };
        let mut copy = message.clone().into_owned();
        if let Message::NoteOn { note, .. } | Message::NoteOff { note, .. } = &mut copy {
            *note = shifted;
        }
        next(Cow::Owned(copy));
    }
}

/// A filter keeps only channel messages that match all its parameters.
fn keeps(
    kind: Option<MessageType>,
    channels: Option<&[u8]>,
    cc: Option<&[u8]>,
    message: &Message,
) -> bool {
    let Some(channel) = message.channel() else {
        return false;
    };
    let kind_matches = match kind {
        None => true,
        Some(MessageType::Note) => {
            matches!(message, Message::NoteOn { .. } | Message::NoteOff { .. })
        }
        Some(MessageType::Cc) => matches!(message, Message::ControlChange { .. }),
        Some(MessageType::PitchBend) => matches!(message, Message::PitchBend { .. }),
        Some(MessageType::Program) => matches!(message, Message::ProgramChange { .. }),
        Some(MessageType::Aftertouch) => matches!(
            message,
            Message::PolyPressure { .. } | Message::ChannelPressure { .. }
        ),
    };
    let cc_matches = cc.is_none_or(|numbers| {
        matches!(message, Message::ControlChange { number, .. } if numbers.contains(number))
    });
    kind_matches && cc_matches && channels.is_none_or(|list| list.contains(&channel))
}
