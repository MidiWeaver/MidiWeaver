//! The nodes of a route, applied to one message at a time.

use std::borrow::Cow;

use crate::config::{self, MessageType};
use crate::midi::Message;

#[derive(Debug)]
pub(crate) enum Node {
    Filter {
        message: Option<MessageType>,
        channels: Option<Vec<u8>>,
        cc: Option<Vec<u8>>,
    },
    SetChannel(u8),
    Chord(Vec<i8>),
}

impl Node {
    /// The name of the node if it cannot run yet.
    pub fn new(node: &config::Node) -> Result<Self, &'static str> {
        match node {
            config::Node::Filter {
                message,
                channels,
                cc,
            } => Ok(Self::Filter {
                message: *message,
                channels: channels.clone(),
                cc: cc.clone(),
            }),
            config::Node::SetChannel { channel } => Ok(Self::SetChannel(*channel)),
            config::Node::Range { .. } => Err("range"),
            config::Node::ToCc { .. } => Err("to_cc"),
            config::Node::ToNote { .. } => Err("to_note"),
            config::Node::Chord { intervals } => Ok(Self::Chord(intervals.clone())),
        }
    }

    /// Passes each resulting message to `next`. Does not allocate: only channel
    /// messages are copied.
    pub fn apply<'a>(&self, mut message: Cow<'a, Message>, next: &mut dyn FnMut(Cow<'a, Message>)) {
        match self {
            Self::Filter {
                message: kind,
                channels,
                cc,
            } => {
                if keeps(*kind, channels.as_deref(), cc.as_deref(), &message) {
                    next(message);
                }
            }
            Self::SetChannel(new) => {
                if message.channel().is_some_and(|old| old != *new)
                    && let Some(channel) = message.to_mut().channel_mut()
                {
                    *channel = *new;
                }
                next(message);
            }
            Self::Chord(intervals) => match *message {
                Message::NoteOn { note, .. } | Message::NoteOff { note, .. } => {
                    for &interval in intervals {
                        // Results outside 0..=127 are dropped.
                        let Some(shifted) = note.checked_add_signed(interval) else {
                            continue;
                        };
                        if shifted > 127 {
                            continue;
                        }
                        let mut copy = message.clone().into_owned();
                        if let Message::NoteOn { note, .. } | Message::NoteOff { note, .. } =
                            &mut copy
                        {
                            *note = shifted;
                        }
                        next(Cow::Owned(copy));
                    }
                }
                _ => next(message),
            },
        }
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
