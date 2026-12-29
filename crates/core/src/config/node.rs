//! The nodes of a flow, as written in a patch.

use std::ops::Range;

use toml::Spanned;

use super::fields::{Fields, Problems, RawTable};
use super::params::{signed_unit, unit};
use crate::value::{TypeSet, ValueType};

const BIPOLAR: TypeSet = TypeSet::of(&[ValueType::Bipolar]);

/// MIDI velocity 100.
const DEFAULT_VELOCITY: f64 = 100.0 / 127.0;

/// What `curve` can turn a value into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveType {
    Numeric,
    Bipolar,
}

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
        /// Results for both ends of the travel. The first may be the larger.
        /// Negative only for a bipolar value, whose centre always gives 0.
        out: [f64; 2],
    },
    /// Straight lines between points.
    Curve {
        /// From 0 or -1 to 1, strictly increasing.
        points: Vec<f64>,
        /// The result at each point.
        out: Vec<f64>,
        /// `None` keeps the type received.
        gives: Option<CurveType>,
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
    /// 0 to 1, or -1 to 1 if it is bipolar.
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
            (Setting::Number(number), Slot::Out(i), Self::Curve { out, .. }) => out[i] = *number,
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
            Self::Range { .. } | Self::Curve { .. } | Self::ToCc { .. } => {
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
            Self::Curve {
                gives: Some(CurveType::Numeric),
                ..
            } => TypeSet::of(&[ValueType::Unipolar]),
            Self::Curve {
                gives: Some(CurveType::Bipolar),
                ..
            } => BIPOLAR,
            Self::Range { .. } | Self::Curve { gives: None, .. } => {
                let kept = accepted.intersection(BIPOLAR);
                if accepted.difference(BIPOLAR).is_empty() {
                    kept
                } else {
                    kept.union(TypeSet::of(&[ValueType::Unipolar]))
                }
            }
            Self::ToCc { .. } | Self::ToProgram { .. } => TypeSet::of(&[ValueType::Midi]),
            Self::ToNote { .. } => TypeSet::of(&[ValueType::Note]),
        };
        passed.union(produced)
    }
}

type Read = fn(&mut Fields, Range<usize>) -> Option<Node>;

/// Each node with the function that reads its settings, which receives the
/// place of the node in the file. Each has a page in `docs/nodes/`.
const NODES: [(&str, Read); 8] = [
    ("filter", filter),
    ("set_channel", |fields, _| {
        channel(fields).map(|channel| Node::SetChannel { channel })
    }),
    ("chord", |fields, _| chord(fields)),
    ("range", |fields, _| {
        range(fields).map(|out| Node::Range { out })
    }),
    ("curve", |fields, _| curve(fields)),
    ("to_cc", |fields, _| to_cc(fields)),
    ("to_note", |fields, _| to_note(fields)),
    ("to_program", |fields, _| {
        channel(fields).map(|channel| Node::ToProgram { channel })
    }),
];

impl Node {
    /// Whether the numbers of `range` and `curve` suit the type received.
    /// `negative` says that a parameter used in `out` can be below 0.
    pub(super) fn check(&self, input: TypeSet, negative: bool) -> Result<(), String> {
        let (out, gives): (&[f64], _) = match self {
            Self::Range { out } => (out, None),
            Self::Curve { points, out, gives } => {
                let bipolar = !input.intersection(BIPOLAR).is_empty();
                if bipolar != (points[0] < 0.0) {
                    let start = if bipolar { "-1" } else { "0" };
                    return Err(format!(
                        "`in` must start with {start}, because it receives {input}"
                    ));
                }
                (out, *gives)
            }
            _ => return Ok(()),
        };
        if !negative && out.iter().all(|end| *end >= 0.0) {
            return Ok(());
        }
        match gives {
            Some(CurveType::Bipolar) => Ok(()),
            Some(CurveType::Numeric) => {
                Err("`out` cannot be negative with `as = \"numeric\"`".into())
            }
            None if input.intersection(BIPOLAR).is_empty() => Err(format!(
                "`out` cannot be negative, because it receives {input}"
            )),
            None => Ok(()),
        }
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

    let Some((_, read)) = NODES.iter().find(|(known, _)| *known == name) else {
        let known: Vec<&str> = NODES.iter().map(|(known, _)| *known).collect();
        let reason = format!("unknown node (expected {})", known.join(", "));
        fields.error(name_span, reason);
        return None;
    };
    let node = read(&mut fields, span);
    fields.finish();
    Some((name, node?))
}

fn to_cc(fields: &mut Fields) -> Option<Node> {
    let cc = fields.required("cc");
    let cc = fields.integer("cc", cc, 0..=127);
    let channel = channel(fields);
    cc.zip(channel)
        .map(|(cc, channel)| Node::ToCc { cc, channel })
}

fn chord(fields: &mut Fields) -> Option<Node> {
    let intervals = fields.required("intervals")?;
    let span = intervals.span();
    let intervals: Vec<i8> = fields.integers("intervals", Some(intervals), -127..=127)?;
    if (1..intervals.len()).any(|i| intervals[..i].contains(&intervals[i])) {
        fields.error(span, "`intervals` contains the same number twice");
        return None;
    }
    Some(Node::Chord { intervals })
}

fn channel(fields: &mut Fields) -> Option<u8> {
    let channel = fields.required("channel");
    fields.integer("channel", channel, 1..=16)
}

fn filter(fields: &mut Fields, span: Range<usize>) -> Option<Node> {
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
        let numbers: Option<Vec<f64>> = items.iter().map(signed_unit).collect();
        <[f64; 2]>::try_from(numbers?).ok()
    });
    if numbers.is_none() {
        fields.error(
            value.span(),
            "`out` must be two numbers from 0 to 1, or from -1 to 1 for a bipolar value",
        );
    }
    numbers
}

fn curve(fields: &mut Fields) -> Option<Node> {
    let mut list = |key: &str| {
        let value = fields.required(key)?;
        let numbers: Option<Vec<f64>> = value
            .get_ref()
            .as_array()
            .filter(|items| (2..=16).contains(&items.len()))
            .and_then(|items| items.iter().map(signed_unit).collect());
        if numbers.is_none() {
            let reason = format!("`{key}` must be a list of 2 to 16 numbers from -1 to 1");
            fields.error(value.span(), reason);
        }
        Some((numbers?, value.span()))
    };
    let (points, out) = (list("in"), list("out"));
    let gives = match fields.optional("as") {
        None => Some(None),
        Some(value) => {
            let text = fields.string("as", Some(value))?;
            let gives = match text.get_ref().as_str() {
                "numeric" => Some(CurveType::Numeric),
                "bipolar" => Some(CurveType::Bipolar),
                _ => None,
            };
            if gives.is_none() {
                fields.error(text.span(), "`as` must be numeric or bipolar");
            }
            gives.map(Some)
        }
    };
    let ((points, points_span), (out, out_span)) = points.zip(out)?;
    let (first, last) = (points[0], points[points.len() - 1]);
    if (first != 0.0 && first > -1.0) || last < 1.0 {
        let reason = "`in` must start with 0, or -1 for a bipolar value, and end with 1";
        fields.error(points_span, reason);
        return None;
    }
    if points.windows(2).any(|pair| pair[0] >= pair[1]) {
        fields.error(points_span, "`in` must be in increasing order");
        return None;
    }
    if points.len() != out.len() {
        let reason = format!(
            "`out` must have as many numbers as `in`: {}, not {}",
            points.len(),
            out.len()
        );
        fields.error(out_span, reason);
        return None;
    }
    Some(Node::Curve {
        points,
        out,
        gives: gives?,
    })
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    #[test]
    fn each_node_has_a_page() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/nodes");
        let pages: BTreeSet<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .filter(|name| name != "README.md")
            .collect();
        let nodes: BTreeSet<String> = NODES.iter().map(|(name, _)| format!("{name}.md")).collect();
        assert_eq!(pages, nodes);

        let index = std::fs::read_to_string(dir.join("README.md")).unwrap();
        for (name, _) in NODES {
            assert!(index.contains(&format!("[`{name}`]({name}.md)")), "{name}");
        }
    }
}
