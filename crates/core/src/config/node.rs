//! The nodes of a flow, as written in a patch.

use std::ops::Range;

use toml::{Spanned, Value};

use super::fields::{Fields, Problems, RawTable};
use super::params::{number, signed_unit, unit};
use super::patch::PortType;
use crate::value::{TypeSet, ValueType};

const BIPOLAR: TypeSet = TypeSet::of(&[ValueType::Bipolar]);

/// What the nodes that calculate take. A switch is read as 0 or 1.
const NUMERIC: TypeSet = TypeSet::of(&[ValueType::OnOff, ValueType::Unipolar, ValueType::Bipolar]);

/// MIDI velocity 100.
const DEFAULT_VELOCITY: f64 = 100.0 / 127.0;

/// What `curve` can turn a value into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveType {
    Unipolar,
    Bipolar,
}

/// How several controls make one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Sum,
    /// The first minus all the others.
    Diff,
    Avg,
    Mul,
    Min,
    Max,
}

/// What becomes of a note that is not in the scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outside {
    /// To the nearest note of the scale, the lower one if there are two.
    Move,
    Drop,
}

/// The notes of a scale: bit n is n semitones above the root, in any octave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Degrees(i16);

impl Degrees {
    #[must_use]
    pub fn new(intervals: &[i8]) -> Self {
        let bits = intervals
            .iter()
            .map(|interval| 1 << interval.rem_euclid(12));
        Self(bits.fold(0, |all, bit: i16| all | bit))
    }

    pub(crate) fn contains(self, root: u8, note: u8) -> bool {
        let semitones = (i16::from(note) - i16::from(root)).rem_euclid(12);
        self.0 & (1 << semitones) != 0
    }
}

/// An input of the patch that a node reads besides the value it receives.
#[derive(Clone, Debug, PartialEq)]
pub struct Operand {
    pub input: String,
    /// `None` until its control moves: a MIDI controller does not tell its
    /// position at startup.
    pub value: Option<f64>,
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
        /// The centre of a bipolar value always gives 0.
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
    /// Calculates with the value received and other inputs.
    Combine {
        operation: Operation,
        with: Vec<Operand>,
        /// Whether one of the values is bipolar, and so the result.
        bipolar: bool,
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
    ToPitchBend {
        channel: u8,
    },
    /// Channel pressure.
    ToAftertouch {
        channel: u8,
    },
    ToProgram {
        channel: u8,
    },
    Chord {
        intervals: Vec<i8>,
    },
    Transpose {
        semitones: i8,
    },
    /// Keeps the keys from `first` up to the one before `below`.
    Split {
        first: u8,
        /// 128 for the whole top of the keyboard.
        below: u8,
    },
    /// Keeps the notes in a scale.
    Scale {
        root: u8,
        degrees: Degrees,
        outside: Outside,
    },
    /// Changes the velocity of the note ons, following points.
    Velocity {
        /// From 0 to 1, in increasing order.
        points: Vec<f64>,
        out: Vec<f64>,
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
    Semitones,
    First,
    Below,
    Root,
    Out(usize),
    Channels(usize),
    Ccs(usize),
    ExceptCcs(usize),
    /// An input of the patch, never a parameter.
    With(usize),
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
            ("semitones", None) => Self::Semitones,
            ("first", None) => Self::First,
            ("below", None) => Self::Below,
            ("root", None) => Self::Root,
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
    /// Usually 0 to 1, or -1 to 1 if it is bipolar.
    Number(f64),
    Intervals(Vec<i8>),
    Semitones(i8),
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
                | Self::ToPitchBend { channel }
                | Self::ToAftertouch { channel }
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
            (
                Setting::Number(number),
                Slot::Out(i),
                Self::Curve { out, .. } | Self::Velocity { out, .. },
            ) => out[i] = *number,
            (Setting::Number(number), Slot::With(i), Self::Combine { with, .. }) => {
                with[i].value = Some(*number);
            }
            (Setting::Intervals(new), Slot::Intervals, Self::Chord { intervals }) => {
                // Keeps the allocation.
                intervals.clear();
                intervals.extend_from_slice(new);
            }
            (Setting::Semitones(new), Slot::Semitones, Self::Transpose { semitones }) => {
                *semitones = *new;
            }
            (Setting::Id(id), Slot::First, Self::Split { first, .. }) => *first = *id,
            (Setting::Id(id), Slot::Below, Self::Split { below, .. }) => *below = *id,
            (Setting::Id(id), Slot::Root, Self::Scale { root, .. }) => *root = *id,
            (Setting::Intervals(new), Slot::Intervals, Self::Scale { degrees, .. }) => {
                *degrees = Degrees::new(new);
            }
            _ => debug_assert!(false, "{slot:?} does not fit"),
        }
    }

    /// Exchanges the setting that decides the note, the zone or the channel of
    /// a key with `other`. A slot of another kind is left as it is.
    pub(crate) fn exchange(&mut self, slot: Slot, other: &mut i16) {
        if let (Slot::Semitones, Self::Transpose { semitones }) = (slot, &mut *self) {
            if let Ok(new) = i8::try_from(*other) {
                *other = std::mem::replace(semitones, new).into();
            }
            return;
        }
        if let (Slot::Intervals, Self::Scale { degrees, .. }) = (slot, &mut *self) {
            return std::mem::swap(&mut degrees.0, other);
        }
        let ((Slot::Channel, Self::SetChannel { channel: id })
        | (Slot::First, Self::Split { first: id, .. })
        | (Slot::Below, Self::Split { below: id, .. })
        | (Slot::Root, Self::Scale { root: id, .. })) = (slot, self)
        else {
            return;
        };
        if let Ok(new) = u8::try_from(*other) {
            *other = std::mem::replace(id, new).into();
        }
    }

    pub(super) const fn accepts(&self) -> TypeSet {
        match self {
            // Polyphonic pressure also names a note.
            Self::Filter { .. }
            | Self::SetChannel { .. }
            | Self::Transpose { .. }
            | Self::Split { .. }
            | Self::Scale { .. } => TypeSet::MIDI,
            Self::Range { .. }
            | Self::Curve { .. }
            | Self::Combine { .. }
            | Self::ToCc { .. }
            | Self::ToPitchBend { .. } => NUMERIC,
            // It has no centre, so half of a bipolar value would be lost.
            Self::ToAftertouch { .. } => TypeSet::of(&[ValueType::OnOff, ValueType::Unipolar]),
            Self::ToProgram { .. } => TypeSet::of(&[ValueType::Selector]),
            Self::ToNote { .. } => TypeSet::of(&[ValueType::OnOff]),
            Self::Chord { .. } | Self::Velocity { .. } => TypeSet::of(&[ValueType::Note]),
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
            Self::SetChannel { .. }
            | Self::Chord { .. }
            | Self::Transpose { .. }
            | Self::Split { .. }
            | Self::Velocity { .. }
            | Self::Scale { .. } => accepted,
            Self::Curve {
                gives: Some(CurveType::Unipolar),
                ..
            } => TypeSet::of(&[ValueType::Unipolar]),
            Self::Curve {
                gives: Some(CurveType::Bipolar),
                ..
            }
            | Self::Combine { bipolar: true, .. } => BIPOLAR,
            Self::Range { .. } | Self::Curve { gives: None, .. } | Self::Combine { .. } => {
                let kept = accepted.intersection(BIPOLAR);
                if accepted.difference(BIPOLAR).is_empty() {
                    kept
                } else {
                    kept.union(TypeSet::of(&[ValueType::Unipolar]))
                }
            }
            Self::ToCc { .. }
            | Self::ToPitchBend { .. }
            | Self::ToAftertouch { .. }
            | Self::ToProgram { .. } => TypeSet::of(&[ValueType::Midi]),
            Self::ToNote { .. } => TypeSet::of(&[ValueType::Note]),
        };
        passed.union(produced)
    }
}

type Read = fn(&mut Fields, Range<usize>) -> Option<Node>;

/// Each node with the function that reads its settings, which receives the
/// place of the node in the file. Each has a page in `docs/nodes/`.
const NODES: [(&str, Read); 20] = [
    ("filter", filter),
    ("set_channel", |fields, _| {
        channel(fields).map(|channel| Node::SetChannel { channel })
    }),
    ("chord", |fields, _| chord(fields)),
    ("transpose", |fields, _| {
        let semitones = fields.required("semitones");
        fields
            .integer("semitones", semitones, -127..=127)
            .map(|semitones| Node::Transpose { semitones })
    }),
    ("split", split),
    ("scale", |fields, _| scale(fields)),
    ("velocity", |fields, _| {
        points(fields, false).map(|(points, out)| Node::Velocity { points, out })
    }),
    ("range", |fields, _| {
        range(fields).map(|out| Node::Range { out })
    }),
    ("curve", |fields, _| curve(fields)),
    ("sum", |fields, _| combine(fields, Operation::Sum)),
    ("diff", |fields, _| combine(fields, Operation::Diff)),
    ("avg", |fields, _| combine(fields, Operation::Avg)),
    ("mul", |fields, _| combine(fields, Operation::Mul)),
    ("min", |fields, _| combine(fields, Operation::Min)),
    ("max", |fields, _| combine(fields, Operation::Max)),
    ("to_cc", |fields, _| to_cc(fields)),
    ("to_note", |fields, _| to_note(fields)),
    ("to_pitchbend", |fields, _| {
        channel(fields).map(|channel| Node::ToPitchBend { channel })
    }),
    ("to_aftertouch", |fields, _| {
        channel(fields).map(|channel| Node::ToAftertouch { channel })
    }),
    ("to_program", |fields, _| {
        channel(fields).map(|channel| Node::ToProgram { channel })
    }),
];

impl Node {
    /// The numbers of `out`, if it has some.
    pub(super) fn out(&self) -> &[f64] {
        match self {
            Self::Range { out } => out,
            Self::Curve { out, .. } | Self::Velocity { out, .. } => out,
            _ => &[],
        }
    }

    /// Whether `first` and `below` leave no key between them. A split point at
    /// either end of the keyboard is a way not to split.
    pub(super) fn check_zone(&self) -> Result<(), String> {
        match self {
            Self::Split { first, below } if *first > 0 && first >= below => Err(format!(
                "`first` ({first}) must be lower than `below` ({below})"
            )),
            _ => Ok(()),
        }
    }

    /// The other inputs it reads.
    pub(super) fn with(&self) -> &[Operand] {
        match self {
            Self::Combine { with, .. } => with,
            _ => &[],
        }
    }

    /// Checks the inputs named by `with`, whose types `kind` gives, and finds
    /// the type of the result for a node that receives `input`.
    pub(super) fn connect(
        &mut self,
        input: TypeSet,
        kind: impl Fn(&str) -> Option<PortType>,
    ) -> Result<(), String> {
        let Self::Combine { with, bipolar, .. } = self else {
            return Ok(());
        };
        *bipolar = !input.intersection(BIPOLAR).is_empty();
        for Operand { input: name, .. } in with {
            match kind(name) {
                None => return Err(format!("`with`: unknown input `{name}`")),
                Some(PortType::Bipolar) => *bipolar = true,
                Some(PortType::Unipolar | PortType::OnOff) => {}
                Some(other) => {
                    return Err(format!(
                        "`with`: input `{name}` is {} (expected unipolar, bipolar or on_off)",
                        other.name()
                    ));
                }
            }
        }
        Ok(())
    }

    /// Whether the points of `curve` cover the travel of the type received.
    pub(super) fn check(&self, input: TypeSet) -> Result<(), String> {
        let Self::Curve { points, .. } = self else {
            return Ok(());
        };
        let bipolar = !input.intersection(BIPOLAR).is_empty();
        if bipolar == (points[0] < 0.0) {
            return Ok(());
        }
        let start = if bipolar { "-1" } else { "0" };
        Err(format!(
            "`in` must start with {start}, because it receives {input}"
        ))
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
    intervals(fields).map(|intervals| Node::Chord { intervals })
}

fn intervals(fields: &mut Fields) -> Option<Vec<i8>> {
    let intervals = fields.required("intervals")?;
    let span = intervals.span();
    let intervals: Vec<i8> = fields.integers("intervals", Some(intervals), -127..=127)?;
    if (1..intervals.len()).any(|i| intervals[..i].contains(&intervals[i])) {
        fields.error(span, "`intervals` contains the same number twice");
        return None;
    }
    Some(intervals)
}

fn scale(fields: &mut Fields) -> Option<Node> {
    let root = fields.required("root");
    let root = fields.integer("root", root, 0..=127);
    let intervals = intervals(fields);
    let outside = match fields.optional("outside") {
        None => Some(Outside::Move),
        Some(value) => {
            let text = fields.string("outside", Some(value))?;
            let outside = match text.get_ref().as_str() {
                "move" => Some(Outside::Move),
                "drop" => Some(Outside::Drop),
                _ => None,
            };
            if outside.is_none() {
                fields.error(text.span(), "`outside` must be move or drop");
            }
            outside
        }
    };
    let ((root, intervals), outside) = root.zip(intervals).zip(outside)?;
    Some(Node::Scale {
        root,
        degrees: Degrees::new(&intervals),
        outside,
    })
}

fn split(fields: &mut Fields, span: Range<usize>) -> Option<Node> {
    let [first, below] = ["first", "below"].map(|key| fields.optional(key));
    if first.is_none() && below.is_none() {
        fields.error(span, "needs `first`, `below` or both");
        return None;
    }
    let mut note = |key, value: Option<_>, default| match value {
        Some(value) => fields.integer(key, Some(value), 0..=127),
        None => Some(default),
    };
    let (first, below) = (note("first", first, 0), note("below", below, 128));
    let (first, below) = first.zip(below)?;
    Some(Node::Split { first, below })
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
        let numbers: Option<Vec<f64>> = items.iter().map(number).collect();
        <[f64; 2]>::try_from(numbers?).ok()
    });
    if numbers.is_none() {
        fields.error(value.span(), "`out` must be two numbers");
    }
    numbers
}

fn curve(fields: &mut Fields) -> Option<Node> {
    let points = points(fields, true);
    let gives = match fields.optional("as") {
        None => Some(None),
        Some(value) => {
            let text = fields.string("as", Some(value))?;
            let gives = match text.get_ref().as_str() {
                "unipolar" => Some(CurveType::Unipolar),
                "bipolar" => Some(CurveType::Bipolar),
                _ => None,
            };
            if gives.is_none() {
                fields.error(text.span(), "`as` must be unipolar or bipolar");
            }
            gives.map(Some)
        }
    };
    let ((points, out), gives) = points.zip(gives)?;
    Some(Node::Curve { points, out, gives })
}

/// The points `in` and `out`. For a `control`, which may be bipolar, `in` is
/// required. Otherwise it covers 0 to 1 by default.
fn points(fields: &mut Fields, control: bool) -> Option<(Vec<f64>, Vec<f64>)> {
    let mut list = |key: &str, read: fn(&Value) -> Option<f64>, range: &str| {
        let value = if key == "in" && !control {
            fields.optional(key)
        } else {
            Some(fields.required(key)?)
        };
        let Some(value) = value else {
            return Some((vec![0.0, 1.0], 0..0));
        };
        let numbers: Option<Vec<f64>> = value
            .get_ref()
            .as_array()
            .filter(|items| (2..=16).contains(&items.len()))
            .and_then(|items| items.iter().map(read).collect());
        if numbers.is_none() {
            let reason = format!("`{key}` must be a list of 2 to 16 numbers{range}");
            fields.error(value.span(), reason);
        }
        Some((numbers?, value.span()))
    };
    let (read, range): (fn(&Value) -> _, _) = if control {
        (signed_unit, " from -1 to 1")
    } else {
        (unit, " from 0 to 1")
    };
    let (points, out) = (list("in", read, range), list("out", number, ""));
    let ((points, points_span), (out, out_span)) = points.zip(out)?;
    let (first, last) = (points[0], points[points.len() - 1]);
    if (first != 0.0 && first > -1.0) || last < 1.0 {
        let reason = if control {
            "`in` must start with 0, or -1 for a bipolar value, and end with 1"
        } else {
            "`in` must start with 0 and end with 1"
        };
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
    Some((points, out))
}

/// `with` names one or several inputs, which [`Node::connect`] checks.
fn combine(fields: &mut Fields, operation: Operation) -> Option<Node> {
    let value = fields.required("with")?;
    let names: Option<Vec<&str>> = match value.get_ref() {
        Value::String(name) => Some(vec![name]),
        Value::Array(items) if !items.is_empty() => items.iter().map(Value::as_str).collect(),
        _ => None,
    };
    let Some(names) = names else {
        let reason = "`with` must be the name of an input or a list of names";
        fields.error(value.span(), reason);
        return None;
    };
    if let Some(i) = (1..names.len()).find(|i| names[..*i].contains(&names[*i])) {
        let reason = format!("`with` contains `{}` twice", names[i]);
        fields.error(value.span(), reason);
        return None;
    }
    let operand = |name: &&str| Operand {
        input: (*name).to_owned(),
        value: None,
    };
    Some(Node::Combine {
        operation,
        with: names.iter().map(operand).collect(),
        bipolar: false,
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
