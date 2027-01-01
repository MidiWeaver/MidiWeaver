//! The nodes of a flow, as written in a patch.

use std::ops::Range;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::time::Duration;

use toml::{Spanned, Value};

use super::fields::{Fields, Problems, RawTable};
use super::params::{bank, duration, number, signed_unit, unit};
use super::patch::{Port, PortType};
use super::tap::Tap;
use crate::value::{self, Time, TypeSet, ValueType};

const BIPOLAR: TypeSet = TypeSet::of(&[ValueType::Bipolar]);
const SELECTOR: TypeSet = TypeSet::of(&[ValueType::Selector]);

/// What the nodes that calculate take. A switch is read as 0 or 1.
const NUMERIC: TypeSet = TypeSet::of(&[ValueType::OnOff, ValueType::Unipolar, ValueType::Bipolar]);

/// MIDI velocity 100.
const DEFAULT_VELOCITY: f64 = 100.0 / 127.0;

/// The numbers that a node can give.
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

/// What a node calculates with, besides the value it receives.
#[derive(Clone, Debug, PartialEq)]
pub struct Operand {
    /// An input of the patch. `None` for a constant.
    pub input: Option<String>,
    /// `None` until its control moves: a MIDI controller does not tell its
    /// position at startup.
    pub value: Option<f64>,
}

/// What a node remembers of the values it has received. It is empty in a
/// configuration. Only one thread uses it: atomics only let the others share the
/// configuration.
#[derive(Debug)]
pub struct Memory {
    /// The place in a list that the last value led to, or [`Self::EMPTY`].
    last: AtomicU8,
    /// A [`Recall`].
    mode: AtomicU8,
}

impl Memory {
    const EMPTY: u8 = u8::MAX;

    pub(crate) fn last(&self) -> Option<u8> {
        Some(self.last.load(Relaxed)).filter(|last| *last != Self::EMPTY)
    }

    pub(crate) fn set_last(&self, last: Option<u8>) {
        self.last.store(last.unwrap_or(Self::EMPTY), Relaxed);
    }

    pub(crate) fn mode(&self) -> Recall {
        let mode = self.mode.load(Relaxed);
        let mut all = [Recall::Still, Recall::Again, Recall::Probe].into_iter();
        all.find(|recall| *recall as u8 == mode).unwrap_or_default()
    }

    pub(crate) fn set_mode(&self, mode: Recall) {
        self.mode.store(mode as u8, Relaxed);
    }
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            last: AtomicU8::new(Self::EMPTY),
            mode: AtomicU8::new(Recall::New as u8),
        }
    }
}

impl Clone for Memory {
    fn clone(&self) -> Self {
        let copy = Self::default();
        copy.set_last(self.last());
        copy.set_mode(self.mode());
        copy
    }
}

/// It says nothing of the configuration.
impl PartialEq for Memory {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Why a node receives a value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Recall {
    /// It is new.
    #[default]
    New,
    /// It is new, but nobody has pressed anything for it: the control was there
    /// before, or the scene is not active.
    Still,
    /// Something has changed further in the flow, which needs the result again.
    Again,
    /// To know what it would give: nothing must be remembered.
    Probe,
}

/// The banks among which an input of the patch chooses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BankChoice {
    pub input: String,
    /// The one of each position.
    pub options: Vec<u16>,
}

/// The order in which an arpeggiator plays its notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Up,
    Down,
    /// The highest and the lowest note are played once.
    UpDown,
    /// They are played twice.
    UpDownTwice,
    /// The one in which the keys were pressed.
    Played,
    Random,
    /// All the notes at each step.
    Chord,
}

impl Order {
    const NAMES: [(&str, Self); 7] = [
        ("up", Self::Up),
        ("down", Self::Down),
        ("up_down", Self::UpDown),
        ("up_down_twice", Self::UpDownTwice),
        ("played", Self::Played),
        ("random", Self::Random),
        ("chord", Self::Chord),
    ];

    pub(super) fn parse(value: &Value) -> Option<Self> {
        let text = value.as_str()?;
        let mut names = Self::NAMES.iter();
        names
            .find(|(name, _)| *name == text)
            .map(|(_, order)| *order)
    }
}

pub(super) const ORDERS: &str = "up, down, up_down, up_down_twice, played, random or chord";
/// How many octaves an arpeggio can cover.
pub(super) const OCTAVES: std::ops::RangeInclusive<i64> = 1..=4;
/// How many steps the rhythm of an arpeggio can last.
pub(super) const STEPS: std::ops::RangeInclusive<i64> = 1..=32;
pub(super) const HITS: std::ops::RangeInclusive<i64> = 0..=32;
pub(super) const OFFSET: std::ops::RangeInclusive<i64> = 0..=31;

/// How many positions or values a control can be divided into.
pub(super) const COUNT: std::ops::RangeInclusive<i64> = 2..=128;

/// Which steps of an arpeggiator play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rhythm {
    /// How many steps play in each cycle. More than `steps` is all of them.
    pub hits: u8,
    /// The length of a cycle, 1 to 32.
    pub steps: u8,
    /// By how many steps the rhythm is late.
    pub offset: u8,
}

impl Rhythm {
    /// Every step plays.
    const FULL: Self = Self {
        hits: 1,
        steps: 1,
        offset: 0,
    };

    /// Whether a step plays, from its number, counted from 0.
    pub(crate) fn plays(self, step: u64) -> bool {
        let steps = u64::from(self.steps.clamp(1, 32));
        let place = (step % steps + steps - u64::from(self.offset) % steps) % steps;
        self.pattern() >> place & 1 == 1
    }

    /// One bit for each step, the first one in the lowest: 1 if it plays.
    ///
    /// The hits and the silences begin as groups of one step. Each round adds a
    /// group of the less numerous kind to as many of the other, until no more
    /// than one group is left alone. A silence always follows the first hit.
    fn pattern(self) -> u64 {
        let steps = u32::from(self.steps.clamp(1, 32));
        let hits = u32::from(self.hits).min(steps);
        if hits == 0 {
            return 0;
        }
        // The steps of a group, how many there are, and the number of groups.
        let mut first = (1_u64, 1_u32, hits);
        let mut second = (0_u64, 1_u32, steps - hits);
        while second.2 > 1 || (first.1 == 1 && second.2 == 1) {
            let pairs = first.2.min(second.2);
            let pair = (first.0 | second.0 << first.1, first.1 + second.1, pairs);
            second = if first.2 > pairs {
                (first.0, first.1, first.2 - pairs)
            } else {
                (second.0, second.1, second.2 - pairs)
            };
            first = pair;
        }
        let mut pattern = 0;
        let mut length = 0;
        for (group, size, count) in [first, second] {
            for _ in 0..count {
                pattern |= group << length;
                length += size;
            }
        }
        pattern
    }
}

/// The settings of an arpeggiator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arpeggio {
    /// The flows with the same `id` and the same output share its notes. They
    /// come from the same flow of a patch, for each device of a list.
    pub id: usize,
    /// From the start of a note to the next.
    pub step: Time,
    pub order: Order,
    pub octaves: u8,
    /// The part of the step during which a note sounds, 0 to 1.
    pub gate: f64,
    /// How late every second step is, 0 to 1. At 1, by half a step.
    pub swing: f64,
    /// The notes go on once their keys are up, until the next chord.
    pub hold: bool,
    pub rhythm: Rhythm,
}

impl Arpeggio {
    /// What `to_duration` or a tempo gives may be shorter.
    pub(crate) const SHORTEST: Duration = Duration::from_millis(5);

    /// How late a step is, as a part of its length.
    pub(crate) fn lateness(&self, second: bool) -> f64 {
        if second {
            self.swing.clamp(0.0, 1.0) / 2.0
        } else {
            0.0
        }
    }

    /// The length of a step when a beat lasts `beat`.
    pub(crate) fn length(&self, beat: Duration) -> Duration {
        self.step.at(beat).max(Self::SHORTEST)
    }

    /// How long a note sounds, when the next one comes `length` later.
    pub(crate) fn sound(&self, length: Duration) -> Duration {
        length
            .mul_f64(self.gate.clamp(0.0, 1.0))
            .max(Self::SHORTEST)
    }
}

/// The settings of an envelope: how long its movements last, and the level at
/// which it stays while a key is down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adsr {
    /// The flows with the same `id` and the same output share it, as for an
    /// [`Arpeggio`].
    pub id: usize,
    pub attack: Time,
    pub decay: Time,
    /// 0 to 1.
    pub sustain: f64,
    pub release: Time,
    /// How much a soft note lowers the envelope, 0 to 1.
    pub velocity: f64,
    /// Each key starts it again, even if others are down.
    pub retrigger: bool,
    /// It goes on to its end whenever the key is released.
    pub one_shot: bool,
}

/// How a value goes up and down in each cycle of an LFO.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Sine,
    Triangle,
    /// Goes up, then falls at once.
    Saw,
    Square,
    /// Another value for each cycle.
    Random,
    /// The same, but it goes from one to the next.
    Drift,
}

impl Shape {
    const NAMES: [(&str, Self); 6] = [
        ("sine", Self::Sine),
        ("triangle", Self::Triangle),
        ("saw", Self::Saw),
        ("square", Self::Square),
        ("random", Self::Random),
        ("drift", Self::Drift),
    ];

    pub(super) fn parse(value: &Value) -> Option<Self> {
        let text = value.as_str()?;
        let mut names = Self::NAMES.iter();
        names
            .find(|(name, _)| *name == text)
            .map(|(_, shape)| *shape)
    }
}

pub(super) const SHAPES: &str = "sine, triangle, saw, square, random or drift";

/// The settings of an LFO, a low-frequency oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oscillation {
    /// Those with the same `id` give the same random values.
    pub id: usize,
    /// The length of a cycle.
    pub period: Time,
    pub shape: Shape,
    /// Where the highest point of the cycle is, 0 to 1. For a square, the part
    /// of the cycle that it spends at the top.
    pub symmetry: f64,
    /// -1 to 1 instead of 0 to 1.
    pub bipolar: bool,
    /// 0 to 1.
    pub depth: f64,
    /// Where the cycles begin, 0 to 1.
    pub phase: f64,
    /// Whether each key begins a new cycle, or only the first one.
    pub retrigger: bool,
    /// Whether the flow has a `from`, whose keys start it.
    pub by_keys: bool,
}

/// Channels are 1 to 16, as in the files.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Filter {
        /// What passes, unless `except` drops it.
        keep: Selection,
        except: Selection,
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
    /// Makes a negative value positive.
    Abs,
    /// Turns a control the other way round.
    Invert {
        /// How many positions the selector received has.
        positions: Option<u8>,
    },
    /// Gives a value for each state or position that it knows. The others give
    /// nothing.
    Map {
        /// All of the same type, on/off or positions, and all different.
        from: Vec<value::Value>,
        /// The result for each, all of the same type.
        out: Vec<value::Value>,
        memory: Memory,
    },
    /// Divides the travel into zones, and gives the value of the one that it
    /// enters.
    Zones {
        /// The borders between the zones, in increasing order. Each belongs to
        /// the zone above it.
        at: Vec<f64>,
        /// The result of each zone, all of the same type: one more than borders.
        out: Vec<value::Value>,
        /// How far beyond a border the zone changes.
        margin: f64,
        memory: Memory,
    },
    /// On from a threshold, off below.
    ToOnOff {
        threshold: f64,
        /// How far from the threshold the state changes.
        margin: f64,
        memory: Memory,
    },
    /// Chooses a position.
    ToSelector {
        /// 2 to 128.
        positions: u8,
        /// Each press gives the next position, instead of a value its own.
        next: bool,
        memory: Memory,
    },
    /// The value moves by regular steps.
    Steps {
        /// How many values there are, 2 to 128, with both ends.
        count: u8,
        memory: Memory,
    },
    /// The value glides to each new one instead of jumping.
    Smooth {
        /// As for an [`Arpeggio`].
        id: usize,
        time: Time,
        /// Whether what it receives is bipolar, and so the result.
        bipolar: bool,
    },
    /// Calculates with the value received, other inputs and constants.
    Combine {
        operation: Operation,
        /// The constants come last, so that [`Slot::With`] is the place of an
        /// input among the others.
        with: Vec<Operand>,
        /// Whether one of the values is bipolar, and so the result.
        bipolar: bool,
    },
    /// Each note gives its velocity. Like the next ones, it changes the messages
    /// that it reads into a value, and nothing else.
    FromVelocity,
    /// Each note gives its pitch, from 0 to 1.
    FromNote,
    FromCc {
        cc: u8,
        /// `None` for all of them.
        channel: Option<u8>,
    },
    FromPitchBend {
        channel: Option<u8>,
    },
    /// Channel pressure.
    FromAftertouch {
        channel: Option<u8>,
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
        /// Sent before the program. `None` if there is none, or if the control
        /// that chooses it has not moved yet. 14 bits, which only become two
        /// messages when they are sent.
        bank: Option<u16>,
        choice: Option<BankChoice>,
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
    /// Holds everything back.
    Delay {
        time: Time,
    },
    /// Plays the notes of the keys that are down one after the other.
    Arpeggiator(Arpeggio),
    /// Its notes and buttons give a value that moves with time. Nothing else
    /// goes through.
    Envelope(Adsr),
    /// Gives a value that goes up and down by itself.
    Lfo(Oscillation),
    /// The longest and the shortest are at both ends of the travel, in either
    /// order. Neither is zero, because the progression follows their ratio.
    ToDuration {
        out: [Duration; 2],
    },
    /// Shows what goes through. Only in a [trial](crate::trial).
    Tap(Tap),
}

/// The messages that a filter names. `None` when it does not give the setting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub types: Option<Vec<MessageType>>,
    pub channels: Option<Vec<u8>>,
    pub cc: Option<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageType {
    Note,
    Cc,
    PitchBend,
    Program,
    /// Channel and polyphonic pressure.
    Aftertouch,
    /// The tempo, start, stop, and position in the song.
    Clock,
    SysEx,
}

impl MessageType {
    const NAMES: [(&str, Self); 7] = [
        ("note", Self::Note),
        ("cc", Self::Cc),
        ("pitchbend", Self::PitchBend),
        ("program", Self::Program),
        ("aftertouch", Self::Aftertouch),
        ("clock", Self::Clock),
        ("sysex", Self::SysEx),
    ];

    pub(super) fn name(self) -> &'static str {
        let mut names = Self::NAMES.iter();
        names
            .find(|(_, kind)| *kind == self)
            .map_or("", |(name, _)| name)
    }

    const fn has_channel(self) -> bool {
        !matches!(self, Self::Clock | Self::SysEx)
    }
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
    Bank,
    Time,
    Step,
    Order,
    Octaves,
    Gate,
    Swing,
    Hold,
    Hits,
    Steps,
    Offset,
    Attack,
    Decay,
    Sustain,
    Release,
    Retrigger,
    OneShot,
    Period,
    Shape,
    Symmetry,
    Depth,
    Phase,
    Threshold,
    Margin,
    Count,
    Out(usize),
    Channels(usize),
    Ccs(usize),
    ExceptChannels(usize),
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
            ("bank", None) => Self::Bank,
            ("time", None) => Self::Time,
            ("step", None) => Self::Step,
            ("order", None) => Self::Order,
            ("octaves", None) => Self::Octaves,
            ("gate", None) => Self::Gate,
            ("swing", None) => Self::Swing,
            ("hold", None) => Self::Hold,
            ("hits", None) => Self::Hits,
            ("steps", None) => Self::Steps,
            ("offset", None) => Self::Offset,
            ("attack", None) => Self::Attack,
            ("decay", None) => Self::Decay,
            ("sustain", None) => Self::Sustain,
            ("release", None) => Self::Release,
            ("retrigger", None) => Self::Retrigger,
            ("one_shot", None) => Self::OneShot,
            ("period", None) => Self::Period,
            ("shape", None) => Self::Shape,
            ("symmetry", None) => Self::Symmetry,
            ("depth", None) => Self::Depth,
            ("phase", None) => Self::Phase,
            ("threshold", None) => Self::Threshold,
            ("margin", None) => Self::Margin,
            ("count", None) => Self::Count,
            ("out", Some(i)) => Self::Out(i),
            ("channels", Some(i)) => Self::Channels(i),
            ("cc", Some(i)) => Self::Ccs(i),
            ("except_channels", Some(i)) => Self::ExceptChannels(i),
            ("except_cc", Some(i)) => Self::ExceptCcs(i),
            _ => return None,
        })
    }
}

/// What a slot receives.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    /// A channel, a note, a controller number or a number of octaves or steps.
    Id(u8),
    /// Usually 0 to 1, or -1 to 1 if it is bipolar.
    Number(f64),
    Intervals(Vec<i8>),
    Semitones(i8),
    Bank(u16),
    Duration(Time),
    Order(Order),
    Shape(Shape),
    OnOff(bool),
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
                | Self::ToProgram { channel, .. },
            ) => *channel = *id,
            (
                Setting::Id(id),
                Slot::Channel,
                Self::FromCc { channel, .. }
                | Self::FromPitchBend { channel }
                | Self::FromAftertouch { channel },
            ) => *channel = Some(*id),
            (Setting::Id(id), Slot::Note, Self::ToNote { note, .. }) => *note = *id,
            (Setting::Id(id), Slot::Cc, Self::ToCc { cc, .. } | Self::FromCc { cc, .. }) => {
                *cc = *id;
            }
            (
                Setting::Id(id),
                Slot::Channels(i),
                Self::Filter {
                    keep:
                        Selection {
                            channels: Some(list),
                            ..
                        },
                    ..
                },
            )
            | (
                Setting::Id(id),
                Slot::Ccs(i),
                Self::Filter {
                    keep: Selection { cc: Some(list), .. },
                    ..
                },
            )
            | (
                Setting::Id(id),
                Slot::ExceptChannels(i),
                Self::Filter {
                    except:
                        Selection {
                            channels: Some(list),
                            ..
                        },
                    ..
                },
            )
            | (
                Setting::Id(id),
                Slot::ExceptCcs(i),
                Self::Filter {
                    except: Selection { cc: Some(list), .. },
                    ..
                },
            ) => list[i] = *id,
            (Setting::Number(number), Slot::Velocity, Self::ToNote { velocity, .. }) => {
                *velocity = *number;
            }
            (Setting::Number(number), Slot::Threshold, Self::ToOnOff { threshold, .. }) => {
                *threshold = *number;
            }
            (Setting::Number(number), Slot::Margin, Self::ToOnOff { margin, .. }) => {
                *margin = *number;
            }
            (Setting::Id(new), Slot::Count, Self::Steps { count, .. }) => *count = *new,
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
            (Setting::Bank(new), Slot::Bank | Slot::With(_), Self::ToProgram { bank, .. }) => {
                *bank = Some(*new);
            }
            (Setting::Id(id), Slot::First, Self::Split { first, .. }) => *first = *id,
            (Setting::Id(id), Slot::Below, Self::Split { below, .. }) => *below = *id,
            (Setting::Id(id), Slot::Root, Self::Scale { root, .. }) => *root = *id,
            (Setting::Intervals(new), Slot::Intervals, Self::Scale { degrees, .. }) => {
                *degrees = Degrees::new(new);
            }
            (
                Setting::Duration(new),
                Slot::Time,
                Self::Delay { time } | Self::Smooth { time, .. },
            ) => *time = *new,
            (Setting::Duration(new), Slot::Step, Self::Arpeggiator(settings)) => {
                settings.step = *new;
            }
            (Setting::Order(new), Slot::Order, Self::Arpeggiator(settings)) => {
                settings.order = *new;
            }
            (Setting::Id(new), Slot::Octaves, Self::Arpeggiator(settings)) => {
                settings.octaves = *new;
            }
            (Setting::Id(new), Slot::Hits, Self::Arpeggiator(settings)) => {
                settings.rhythm.hits = *new;
            }
            (Setting::Id(new), Slot::Steps, Self::Arpeggiator(settings)) => {
                settings.rhythm.steps = *new;
            }
            (Setting::Id(new), Slot::Offset, Self::Arpeggiator(settings)) => {
                settings.rhythm.offset = *new;
            }
            (Setting::Number(new), Slot::Gate, Self::Arpeggiator(settings)) => {
                settings.gate = *new;
            }
            (Setting::Number(new), Slot::Swing, Self::Arpeggiator(settings)) => {
                settings.swing = *new;
            }
            (Setting::OnOff(new), Slot::Hold, Self::Arpeggiator(settings)) => {
                settings.hold = *new;
            }
            (Setting::Duration(new), Slot::Attack, Self::Envelope(settings)) => {
                settings.attack = *new;
            }
            (Setting::Duration(new), Slot::Decay, Self::Envelope(settings)) => {
                settings.decay = *new;
            }
            (Setting::Duration(new), Slot::Release, Self::Envelope(settings)) => {
                settings.release = *new;
            }
            (Setting::Number(new), Slot::Sustain, Self::Envelope(settings)) => {
                settings.sustain = *new;
            }
            (Setting::Number(new), Slot::Velocity, Self::Envelope(settings)) => {
                settings.velocity = *new;
            }
            (Setting::OnOff(new), Slot::Retrigger, Self::Envelope(settings)) => {
                settings.retrigger = *new;
            }
            (Setting::OnOff(new), Slot::Retrigger, Self::Lfo(settings)) => {
                settings.retrigger = *new;
            }
            (Setting::OnOff(new), Slot::OneShot, Self::Envelope(settings)) => {
                settings.one_shot = *new;
            }
            (Setting::Duration(new), Slot::Period, Self::Lfo(settings)) => {
                settings.period = *new;
            }
            (Setting::Shape(new), Slot::Shape, Self::Lfo(settings)) => {
                settings.shape = *new;
            }
            (Setting::Number(new), Slot::Symmetry, Self::Lfo(settings)) => {
                settings.symmetry = *new;
            }
            (Setting::Number(new), Slot::Depth, Self::Lfo(settings)) => {
                settings.depth = *new;
            }
            (Setting::Number(new), Slot::Phase, Self::Lfo(settings)) => {
                settings.phase = *new;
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

    pub(super) fn accepts(&self) -> TypeSet {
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
            | Self::Smooth { .. }
            | Self::ToCc { .. }
            | Self::ToPitchBend { .. } => NUMERIC,
            // Subtracting from a unipolar can make it negative. A switch has no
            // zones: `map` is for it.
            Self::Abs
            | Self::Zones { .. }
            | Self::ToOnOff { .. }
            | Self::ToSelector { next: false, .. }
            | Self::Steps { .. } => TypeSet::of(&[ValueType::Unipolar, ValueType::Bipolar]),
            // They have no centre, so half of a bipolar value would be lost.
            Self::ToAftertouch { .. } | Self::ToDuration { .. } => {
                TypeSet::of(&[ValueType::OnOff, ValueType::Unipolar])
            }
            Self::ToProgram { .. } => SELECTOR,
            Self::ToNote { .. } | Self::ToSelector { next: true, .. } => {
                TypeSet::of(&[ValueType::OnOff])
            }
            Self::Invert { .. } => NUMERIC.union(SELECTOR),
            Self::Map { from, .. } => type_of(from),
            Self::Chord { .. }
            | Self::Velocity { .. }
            | Self::Arpeggiator(_)
            | Self::FromVelocity
            | Self::FromNote => TypeSet::of(&[ValueType::Note]),
            Self::FromCc { .. } | Self::FromPitchBend { .. } | Self::FromAftertouch { .. } => {
                TypeSet::of(&[ValueType::Midi])
            }
            Self::Envelope(_) | Self::Lfo(_) => TypeSet::of(&[ValueType::Note, ValueType::OnOff]),
            Self::Delay { .. } => NUMERIC.union(TypeSet::MIDI).union(SELECTOR),
            // It is added once the flows are checked.
            Self::Tap(_) => TypeSet::default(),
        }
    }

    /// The types after this node, which passes what it does not accept.
    pub(super) fn output(&self, input: TypeSet) -> TypeSet {
        let accepted = input.intersection(self.accepts());
        // The other messages would be sent twice, since the notes need a flow of
        // their own.
        match self {
            Self::Envelope(_)
            | Self::Lfo(Oscillation { bipolar: false, .. })
            | Self::Smooth { bipolar: false, .. } => {
                return TypeSet::of(&[ValueType::Unipolar]);
            }
            Self::Lfo(_) | Self::Smooth { bipolar: true, .. } => return BIPOLAR,
            _ => {}
        }
        let passed = input.difference(self.accepts());
        let produced = match self {
            Self::Filter { keep, except } => {
                let passes = |message| {
                    keep.types.as_ref().is_none_or(|t| t.contains(&message))
                        && !except.types.as_ref().is_some_and(|t| t.contains(&message))
                };
                let mut left = accepted;
                if !passes(MessageType::Note) {
                    left = left.difference(TypeSet::of(&[ValueType::Note]));
                }
                if keep.types.as_deref() == Some(&[MessageType::Note]) {
                    left = left.difference(TypeSet::of(&[ValueType::Midi]));
                }
                left
            }
            Self::SetChannel { .. }
            | Self::Chord { .. }
            | Self::Transpose { .. }
            | Self::Split { .. }
            | Self::Velocity { .. }
            | Self::Scale { .. }
            | Self::Arpeggiator(_)
            | Self::Envelope(_)
            | Self::Lfo(_)
            | Self::Smooth { .. }
            | Self::Invert { .. }
            | Self::Steps { .. }
            | Self::Delay { .. }
            | Self::Tap(_) => accepted,
            Self::ToOnOff { .. } => TypeSet::of(&[ValueType::OnOff]),
            Self::ToSelector { .. } => SELECTOR,
            Self::Map { out, .. } | Self::Zones { out, .. } => type_of(out),
            Self::ToDuration { .. } => TypeSet::of(&[ValueType::Duration]),
            // The other messages go on.
            Self::FromCc { .. } | Self::FromAftertouch { .. } => {
                accepted.union(TypeSet::of(&[ValueType::Unipolar]))
            }
            Self::FromPitchBend { .. } => accepted.union(BIPOLAR),
            Self::Abs
            | Self::FromVelocity
            | Self::FromNote
            | Self::Curve {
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

/// The names of all the nodes, sorted.
#[cfg(test)]
pub(crate) fn names() -> Vec<&'static str> {
    let mut names: Vec<_> = NODES.iter().map(|(name, _)| *name).collect();
    names.sort_unstable();
    names
}

/// Each node with the function that reads its settings, which receives the
/// place of the node in the file. Each has a page in `docs/nodes/`.
const NODES: [(&str, Read); 38] = [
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
    ("delay", |fields, _| {
        time(fields).map(|time| Node::Delay { time })
    }),
    ("arpeggiator", |fields, _| arpeggiator(fields)),
    ("envelope", |fields, _| envelope(fields)),
    ("lfo", |fields, _| lfo(fields)),
    ("from_velocity", |_, _| Some(Node::FromVelocity)),
    ("from_note", |_, _| Some(Node::FromNote)),
    ("from_cc", |fields, _| from_cc(fields)),
    ("from_pitchbend", |fields, _| {
        any_channel(fields).map(|channel| Node::FromPitchBend { channel })
    }),
    ("from_aftertouch", |fields, _| {
        any_channel(fields).map(|channel| Node::FromAftertouch { channel })
    }),
    ("range", |fields, _| {
        range(fields).map(|out| Node::Range { out })
    }),
    ("curve", |fields, _| curve(fields)),
    ("abs", |_, _| Some(Node::Abs)),
    ("invert", |_, _| Some(Node::Invert { positions: None })),
    ("map", |fields, _| map(fields)),
    ("zones", |fields, _| zones(fields)),
    ("steps", |fields, _| steps(fields)),
    ("smooth", |fields, _| {
        time(fields).map(|time| Node::Smooth {
            id: 0,
            time,
            bipolar: false,
        })
    }),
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
    ("to_program", |fields, _| to_program(fields)),
    ("to_on_off", |fields, _| to_on_off(fields)),
    ("to_selector", |fields, _| to_selector(fields)),
    ("to_duration", |fields, _| to_duration(fields)),
];

impl Node {
    /// The key where a number is so large that it is probably a MIDI value,
    /// written by mistake.
    pub(super) fn large(&self) -> Option<&'static str> {
        let any = |numbers: &[f64]| numbers.iter().copied().any(is_large);
        match self {
            Self::Range { out } => any(out).then_some("out"),
            Self::Curve { out, .. } | Self::Velocity { out, .. } => any(out).then_some("out"),
            Self::Combine { with, .. } => {
                let mut constants = with.iter().filter_map(|operand| operand.value);
                constants.any(is_large).then_some("with")
            }
            Self::Zones { at, .. } if any(at) => Some("at"),
            Self::Map { out, .. } | Self::Zones { out, .. } => {
                out.iter().any(is_large_value).then_some("out")
            }
            _ => None,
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
    pub(super) fn with(&self) -> impl Iterator<Item = &str> {
        let (with, choice) = match self {
            Self::Combine { with, .. } => (with.as_slice(), None),
            Self::ToProgram { choice, .. } => (&[][..], choice.as_ref()),
            _ => (&[][..], None),
        };
        let with = with.iter().filter_map(|operand| operand.input.as_deref());
        with.chain(choice.map(|choice| choice.input.as_str()))
    }

    /// Whether it runs again when one of its other inputs moves.
    pub(crate) fn is_combined(&self) -> bool {
        self.with().next().is_some()
    }

    /// Whether it can turn a press into a release, or make one of either.
    pub(crate) const fn remakes_presses(&self) -> bool {
        matches!(
            self,
            Self::Invert { .. } | Self::Map { .. } | Self::Zones { .. } | Self::ToOnOff { .. }
        )
    }

    /// Whether it makes a value from some messages.
    pub(crate) const fn reads_messages(&self) -> bool {
        matches!(
            self,
            Self::FromVelocity
                | Self::FromNote
                | Self::FromCc { .. }
                | Self::FromPitchBend { .. }
                | Self::FromAftertouch { .. }
        )
    }

    /// What it remembers, if it does.
    pub(crate) const fn memory(&self) -> Option<&Memory> {
        match self {
            Self::Map { memory, .. }
            | Self::Zones { memory, .. }
            | Self::ToOnOff { memory, .. }
            | Self::ToSelector { memory, .. }
            | Self::Steps { memory, .. } => Some(memory),
            Self::Tap(tap) => Some(&tap.memory),
            _ => None,
        }
    }

    /// Whether it chooses the position of a selector itself.
    pub(crate) fn chooses(&self) -> bool {
        match self {
            Self::Map { out, .. } | Self::Zones { out, .. } => last_position(out).is_some(),
            Self::ToSelector { .. } => true,
            _ => false,
        }
    }

    /// Whether it gives a value only when it enters another part of the travel.
    pub(crate) const fn has_borders(&self) -> bool {
        matches!(
            self,
            Self::Zones { .. }
                | Self::ToOnOff { .. }
                | Self::ToSelector { next: false, .. }
                | Self::Steps { .. }
        )
    }

    /// Whether each press makes it go to its next position.
    pub(crate) const fn counts(&self) -> bool {
        matches!(self, Self::ToSelector { next: true, .. })
    }

    /// Takes the number of positions of the selector it receives, if this is
    /// one. Returns that of its result.
    pub(crate) fn take_positions(&mut self, received: Option<u8>) -> Option<u8> {
        match self {
            Self::Invert { positions } => {
                *positions = received;
                received
            }
            Self::Map { out, .. } | Self::Zones { out, .. } => {
                last_position(out).map(|last| last + 1)
            }
            Self::ToSelector { positions, .. } => Some(*positions),
            _ => received,
        }
    }

    /// Whether it only names positions that the selector it receives has.
    pub(super) fn check_positions(&self, received: Option<u8>) -> Result<(), String> {
        match (self, received) {
            (Self::Map { from, .. }, Some(count)) => match last_position(from) {
                Some(last) if last >= count => Err(format!(
                    "`in` has the position {last}, but it receives a selector with {count} positions, from 0 to {}",
                    count - 1
                )),
                _ => Ok(()),
            },
            _ => Ok(()),
        }
    }

    /// What each position of its other input gives, if that is a selector.
    pub(super) fn options(&self) -> Option<Vec<Setting>> {
        let Self::ToProgram {
            choice: Some(choice),
            ..
        } = self
        else {
            return None;
        };
        Some(choice.options.iter().copied().map(Setting::Bank).collect())
    }

    /// Checks the other inputs, which `port` describes, and finds the type of
    /// the result for a node that receives `input`.
    pub(super) fn connect(
        &mut self,
        input: TypeSet,
        port: impl Fn(&str) -> Result<Port, String>,
    ) -> Result<(), String> {
        if let Self::ToProgram {
            choice:
                Some(BankChoice {
                    input: name,
                    options,
                }),
            ..
        } = self
        {
            let port = port(name).map_err(|reason| format!("`bank`: {reason}"))?;
            return match port.positions.map(usize::from) {
                None => Err(format!(
                    "`bank`: {} `{name}` is {} (expected selector)",
                    port.what,
                    port.kind.name()
                )),
                Some(positions) if positions != options.len() => Err(format!(
                    "`bank`: {} `{name}` has {positions} positions, but `options` has {} banks",
                    port.what,
                    options.len()
                )),
                Some(_) => Ok(()),
            };
        }
        let is_bipolar = !input.intersection(BIPOLAR).is_empty();
        if let Self::Smooth { bipolar, .. } = self {
            *bipolar = is_bipolar;
        }
        let Self::Combine { with, bipolar, .. } = self else {
            return Ok(());
        };
        *bipolar = is_bipolar;
        for name in with.iter().filter_map(|operand| operand.input.as_ref()) {
            let port = port(name).map_err(|reason| format!("`with`: {reason}"))?;
            match port.kind {
                PortType::Bipolar => *bipolar = true,
                PortType::Unipolar | PortType::OnOff => {}
                other => {
                    return Err(format!(
                        "`with`: {} `{name}` is {} (expected unipolar, bipolar or on_off)",
                        port.what,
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

fn from_cc(fields: &mut Fields) -> Option<Node> {
    let cc = fields.required("cc");
    let cc = fields.integer("cc", cc, 0..=127);
    let channel = any_channel(fields);
    cc.zip(channel)
        .map(|(cc, channel)| Node::FromCc { cc, channel })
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

fn arpeggiator(fields: &mut Fields) -> Option<Node> {
    let step = fields.required("step").and_then(|value| {
        let reason = match duration(value.get_ref()) {
            Ok(Time::Fixed(time)) if time < Arpeggio::SHORTEST => {
                "`step` must be 5 ms or more".into()
            }
            Ok(step) => return Some(step),
            Err(expected) => format!("`step` must be {expected}"),
        };
        fields.error(value.span(), reason);
        None
    });
    let order = match fields.optional("order") {
        None => Some(Order::Up),
        Some(value) => {
            let order = Order::parse(value.get_ref());
            if order.is_none() {
                fields.error(value.span(), format!("`order` must be {ORDERS}"));
            }
            order
        }
    };
    let octaves = match fields.optional("octaves") {
        None => Some(1),
        Some(value) => fields.integer("octaves", Some(value), OCTAVES),
    };
    let gate = share(fields, "gate", 0.5);
    let swing = share(fields, "swing", 0.0);
    let hold = flag(fields, "hold", false);
    let rhythm = rhythm(fields);
    Some(Node::Arpeggiator(Arpeggio {
        id: 0,
        step: step?,
        order: order?,
        octaves: octaves?,
        gate: gate?,
        swing: swing?,
        hold: hold?,
        rhythm: rhythm?,
    }))
}

fn envelope(fields: &mut Fields) -> Option<Node> {
    let mut time = |key: &str| {
        let Some(value) = fields.optional(key) else {
            return Some(Time::Fixed(Duration::ZERO));
        };
        let time = duration(value.get_ref());
        if let Err(expected) = time {
            fields.error(value.span(), format!("`{key}` must be {expected}"));
        }
        time.ok()
    };
    let [attack, decay, release] = ["attack", "decay", "release"].map(&mut time);
    let sustain = share(fields, "sustain", 1.0);
    let velocity = share(fields, "velocity", 0.0);
    let retrigger = flag(fields, "retrigger", true);
    let one_shot = flag(fields, "one_shot", false);
    Some(Node::Envelope(Adsr {
        id: 0,
        attack: attack?,
        decay: decay?,
        sustain: sustain?,
        release: release?,
        velocity: velocity?,
        retrigger: retrigger?,
        one_shot: one_shot?,
    }))
}

fn lfo(fields: &mut Fields) -> Option<Node> {
    let period = fields.required("period").and_then(|value| {
        let reason = match duration(value.get_ref()) {
            Ok(Time::Fixed(time)) if time < Oscillation::SHORTEST => {
                "`period` must be 20 ms or more".into()
            }
            Ok(period) => return Some(period),
            Err(expected) => format!("`period` must be {expected}"),
        };
        fields.error(value.span(), reason);
        None
    });
    let shape = match fields.optional("shape") {
        None => Some(Shape::Sine),
        Some(value) => {
            let shape = Shape::parse(value.get_ref());
            if shape.is_none() {
                fields.error(value.span(), format!("`shape` must be {SHAPES}"));
            }
            shape
        }
    };
    let bipolar = match fields.optional("type") {
        None => Some(false),
        Some(value) => match value.get_ref().as_str() {
            Some("unipolar") => Some(false),
            Some("bipolar") => Some(true),
            _ => {
                fields.error(value.span(), "`type` must be unipolar or bipolar");
                None
            }
        },
    };
    let symmetry = share(fields, "symmetry", 0.5);
    let depth = share(fields, "depth", 1.0);
    let phase = share(fields, "phase", 0.0);
    let retrigger = flag(fields, "retrigger", true);
    Some(Node::Lfo(Oscillation {
        id: 0,
        period: period?,
        shape: shape?,
        symmetry: symmetry?,
        bipolar: bipolar?,
        depth: depth?,
        phase: phase?,
        retrigger: retrigger?,
        by_keys: false,
    }))
}

/// An optional number from 0 to 1.
fn share(fields: &mut Fields, key: &str, default: f64) -> Option<f64> {
    let Some(value) = fields.optional(key) else {
        return Some(default);
    };
    let share = unit(value.get_ref());
    if share.is_none() {
        let reason = format!("`{key}` must be a number from 0 to 1");
        fields.error(value.span(), reason);
    }
    share
}

fn flag(fields: &mut Fields, key: &str, default: bool) -> Option<bool> {
    let Some(value) = fields.optional(key) else {
        return Some(default);
    };
    let flag = value.get_ref().as_bool();
    if flag.is_none() {
        fields.error(value.span(), format!("`{key}` must be true or false"));
    }
    flag
}

/// The optional keys `hits`, `steps` and `offset` of an arpeggiator.
fn rhythm(fields: &mut Fields) -> Option<Rhythm> {
    let spans = ["hits", "steps", "offset"].map(|key| fields.span_of(key));
    let Some(span) = spans.iter().flatten().next().cloned() else {
        return Some(Rhythm::FULL);
    };
    let hits = fields.required("hits");
    let hits = fields.integer("hits", hits, HITS);
    let steps = fields.required("steps");
    let steps = fields.integer("steps", steps, STEPS);
    let offset = fields.optional("offset");
    let offset = match offset {
        None => Some(0),
        Some(value) => fields.integer("offset", Some(value), OFFSET),
    };
    let (hits, steps, offset) = (hits?, steps?, offset?);
    if hits > steps {
        fields.error(span, "`hits` cannot be more than `steps`");
        return None;
    }
    Some(Rhythm {
        hits,
        steps,
        offset,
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

/// The optional key `channel`. The outer `None` means it is wrong.
fn any_channel(fields: &mut Fields) -> Option<Option<u8>> {
    let Some(value) = fields.optional("channel") else {
        return Some(None);
    };
    fields.integer("channel", Some(value), 1..=16).map(Some)
}

fn filter(fields: &mut Fields, span: Range<usize>) -> Option<Node> {
    let mut selection = |types, channels, cc| {
        let spans = [types, channels, cc].map(|key| fields.span_of(key));
        let raw = [types, channels, cc].map(|key| fields.optional(key));
        let [raw_types, raw_channels, raw_cc] = raw;
        let selection = Selection {
            types: message_types(fields, types, raw_types),
            channels: fields.integers(channels, raw_channels, 1..=16),
            cc: fields.integers(cc, raw_cc, 0..=127),
        };
        let valid = [
            selection.types.is_some(),
            selection.channels.is_some(),
            selection.cc.is_some(),
        ] == spans.each_ref().map(Option::is_some);
        (selection, spans, valid)
    };
    let (keep, kept, keep_valid) = selection("type", "channels", "cc");
    let (except, dropped, except_valid) = selection("except_type", "except_channels", "except_cc");
    if kept.iter().chain(&dropped).all(Option::is_none) {
        let reason =
            "needs `type`, `channels`, `cc`, `except_type`, `except_channels` or `except_cc`";
        fields.error(span, reason);
        return None;
    }
    if !keep_valid || !except_valid {
        return None;
    }

    // Each setting must have an effect.
    let [kept_type, kept_channels, kept_cc] = kept;
    let [except_type, except_channels, except_cc] = dropped;
    for (key, kept, except) in [
        ("type", &kept_type, &except_type),
        ("channels", &kept_channels, &except_channels),
        ("cc", &kept_cc, &except_cc),
    ] {
        if let (Some(_), Some(except)) = (kept, except) {
            let reason = format!("`{key}` and `except_{key}` cannot be used together");
            fields.error(except.clone(), reason);
            return None;
        }
    }
    let types = keep.types.as_deref();
    if let Some(cc) = kept_cc
        && !types.is_some_and(|types| types.contains(&MessageType::Cc))
    {
        fields.error(cc, "`cc` needs \"cc\" in `type`");
        return None;
    }
    if let Some(cc) = except_cc {
        let dropped = except.types.as_deref().unwrap_or_default();
        if dropped.contains(&MessageType::Cc) {
            fields.error(cc, "`except_type` already drops every CC");
            return None;
        }
        if types.is_some_and(|types| !types.contains(&MessageType::Cc)) {
            fields.error(cc, "`type` already drops every CC");
            return None;
        }
    }
    if let Some((key, channels)) = kept_channels
        .map(|span| ("channels", span))
        .or(except_channels.map(|span| ("except_channels", span)))
        && types.is_some_and(|types| !types.iter().any(|t| t.has_channel()))
    {
        let reason = format!("`{key}` has no effect: clock and sysex have no channel");
        fields.error(channels, reason);
        return None;
    }
    Some(Node::Filter { keep, except })
}

/// One type or a list of them.
fn message_types(
    fields: &mut Fields,
    key: &str,
    value: Option<Spanned<Value>>,
) -> Option<Vec<MessageType>> {
    let value = value?;
    let span = value.span();
    let texts = match value.get_ref() {
        Value::Array(items) => items.iter().map(Value::as_str).collect(),
        one => one.as_str().map(|text| vec![text]),
    };
    let Some(texts) = texts.filter(|texts| !texts.is_empty()) else {
        fields.error(span, format!("`{key}` must be a type or a list of types"));
        return None;
    };
    let mut types = Vec::new();
    for text in texts {
        let found = MessageType::NAMES.iter().find(|(name, _)| *name == text);
        let reason = match found {
            Some((_, found)) if !types.contains(found) => {
                types.push(*found);
                continue;
            }
            Some(_) => format!("`{key}` contains `{text}` twice"),
            None => format!(
                "unknown type `{text}` (expected note, cc, pitchbend, program, aftertouch, clock or sysex)"
            ),
        };
        fields.error(span, reason);
        return None;
    }
    Some(types)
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
    let gives = curve_type(fields);
    let ((points, out), gives) = points.zip(gives)?;
    Some(Node::Curve { points, out, gives })
}

/// The optional key `as`. The outer `None` means it is wrong.
fn curve_type(fields: &mut Fields) -> Option<Option<CurveType>> {
    let Some(value) = fields.optional("as") else {
        return Some(None);
    };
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

/// Probably a MIDI value written by mistake.
pub(super) fn is_large(number: f64) -> bool {
    number.abs() > 10.0
}

fn is_large_value(value: &value::Value) -> bool {
    match value {
        value::Value::Number(number) | value::Value::Bipolar(number) => is_large(*number),
        _ => false,
    }
}

/// The type of these values, which all have the same.
fn type_of(values: &[value::Value]) -> TypeSet {
    let kind = match values.first() {
        Some(value::Value::Number(_)) => ValueType::Unipolar,
        Some(value::Value::Bipolar(_)) => ValueType::Bipolar,
        Some(value::Value::OnOff(_)) => ValueType::OnOff,
        Some(value::Value::Position(_)) => ValueType::Selector,
        Some(value::Value::Duration(_)) => ValueType::Duration,
        None => return TypeSet::default(),
    };
    TypeSet::of(&[kind])
}

/// The highest position, if these are positions.
pub(crate) fn last_position(values: &[value::Value]) -> Option<u8> {
    let positions = values.iter().filter_map(|value| match value {
        value::Value::Position(position) => Some(*position),
        _ => None,
    });
    positions.max()
}

fn map(fields: &mut Fields) -> Option<Node> {
    let from = fields.required("in").and_then(|value| {
        let from = states(&value);
        let twice = |from: &[value::Value]| (1..from.len()).any(|i| from[..i].contains(&from[i]));
        let reason = match &from {
            None => "`in` must be a list of positions, from 0 to 127, or of true and false",
            Some(from) if twice(from) => "`in` contains the same value twice",
            Some(_) => return from,
        };
        fields.error(value.span(), reason);
        None
    });
    let out = results(fields);
    let (from, (out, span)) = from.zip(out)?;
    if from.len() != out.len() {
        let reason = format!(
            "`out` must have as many values as `in`: {}, not {}",
            from.len(),
            out.len()
        );
        fields.error(span, reason);
        return None;
    }
    Some(Node::Map {
        from,
        out,
        memory: Memory::default(),
    })
}

fn zones(fields: &mut Fields) -> Option<Node> {
    let at = fields.required("at").and_then(|value| {
        let items = value.get_ref().as_array();
        let items = items.filter(|items| (1..=127).contains(&items.len()));
        let at: Option<Vec<f64>> = items.and_then(|items| items.iter().map(number).collect());
        let reason = match &at {
            None => "`at` must be a list of 1 to 127 numbers",
            Some(at) if at.windows(2).any(|pair| pair[0] >= pair[1]) => {
                "`at` must be in increasing order"
            }
            Some(_) => return at,
        };
        fields.error(value.span(), reason);
        None
    });
    let margin = share(fields, "margin", 0.0);
    let out = results(fields);
    let ((at, margin), (out, span)) = at.zip(margin).zip(out)?;
    if out.len() != at.len() + 1 {
        let reason = format!(
            "`out` must have one value more than `at`: {}, not {}",
            at.len() + 1,
            out.len()
        );
        fields.error(span, reason);
        return None;
    }
    Some(Node::Zones {
        at,
        out,
        margin,
        memory: Memory::default(),
    })
}

fn time(fields: &mut Fields) -> Option<Time> {
    let time = fields.required("time")?;
    let found = duration(time.get_ref());
    if let Err(expected) = found {
        fields.error(time.span(), format!("`time` must be {expected}"));
    }
    found.ok()
}

fn to_on_off(fields: &mut Fields) -> Option<Node> {
    let threshold = match fields.optional("threshold") {
        None => Some(0.5),
        Some(value) => {
            let threshold = signed_unit(value.get_ref());
            if threshold.is_none() {
                fields.error(value.span(), "`threshold` must be a number from -1 to 1");
            }
            threshold
        }
    };
    let margin = share(fields, "margin", 0.02);
    Some(Node::ToOnOff {
        threshold: threshold?,
        margin: margin?,
        memory: Memory::default(),
    })
}

fn to_selector(fields: &mut Fields) -> Option<Node> {
    let positions = fields.required("positions");
    let positions = fields.integer("positions", positions, COUNT);
    let next = match fields.optional("mode") {
        None => Some(false),
        Some(value) => match value.get_ref().as_str() {
            Some("value") => Some(false),
            Some("next") => Some(true),
            _ => {
                fields.error(value.span(), "`mode` must be value or next");
                None
            }
        },
    };
    Some(Node::ToSelector {
        positions: positions?,
        next: next?,
        memory: Memory::default(),
    })
}

fn steps(fields: &mut Fields) -> Option<Node> {
    let count = fields.required("count");
    let count = fields.integer("count", count, COUNT)?;
    Some(Node::Steps {
        count,
        memory: Memory::default(),
    })
}

/// A list of positions, or of true and false. `None` for anything else.
fn states(value: &Spanned<Value>) -> Option<Vec<value::Value>> {
    let items = value
        .get_ref()
        .as_array()
        .filter(|items| !items.is_empty())?;
    let on_off = items
        .iter()
        .map(|item| item.as_bool().map(value::Value::OnOff));
    let positions = items.iter().map(|item| {
        let position = u8::try_from(item.as_integer()?).ok()?;
        (position < 128).then_some(value::Value::Position(position))
    });
    on_off
        .collect::<Option<_>>()
        .or_else(|| positions.collect())
}

/// The values of `out`, all of the same type, and where they are. `as` tells
/// numbers from positions.
fn results(fields: &mut Fields) -> Option<(Vec<value::Value>, Range<usize>)> {
    let kind = curve_type(fields);
    let value = fields.required("out")?;
    let numbers = |make: fn(f64) -> value::Value| {
        let items = value.get_ref().as_array().filter(|items| !items.is_empty());
        items.and_then(|items| {
            let numbers = items.iter().map(|item| number(item).map(make));
            numbers.collect::<Option<Vec<_>>>()
        })
    };
    let (out, expected) = match kind? {
        None => (
            states(&value),
            "a list of positions, from 0 to 127, or of true and false: for other numbers, add `as`, which must be unipolar or bipolar",
        ),
        Some(CurveType::Unipolar) => (numbers(value::Value::Number), "a list of numbers"),
        Some(CurveType::Bipolar) => (numbers(value::Value::Bipolar), "a list of numbers"),
    };
    if out.is_none() {
        fields.error(value.span(), format!("`out` must be {expected}"));
    }
    out.map(|out| (out, value.span()))
}

/// `with` has numbers and names of inputs, which [`Node::connect`] checks.
fn combine(fields: &mut Fields, operation: Operation) -> Option<Node> {
    let value = fields.required("with")?;
    let items = match value.get_ref() {
        Value::Array(items) => items.as_slice(),
        item => std::slice::from_ref(item),
    };
    let constants: Vec<f64> = items.iter().filter_map(number).collect();
    let names: Vec<&str> = items.iter().filter_map(Value::as_str).collect();
    if items.is_empty() || constants.len() + names.len() < items.len() {
        let reason = "`with` must be the name of an input, a number, or a list of them";
        fields.error(value.span(), reason);
        return None;
    }
    if let Some(i) = (1..names.len()).find(|i| names[..*i].contains(&names[*i])) {
        let reason = format!("`with` contains `{}` twice", names[i]);
        fields.error(value.span(), reason);
        return None;
    }
    let inputs = names.iter().map(|name| Operand {
        input: Some((*name).to_owned()),
        value: None,
    });
    let constants = constants.iter().map(|constant| Operand {
        input: None,
        value: Some(*constant),
    });
    Some(Node::Combine {
        operation,
        with: inputs.chain(constants).collect(),
        bipolar: false,
    })
}

fn to_program(fields: &mut Fields) -> Option<Node> {
    let channel = channel(fields);
    let (bank, choice) = match fields.optional("bank") {
        None => (None, None),
        Some(value) => match (bank(value.get_ref()), value.get_ref()) {
            (Some(bank), _) => (Some(bank), None),
            (None, Value::Table(table)) => match bank_choice(table) {
                Ok(choice) => (None, Some(choice)),
                Err(reason) => {
                    fields.error(value.span(), format!("`bank`: {reason}"));
                    return None;
                }
            },
            _ => {
                let reason = "`bank` must be a number from 0 to 16383, a pair such as [63, 2], or a table with `from` and `options`";
                fields.error(value.span(), reason);
                return None;
            }
        },
    };
    Some(Node::ToProgram {
        channel: channel?,
        bank,
        choice,
    })
}

/// An input of the patch, which [`Node::connect`] checks, and the bank of each
/// of its positions.
fn bank_choice(table: &toml::Table) -> Result<BankChoice, String> {
    if let Some(key) = table
        .keys()
        .find(|key| !["from", "options"].contains(&key.as_str()))
    {
        return Err(format!("unknown key `{key}` (expected from or options)"));
    }
    let input = table.get("from").and_then(Value::as_str);
    let input = input.ok_or("`from` must be the name of an input")?;
    let options = table
        .get("options")
        .and_then(Value::as_array)
        .filter(|options| (2..=128).contains(&options.len()))
        .ok_or("`options` must be a list of 2 to 128 banks")?;
    let options: Option<Vec<u16>> = options.iter().map(bank).collect();
    Ok(BankChoice {
        input: input.to_owned(),
        options: options.ok_or(
            "each of `options` must be a number from 0 to 16383 or a pair such as [63, 2]",
        )?,
    })
}

fn to_duration(fields: &mut Fields) -> Option<Node> {
    let value = fields.required("out")?;
    let items = value.get_ref().as_array().map(Vec::as_slice);
    let found = match items {
        Some([first, last]) => duration(first).and_then(|first| Ok([first, duration(last)?])),
        _ => Err("two durations, such as [\"10ms\", \"2s\"]"),
    };
    let reason = match found {
        Ok([Time::Fixed(first), Time::Fixed(last)]) => {
            if !first.is_zero() && !last.is_zero() {
                return Some(Node::ToDuration { out: [first, last] });
            }
            "`out` must not contain 0: the progression follows the ratio of both ends".into()
        }
        Ok(_) => "`out` cannot contain a note value, such as \"1/8\": most durations between two of them do not follow the tempo. Use a `selector` parameter to choose among them".into(),
        Err(expected) => format!("`out` must be {expected}"),
    };
    fields.error(value.span(), reason);
    None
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

    fn rhythm(hits: u8, steps: u8, offset: u8) -> String {
        let rhythm = Rhythm {
            hits,
            steps,
            offset,
        };
        let plays = |step| if rhythm.plays(step) { 'x' } else { '.' };
        (0..steps.into()).map(plays).collect()
    }

    #[test]
    fn rhythms() {
        for (hits, steps, expected) in [
            (0, 4, "...."),
            (1, 1, "x"),
            (1, 4, "x..."),
            (2, 5, "x.x.."),
            (3, 4, "x.xx"),
            (3, 8, "x..x..x."),
            (4, 4, "xxxx"),
            (4, 16, "x...x...x...x..."),
            (5, 8, "x.xx.xx."),
            (7, 16, "x..x.x.x..x.x.x."),
            // When settings that change while playing do not go together.
            (9, 4, "xxxx"),
        ] {
            assert_eq!(rhythm(hits, steps, 0), expected, "{hits} of {steps}");
        }
        assert_eq!(rhythm(3, 8, 1), ".x..x..x");
        assert_eq!(rhythm(3, 8, 2), "x.x..x..");
        assert_eq!(rhythm(3, 8, 9), rhythm(3, 8, 1));
    }

    /// Wherever one looks, there are as many hits as elsewhere, or one more.
    #[test]
    fn every_rhythm_is_even() {
        for steps in 1..=32_u8 {
            for hits in 1..=steps {
                let rhythm = rhythm(hits, steps, 0);
                assert!(rhythm.starts_with('x'), "{rhythm}");
                let count = |text: &str| text.matches('x').count();
                assert_eq!(count(&rhythm), usize::from(hits));
                let twice = rhythm.repeat(2);
                for length in 1..usize::from(steps) {
                    let counts = (0..usize::from(steps)).map(|i| count(&twice[i..i + length]));
                    let (min, max) = (counts.clone().min(), counts.max());
                    assert!(max.unwrap() - min.unwrap() <= 1, "{rhythm}");
                }
            }
        }
    }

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
