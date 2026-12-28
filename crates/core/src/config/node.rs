//! The nodes of a flow, as written in a patch.

use toml::Spanned;

use super::fields::{Fields, Problems, RawTable};
use super::params::unit;
use crate::value::{TypeSet, ValueType};

/// MIDI velocity 100.
const DEFAULT_VELOCITY: f64 = 100.0 / 127.0;

/// Channels are 1 to 16, as in the files.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Filter {
        message: Option<MessageType>,
        /// `None` keeps every channel.
        channels: Option<Vec<u8>>,
        /// `None` keeps every controller.
        cc: Option<Vec<u8>>,
        /// Controllers to drop. Alone, it lets every other message through.
        except_cc: Option<Vec<u8>>,
    },
    SetChannel {
        channel: u8,
    },
    Range {
        /// Values for an input of 0 and 1. The first may be the larger.
        out: [f64; 2],
    },
    ToCc {
        cc: u8,
        channel: u8,
    },
    ToNote {
        note: u8,
        channel: u8,
        /// 0 to 1.
        velocity: f64,
    },
    ToProgram {
        channel: u8,
    },
    Chord {
        intervals: Vec<i8>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageType {
    Note,
    Cc,
    PitchBend,
    Program,
    /// Channel and polyphonic pressure.
    Aftertouch,
}

/// A place in a node that a parameter can fill. A number is a position in a
/// list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Channel,
    Note,
    Cc,
    Velocity,
    Intervals,
    Out(usize),
    Channels(usize),
    Ccs(usize),
    ExceptCcs(usize),
}

impl Slot {
    /// `index` is the position in the list `key`, if it is one.
    pub(super) fn of(key: &str, index: Option<usize>) -> Option<Self> {
        Some(match (key, index) {
            ("channel", None) => Self::Channel,
            ("note", None) => Self::Note,
            ("cc", None) => Self::Cc,
            ("velocity", None) => Self::Velocity,
            ("intervals", None) => Self::Intervals,
            ("out", Some(i)) => Self::Out(i),
            ("channels", Some(i)) => Self::Channels(i),
            ("cc", Some(i)) => Self::Ccs(i),
            ("except_cc", Some(i)) => Self::ExceptCcs(i),
            _ => return None,
        })
    }
}

/// What a slot receives.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    /// A channel, a note or a controller number.
    Id(u8),
    /// 0 to 1.
    Number(f64),
    Intervals(Vec<i8>),
}

impl Node {
    /// Changes one setting. A valid configuration only names slots that the
    /// node has.
    pub(crate) fn set(&mut self, slot: Slot, setting: &Setting) {
        match (setting, slot, self) {
            (
                Setting::Id(id),
                Slot::Channel,
                Self::SetChannel { channel }
                | Self::ToCc { channel, .. }
                | Self::ToNote { channel, .. }
                | Self::ToProgram { channel },
            ) => *channel = *id,
            (Setting::Id(id), Slot::Note, Self::ToNote { note, .. }) => *note = *id,
            (Setting::Id(id), Slot::Cc, Self::ToCc { cc, .. }) => *cc = *id,
            (
                Setting::Id(id),
                Slot::Channels(i),
                Self::Filter {
                    channels: Some(list),
                    ..
                },
            )
            | (Setting::Id(id), Slot::Ccs(i), Self::Filter { cc: Some(list), .. })
            | (
                Setting::Id(id),
                Slot::ExceptCcs(i),
                Self::Filter {
                    except_cc: Some(list),
                    ..
                },
            ) => list[i] = *id,
            (Setting::Number(number), Slot::Velocity, Self::ToNote { velocity, .. }) => {
                *velocity = *number;
            }
            (Setting::Number(number), Slot::Out(i), Self::Range { out }) => out[i] = *number,
            (Setting::Intervals(new), Slot::Intervals, Self::Chord { intervals }) => {
                // Keeps the allocation.
                intervals.clear();
                intervals.extend_from_slice(new);
            }
            _ => debug_assert!(false, "{slot:?} does not fit"),
        }
    }

    pub(super) const fn accepts(&self) -> TypeSet {
        match self {
            Self::Filter { .. } | Self::SetChannel { .. } => TypeSet::MIDI,
            Self::Range { .. } => TypeSet::of(&[ValueType::OnOff, ValueType::Unipolar]),
            Self::ToCc { .. } => {
                TypeSet::of(&[ValueType::OnOff, ValueType::Unipolar, ValueType::Bipolar])
            }
            Self::ToProgram { .. } => TypeSet::of(&[ValueType::Selector]),
            Self::ToNote { .. } => TypeSet::of(&[ValueType::OnOff]),
            Self::Chord { .. } => TypeSet::of(&[ValueType::Note]),
        }
    }

    /// The types after this node, which passes what it does not accept.
    pub(super) const fn output(&self, input: TypeSet) -> TypeSet {
        let accepted = input.intersection(self.accepts());
        let passed = input.difference(self.accepts());
        let produced = match self {
            Self::Filter { message, .. } => match message {
                None => accepted,
                Some(MessageType::Note) => accepted.intersection(TypeSet::of(&[ValueType::Note])),
                Some(_) => accepted.intersection(TypeSet::of(&[ValueType::Midi])),
            },
            Self::SetChannel { .. } | Self::Chord { .. } => accepted,
            Self::Range { .. } => TypeSet::of(&[ValueType::Unipolar]),
            Self::ToCc { .. } | Self::ToProgram { .. } => TypeSet::of(&[ValueType::Midi]),
            Self::ToNote { .. } => TypeSet::of(&[ValueType::Note]),
        };
        passed.union(produced)
    }
}

/// Parameters are already replaced by their values.
pub(super) fn parse(raw: Spanned<RawTable>, problems: &mut Problems) -> Option<(String, Node)> {
    let span = raw.span();
    let mut fields = Fields::new(raw.into_inner(), span.clone(), "node".into(), problems);
    let value = fields.required("node");
    let name = fields.string("node", value)?;
    let name_span = name.span();
    let name = name.into_inner();
    fields.set_owner(format!("node `{name}`"));

    let node = match name.as_str() {
        "filter" => filter(&mut fields, span),
        "set_channel" => channel(&mut fields).map(|channel| Node::SetChannel { channel }),
        "range" => range(&mut fields).map(|out| Node::Range { out }),
        "to_cc" => {
            let cc = fields.required("cc");
            let cc = fields.integer("cc", cc, 0..=127);
            let channel = channel(&mut fields);
            cc.zip(channel)
                .map(|(cc, channel)| Node::ToCc { cc, channel })
        }
        "to_note" => to_note(&mut fields),
        "to_program" => channel(&mut fields).map(|channel| Node::ToProgram { channel }),
        "chord" => {
            let intervals = fields.required("intervals");
            let span = intervals.as_ref().map(Spanned::span);
            let intervals: Option<Vec<i8>> = fields.integers("intervals", intervals, -127..=127);
            if let Some(list) = &intervals
                && let Some(span) = span
                && (1..list.len()).any(|i| list[..i].contains(&list[i]))
            {
                fields.error(span, "`intervals` contains the same number twice");
                return None;
            }
            intervals.map(|intervals| Node::Chord { intervals })
        }
        _ => {
            fields.error(name_span, "unknown node");
            return None;
        }
    };
    fields.finish();
    Some((name, node?))
}

fn channel(fields: &mut Fields) -> Option<u8> {
    let channel = fields.required("channel");
    fields.integer("channel", channel, 1..=16)
}

fn filter(fields: &mut Fields, span: std::ops::Range<usize>) -> Option<Node> {
    let raw_type = fields.optional("type");
    let raw_channels = fields.optional("channels");
    let raw_cc = fields.optional("cc");
    let raw_except = fields.optional("except_cc");
    if raw_type.is_none() && raw_channels.is_none() && raw_cc.is_none() && raw_except.is_none() {
        fields.error(span, "needs `type`, `channels`, `cc` or `except_cc`");
        return None;
    }
    let given = (
        raw_type.is_some(),
        raw_channels.is_some(),
        raw_cc.as_ref().map(Spanned::span),
        raw_except.as_ref().map(Spanned::span),
    );

    let message = fields.string("type", raw_type).and_then(|text| {
        let message = match text.get_ref().as_str() {
            "note" => MessageType::Note,
            "cc" => MessageType::Cc,
            "pitchbend" => MessageType::PitchBend,
            "program" => MessageType::Program,
            "aftertouch" => MessageType::Aftertouch,
            other => {
                let reason = format!(
                    "unknown type `{other}` (expected note, cc, pitchbend, program or aftertouch)"
                );
                fields.error(text.span(), reason);
                return None;
            }
        };
        Some(message)
    });
    let channels = fields.integers("channels", raw_channels, 1..=16);
    let cc = fields.integers("cc", raw_cc, 0..=127);
    let except_cc = fields.integers("except_cc", raw_except, 0..=127);

    if let Some(cc_span) = given.2.clone()
        && (!given.0 || message.is_some_and(|m| m != MessageType::Cc))
    {
        fields.error(cc_span, "`cc` needs `type = \"cc\"`");
        return None;
    }
    if let Some(except_span) = given.3.clone()
        && (given.2.is_some() || message.is_some_and(|m| m != MessageType::Cc))
    {
        let reason = "`except_cc` cannot be used with `cc` or with a `type` other than \"cc\"";
        fields.error(except_span, reason);
        return None;
    }
    let valid = message.is_some() == given.0
        && channels.is_some() == given.1
        && cc.is_some() == given.2.is_some()
        && except_cc.is_some() == given.3.is_some();
    valid.then_some(Node::Filter {
        message,
        channels,
        cc,
        except_cc,
    })
}

fn range(fields: &mut Fields) -> Option<[f64; 2]> {
    let value = fields.required("out")?;
    let numbers = value.get_ref().as_array().and_then(|items| {
        let numbers: Option<Vec<f64>> = items.iter().map(unit).collect();
        <[f64; 2]>::try_from(numbers?).ok()
    });
    if numbers.is_none() {
        fields.error(value.span(), "`out` must be two numbers from 0 to 1");
    }
    numbers
}

fn to_note(fields: &mut Fields) -> Option<Node> {
    let note = fields.required("note");
    let note = fields.integer("note", note, 0..=127);
    let channel = channel(fields);
    let velocity = match fields.optional("velocity") {
        Some(value) => {
            let velocity = unit(value.get_ref());
            if velocity.is_none() {
                fields.error(value.span(), "`velocity` must be a number from 0 to 1");
            }
            velocity
        }
        None => Some(DEFAULT_VELOCITY),
    };
    Some(Node::ToNote {
        note: note?,
        channel: channel?,
        velocity: velocity?,
    })
}
