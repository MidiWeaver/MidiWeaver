//! The nodes of a flow, applied to one signal at a time.

use std::borrow::Cow;
use std::time::Duration;

use crate::config::{
    CurveType, Degrees, Memory, MessageType, Node, Operand, Operation, Outside, Recall, Selection,
};
use crate::midi::{Message, RealTime};
use crate::value::{Time, Value};

/// What travels between two nodes.
#[derive(Debug)]
pub(crate) enum Signal<'a> {
    Midi(Cow<'a, Message>),
    /// A quantity, usually 0 to 1. A node may give a result outside: it is
    /// limited where it becomes MIDI.
    Number(f64),
    OnOff(bool),
    /// The same, usually -1 to 1, with a neutral position at 0.
    Bipolar(f64),
    /// Position of a selector, from 0.
    Position(u8),
    Duration(Time),
}

impl From<Value> for Signal<'_> {
    fn from(value: Value) -> Self {
        match value {
            Value::Number(value) => Self::Number(value),
            Value::Bipolar(value) => Self::Bipolar(value),
            Value::OnOff(on) => Self::OnOff(on),
            Value::Position(position) => Self::Position(position),
            Value::Duration(duration) => Self::Duration(duration),
        }
    }
}

impl Signal<'_> {
    /// Does not allocate for the messages that have a channel.
    pub fn into_owned(self) -> Signal<'static> {
        match self {
            Self::Midi(message) => Signal::Midi(Cow::Owned(message.into_owned())),
            Self::Number(value) => Signal::Number(value),
            Self::OnOff(closed) => Signal::OnOff(closed),
            Self::Bipolar(value) => Signal::Bipolar(value),
            Self::Position(position) => Signal::Position(position),
            Self::Duration(duration) => Signal::Duration(duration),
        }
    }

    pub const fn numeric(value: f64, bipolar: bool) -> Self {
        if bipolar {
            Self::Bipolar(value)
        } else {
            Self::Number(value)
        }
    }

    /// `None` for what is not a number from 0 to 1.
    pub const fn number(&self) -> Option<f64> {
        match self {
            Self::Midi(_) | Self::Bipolar(_) | Self::Position(_) | Self::Duration(_) => None,
            Self::Number(value) => Some(*value),
            Self::OnOff(closed) => Some(if *closed { 1.0 } else { 0.0 }),
        }
    }
}

/// Passes each result of `node` to `next`; a signal the node does not accept
/// passes unchanged. Does not allocate: only channel messages are copied.
pub(crate) fn apply<'a>(node: &Node, signal: Signal<'a>, next: &mut dyn FnMut(Signal<'a>)) {
    match node {
        Node::Filter { keep, except } => match signal {
            Signal::Midi(midi) if !keeps(keep, &midi) || drops(except, &midi) => {}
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
        Node::Range { out: [low, high] } => match (signal.number(), signal) {
            // Each side has its own scale, so that 0 stays neutral.
            (_, Signal::Bipolar(value)) => next(Signal::Bipolar(if value < 0.0 {
                -value * low
            } else {
                value * high
            })),
            (Some(value), _) => next(Signal::Number(low + value * (high - low))),
            (None, signal) => next(signal),
        },
        Node::Curve { points, out, gives } => {
            let (value, bipolar) = match (signal.number(), &signal) {
                (_, Signal::Bipolar(value)) => (*value, true),
                (Some(value), _) => (value, false),
                (None, _) => return next(signal),
            };
            let result = interpolate(points, out, value);
            next(match gives {
                Some(CurveType::Bipolar) => Signal::Bipolar(result),
                None if bipolar => Signal::Bipolar(result),
                _ => Signal::Number(result),
            });
        }
        Node::Abs => next(match signal {
            Signal::Bipolar(value) | Signal::Number(value) => Signal::Number(value.abs()),
            _ => signal,
        }),
        Node::Invert { positions } => next(match signal {
            Signal::Number(value) => Signal::Number(1.0 - value),
            Signal::Bipolar(value) => Signal::Bipolar(-value),
            Signal::OnOff(on) => Signal::OnOff(!on),
            Signal::Position(position) => Signal::Position(match positions {
                Some(positions) => (positions - 1).saturating_sub(position),
                None => position,
            }),
            _ => signal,
        }),
        Node::Map { from, out, memory } => {
            let value = match signal {
                Signal::OnOff(on) => Value::OnOff(on),
                Signal::Position(position) => Value::Position(position),
                _ => return next(signal),
            };
            // A type that it does not know, such as a selector for on and off.
            if std::mem::discriminant(&value) != std::mem::discriminant(&from[0]) {
                return next(signal);
            }
            let found = from.iter().position(|known| *known == value);
            let found = found.and_then(|place| u8::try_from(place).ok());
            let place = match memory.mode() {
                Recall::Probe => found,
                Recall::New | Recall::Still => {
                    memory.set_last(found.or(memory.last()));
                    found
                }
                // What gives nothing leaves the last value in place.
                Recall::Again => {
                    memory.set_last(found.or(memory.last()));
                    memory.last()
                }
            };
            if let Some(place) = place {
                next(out[usize::from(place)].into());
            }
        }
        Node::Zones {
            at,
            out,
            margin,
            memory,
        } => {
            let Some((value, lowest)) = travel(&signal) else {
                return next(signal);
            };
            let last = memory.last().filter(|_| memory.mode() != Recall::Probe);
            let zone = enter(at, last, value, *margin, lowest);
            if memory.mode() != Recall::Probe {
                memory.set_last(Some(zone));
            }
            let result = out[usize::from(zone)];
            let same = last.is_some_and(|last| out[usize::from(last)] == result);
            if !same || memory.mode() == Recall::Again {
                next(result.into());
            }
        }
        Node::ToOnOff {
            threshold,
            margin,
            memory,
        } => {
            let Some((value, lowest)) = travel(&signal) else {
                return next(signal);
            };
            let last = memory.last().filter(|_| memory.mode() != Recall::Probe);
            let zone = enter(&[*threshold], last, value, *margin, lowest);
            if remember(memory, zone) {
                next(Signal::OnOff(zone > 0));
            }
        }
        Node::ToSelector {
            positions,
            next: false,
            memory,
        } => {
            let Some(travel) = travel(&signal) else {
                return next(signal);
            };
            let position = part(travel, *positions);
            if remember(memory, position) {
                next(Signal::Position(position));
            }
        }
        Node::ToSelector {
            positions, memory, ..
        } => {
            let Signal::OnOff(on) = signal else {
                return next(signal);
            };
            match memory.mode() {
                Recall::New if on => {
                    let position = memory.last().map_or(0, |last| (last + 1) % positions);
                    memory.set_last(Some(position));
                    next(Signal::Position(position));
                }
                Recall::Again => {
                    if let Some(position) = memory.last() {
                        next(Signal::Position(position));
                    }
                }
                Recall::New | Recall::Still | Recall::Probe => {}
            }
        }
        Node::Steps { count, memory } => {
            let Some((value, lowest)) = travel(&signal) else {
                return next(signal);
            };
            let step = part((value, lowest), *count);
            if remember(memory, step) {
                let share = f64::from(step) / f64::from(count - 1);
                let value = lowest + share * (1.0 - lowest);
                next(Signal::numeric(value, lowest < 0.0));
            }
        }
        Node::Combine {
            operation,
            with,
            bipolar,
        } => {
            let value = match &signal {
                Signal::Bipolar(value) => Some(*value),
                _ => signal.number(),
            };
            next(
                match value.and_then(|value| combine(*operation, Some(value), with)) {
                    Some(result) => Signal::numeric(result, *bipolar),
                    None => signal,
                },
            );
        }
        Node::FromVelocity | Node::FromNote => match signal {
            Signal::Midi(midi) => match *midi {
                Message::NoteOn { note, velocity, .. } => {
                    let is_note = matches!(node, Node::FromNote);
                    let value = if is_note { note } else { velocity };
                    next(Signal::Number(from_midi(value)));
                }
                // The value stays where it is.
                Message::NoteOff { .. } => {}
                _ => next(Signal::Midi(midi)),
            },
            _ => next(signal),
        },
        Node::FromCc { channel, .. }
        | Node::FromPitchBend { channel }
        | Node::FromAftertouch { channel } => {
            let value = match &signal {
                Signal::Midi(message)
                    if channel.is_none_or(|channel| message.channel() == Some(channel)) =>
                {
                    read(node, message)
                }
                _ => None,
            };
            next(value.unwrap_or(signal));
        }
        Node::ToCc { cc, channel } => {
            let value = match signal {
                Signal::Bipolar(value) => Some(bipolar_to_midi(value)),
                _ => signal.number().map(to_midi),
            };
            next(match value {
                Some(value) => Signal::Midi(Cow::Owned(Message::ControlChange {
                    channel: *channel,
                    number: *cc,
                    value,
                })),
                None => signal,
            });
        }
        Node::ToPitchBend { channel } => {
            let value = match signal {
                Signal::Bipolar(value) => Some(value),
                _ => signal.number(),
            };
            next(match value {
                Some(value) => Signal::Midi(Cow::Owned(Message::PitchBend {
                    channel: *channel,
                    value: to_bend(value),
                })),
                None => signal,
            });
        }
        Node::ToAftertouch { channel } => next(match signal.number() {
            Some(value) => Signal::Midi(Cow::Owned(Message::ChannelPressure {
                channel: *channel,
                value: to_midi(value),
            })),
            None => signal,
        }),
        Node::ToProgram { channel, bank, .. } => {
            let Signal::Position(number) = signal else {
                return next(signal);
            };
            let channel = *channel;
            // A synthesizer changes its bank when it receives the program.
            for (controller, value) in bank.iter().flat_map(|bank| bank_parts(*bank)) {
                next(Signal::Midi(Cow::Owned(Message::ControlChange {
                    channel,
                    number: controller,
                    value,
                })));
            }
            next(Signal::Midi(Cow::Owned(Message::ProgramChange {
                channel,
                number,
            })));
        }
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
        Node::Split { first, below } => {
            let outside = matches!(
                &signal,
                Signal::Midi(midi) if matches!(
                    **midi,
                    Message::NoteOn { note, .. }
                    | Message::NoteOff { note, .. }
                    | Message::PolyPressure { note, .. } if !(*first..*below).contains(&note)
                )
            );
            if !outside {
                next(signal);
            }
        }
        Node::Velocity { points, out } => match signal {
            Signal::Midi(mut midi) => {
                if let Message::NoteOn { velocity, .. } = *midi {
                    let new = to_midi(interpolate(points, out, from_midi(velocity)));
                    if let Message::NoteOn { velocity, .. } = midi.to_mut() {
                        // 0 would mean note off.
                        *velocity = new.max(1);
                    }
                }
                next(Signal::Midi(midi));
            }
            _ => next(signal),
        },
        // The router holds the signal back, or gives the note to the arpeggiator.
        // When nothing is to be sent, it goes straight through.
        Node::Delay { .. } | Node::Arpeggiator(_) => next(signal),
        // Only values reach it.
        Node::Smooth { .. } => {
            if !matches!(signal, Signal::Midi(_)) {
                next(signal);
            }
        }
        // Only what the envelope takes reaches it.
        Node::Envelope(_) | Node::Lfo(_) => match &signal {
            Signal::Midi(message)
                if !matches!(**message, Message::NoteOn { .. } | Message::NoteOff { .. }) => {}
            _ => next(signal),
        },
        Node::Tap(tap) => {
            // It only asks what would come out.
            let is_real = node.memory().is_none_or(|m| m.mode() != Recall::Probe);
            match &signal {
                _ if !is_real => {}
                Signal::Midi(message) => tap.see_message(message),
                Signal::Number(value) => tap.see(Value::Number(*value)),
                Signal::Bipolar(value) => tap.see(Value::Bipolar(*value)),
                Signal::OnOff(on) => tap.see(Value::OnOff(*on)),
                Signal::Position(position) => tap.see(Value::Position(*position)),
                Signal::Duration(time) => tap.see(Value::Duration(*time)),
            }
            next(signal);
        }
        Node::ToDuration { out } => next(match signal.number() {
            Some(value) => Signal::Duration(Time::Fixed(between(*out, value))),
            None => signal,
        }),
        Node::Transpose { semitones } => replace_note(|note| shift(note, *semitones), signal, next),
        Node::Scale {
            root,
            degrees,
            outside,
        } => replace_note(
            |note| match outside {
                _ if degrees.contains(*root, note) => Some(note),
                Outside::Move => nearest(*root, *degrees, note),
                Outside::Drop => None,
            },
            signal,
            next,
        ),
    }
}

/// What a node that reads one kind of message makes of this one, whatever its
/// channel.
fn read(node: &Node, message: &Message) -> Option<Signal<'static>> {
    match (node, message) {
        (Node::FromCc { cc, .. }, Message::ControlChange { number, value, .. }) if cc == number => {
            Some(Signal::Number(from_midi(*value)))
        }
        (Node::FromPitchBend { .. }, Message::PitchBend { value, .. }) => {
            Some(Signal::Bipolar(bipolar_from_bend(*value)))
        }
        (Node::FromAftertouch { .. }, Message::ChannelPressure { value, .. }) => {
            Some(Signal::Number(from_midi(*value)))
        }
        _ => None,
    }
}

/// Whether a button has just gone up, or the note that it plays.
pub(crate) fn is_release(signal: &Signal<'_>) -> bool {
    match signal {
        Signal::OnOff(on) => !on,
        Signal::Midi(message) => matches!(**message, Message::NoteOff { .. }),
        _ => false,
    }
}

/// Whether a button has just gone down, or the note that it plays.
pub(crate) fn is_press(signal: &Signal<'_>) -> bool {
    match signal {
        Signal::OnOff(on) => *on,
        Signal::Midi(message) => matches!(**message, Message::NoteOn { .. }),
        _ => false,
    }
}

/// Leaves out what is not known yet. `None` if there is nothing to give.
pub(crate) fn combine(operation: Operation, first: Option<f64>, with: &[Operand]) -> Option<f64> {
    // Nothing to subtract from.
    if operation == Operation::Diff && first.is_none() {
        return None;
    }
    // Constants alone say nothing of the controls.
    let mut inputs = with.iter().filter(|operand| operand.input.is_some());
    if first.is_none() && !inputs.any(|operand| operand.value.is_some()) {
        return None;
    }
    let known = || first.into_iter().chain(with.iter().filter_map(|o| o.value));
    let result = known().reduce(|a, b| match operation {
        Operation::Sum | Operation::Avg => a + b,
        Operation::Diff => a - b,
        Operation::Mul => a * b,
        Operation::Min => a.min(b),
        Operation::Max => a.max(b),
    })?;
    Some(match operation {
        // Few enough for an exact count.
        #[allow(clippy::cast_precision_loss)]
        Operation::Avg => result / known().count() as f64,
        _ => result,
    })
}

/// Straight lines between the points, which have as many results and are in
/// increasing order. Level before the first and after the last.
fn interpolate(points: &[f64], out: &[f64], value: f64) -> f64 {
    let next = points.partition_point(|point| *point < value);
    if next == 0 {
        return out[0];
    }
    if next == points.len() {
        return out[next - 1];
    }
    let start = points[next - 1];
    let progress = (value - start) / (points[next] - start);
    out[next - 1] + progress * (out[next] - out[next - 1])
}

/// A value, with the lowest one of its type. `None` for what is not one. A switch
/// has no travel: the nodes that divide it never receive one.
fn travel(signal: &Signal<'_>) -> Option<(f64, f64)> {
    match signal {
        Signal::Bipolar(value) => Some((*value, -1.0)),
        Signal::Number(value) => Some((*value, 0.0)),
        _ => None,
    }
}

/// The place of a value when its travel is divided into `count` equal parts.
fn part((value, lowest): (f64, f64), count: u8) -> u8 {
    let place = (value - lowest) / (1.0 - lowest) * f64::from(count);
    // A conversion stops at 0, and the last part has the end of the travel.
    (place as u8).min(count - 1)
}

/// Takes the place that the last value led to. Returns whether what it gives is
/// wanted.
fn remember(memory: &Memory, place: u8) -> bool {
    let mode = memory.mode();
    if mode == Recall::Probe {
        return true;
    }
    let last = memory.last();
    memory.set_last(Some(place));
    last != Some(place) || mode == Recall::Again
}

/// The zone between these borders where `value` is, when it was in `last`. Both
/// ends of the travel, `lowest` and 1, are always within reach.
fn enter(at: &[f64], last: Option<u8>, value: f64, margin: f64, lowest: f64) -> u8 {
    let zone = |value: f64| {
        let zone = at.partition_point(|border| *border <= value);
        u8::try_from(zone).unwrap_or(u8::MAX)
    };
    match last {
        Some(last) if value > lowest && value < 1.0 => {
            last.clamp(zone(value - margin), zone(value + margin))
        }
        _ => zone(value),
    }
}

/// Equal movements multiply the duration by the same amount: half way from 10 ms
/// to 1 s is 100 ms.
pub(crate) fn between([first, last]: [Duration; 2], value: f64) -> Duration {
    let first = first.as_secs_f64();
    let ratio = last.as_secs_f64() / first;
    Duration::from_secs_f64(first * ratio.powf(value.clamp(0.0, 1.0)))
}

/// 0 to 1 on the 7-bit scale of MIDI.
pub(crate) fn to_midi(value: f64) -> u8 {
    (value * 127.0).round().clamp(0.0, 127.0) as u8
}

pub(crate) fn from_midi(value: u8) -> f64 {
    f64::from(value) / 127.0
}

/// -1 to 1 on the 7-bit scale, where 64 is neutral: there is one step less
/// above it than below.
pub(crate) fn bipolar_to_midi(value: f64) -> u8 {
    let steps = if value < 0.0 { 64.0 } else { 63.0 };
    (64.0 + value * steps).round().clamp(0.0, 127.0) as u8
}

pub(crate) fn bipolar_from_midi(value: u8) -> f64 {
    let steps = if value < 64 { 64.0 } else { 63.0 };
    (f64::from(value) - 64.0) / steps
}

/// The number of a bank as two controllers of 7 bits, in the order they are
/// sent.
pub(crate) const fn bank_parts(bank: u16) -> [(u8, u8); 2] {
    [(0, (bank >> 7 & 0x7F) as u8), (32, (bank & 0x7F) as u8)]
}

/// -1 to 1 for a pitch bend, whose neutral value is 0.
pub(crate) fn bipolar_from_bend(value: i16) -> f64 {
    let steps = if value < 0 { 8192.0 } else { 8191.0 };
    f64::from(value) / steps
}

/// The reverse. A unipolar value also counts from the neutral value.
fn to_bend(value: f64) -> i16 {
    let steps = if value < 0.0 { 8192.0 } else { 8191.0 };
    (value * steps).round().clamp(-8192.0, 8191.0) as i16
}

/// `None` outside 0..=127: such a note is dropped.
fn shift(note: u8, semitones: i8) -> Option<u8> {
    note.checked_add_signed(semitones).filter(|n| *n <= 127)
}

/// The nearest note of a scale, the lower one if there are two.
fn nearest(root: u8, degrees: Degrees, note: u8) -> Option<u8> {
    (1..12)
        .flat_map(|distance| [-distance, distance])
        .filter_map(|semitones| shift(note, semitones))
        .find(|note| degrees.contains(root, *note))
}

/// Changes everything that names a note: polyphonic pressure as well. Drops it
/// if `replace` gives nothing.
fn replace_note<'a>(
    replace: impl Fn(u8) -> Option<u8>,
    signal: Signal<'a>,
    next: &mut dyn FnMut(Signal<'a>),
) {
    let Signal::Midi(mut midi) = signal else {
        return next(signal);
    };
    if let Message::NoteOn { note, .. }
    | Message::NoteOff { note, .. }
    | Message::PolyPressure { note, .. } = *midi
    {
        let Some(new) = replace(note) else {
            return;
        };
        if new != note
            && let Message::NoteOn { note, .. }
            | Message::NoteOff { note, .. }
            | Message::PolyPressure { note, .. } = midi.to_mut()
        {
            *note = new;
        }
    }
    next(Signal::Midi(midi));
}

fn chord<'a>(intervals: &[i8], message: Cow<'a, Message>, next: &mut dyn FnMut(Cow<'a, Message>)) {
    let (Message::NoteOn { note, .. } | Message::NoteOff { note, .. }) = *message else {
        return next(message);
    };
    for &interval in intervals {
        let Some(shifted) = shift(note, interval) else {
            continue;
        };
        let mut copy = message.clone().into_owned();
        if let Message::NoteOn { note, .. } | Message::NoteOff { note, .. } = &mut copy {
            *note = shifted;
        }
        next(Cow::Owned(copy));
    }
}

/// `None` for what a filter cannot name.
pub(crate) const fn type_of(message: &Message) -> Option<MessageType> {
    Some(match message {
        Message::NoteOn { .. } | Message::NoteOff { .. } => MessageType::Note,
        Message::ControlChange { .. } => MessageType::Cc,
        Message::PitchBend { .. } => MessageType::PitchBend,
        Message::ProgramChange { .. } => MessageType::Program,
        Message::PolyPressure { .. } | Message::ChannelPressure { .. } => MessageType::Aftertouch,
        Message::SongPosition { .. }
        | Message::RealTime(
            RealTime::Clock | RealTime::Start | RealTime::Continue | RealTime::Stop,
        ) => MessageType::Clock,
        Message::SysEx(_) => MessageType::SysEx,
        Message::TimeCode { .. }
        | Message::SongSelect { .. }
        | Message::TuneRequest
        | Message::RealTime(RealTime::Reset) => return None,
    })
}

fn has_type(types: &[MessageType], message: &Message) -> bool {
    type_of(message).is_some_and(|kind| types.contains(&kind))
}

/// Whether a message matches every setting of `keep` that applies to it.
fn keeps(keep: &Selection, message: &Message) -> bool {
    if let Some(types) = &keep.types
        && !has_type(types, message)
    {
        return false;
    }
    if let Some(channels) = &keep.channels
        && !match message.channel() {
            Some(channel) => channels.contains(&channel),
            // Only if its type is asked for.
            None => keep.types.is_some(),
        }
    {
        return false;
    }
    match (&keep.cc, message) {
        (Some(cc), Message::ControlChange { number, .. }) => cc.contains(number),
        _ => true,
    }
}

/// Whether a message matches any setting of `except`.
fn drops(except: &Selection, message: &Message) -> bool {
    let holds =
        |list: &Option<Vec<u8>>, number| list.as_ref().is_some_and(|list| list.contains(&number));
    except
        .types
        .as_ref()
        .is_some_and(|types| has_type(types, message))
        || message
            .channel()
            .is_some_and(|channel| holds(&except.channels, channel))
        || matches!(message, Message::ControlChange { number, .. } if holds(&except.cc, *number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_midi_value_survives_the_conversion() {
        for value in 0..=127 {
            assert_eq!(to_midi(from_midi(value)), value);
            assert_eq!(bipolar_to_midi(bipolar_from_midi(value)), value);
        }
        assert_eq!([0, 64, 127].map(bipolar_from_midi), [-1.0, 0.0, 1.0]);
    }
}
