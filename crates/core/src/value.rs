//! Types of the values that travel along a flow.

use std::fmt;
use std::time::Duration;

/// What a value means, which decides the nodes that accept it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    /// Two states, such as a switch.
    OnOff,
    /// One position out of several, such as a program number.
    Selector,
    /// 0.0 to 1.0, such as a potentiometer.
    Unipolar,
    /// -1.0 to 1.0 with a neutral position, such as a pitch wheel.
    Bipolar,
    /// A length of time. It has no maximum of its own, so it is not a quantity
    /// from 0 to 1.
    Duration,
    /// Something that happens at one instant, with no released state.
    Trigger,
    /// A note with its pitch, velocity, start and end.
    Note,
    /// Any other MIDI message.
    Midi,
}

impl ValueType {
    const ALL: [Self; 8] = [
        Self::OnOff,
        Self::Selector,
        Self::Unipolar,
        Self::Bipolar,
        Self::Duration,
        Self::Trigger,
        Self::Note,
        Self::Midi,
    ];
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OnOff => "on/off",
            Self::Selector => "selector",
            Self::Unipolar => "unipolar 0..1",
            Self::Bipolar => "bipolar -1..1",
            Self::Duration => "duration",
            Self::Trigger => "trigger",
            Self::Note => "note",
            Self::Midi => "other MIDI",
        })
    }
}

/// What a control or a flow gives to a parameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    /// Usually 0 to 1.
    Number(f64),
    /// Usually -1 to 1.
    Bipolar(f64),
    OnOff(bool),
    /// Of a selector, from 0.
    Position(u8),
    Duration(Time),
}

/// A length of time as it is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Time {
    Fixed(Duration),
    /// A number of beats, which are quarter notes. The tempo decides how long
    /// they last.
    Beats(f64),
}

impl Time {
    /// The length at a given tempo, for which a beat lasts `beat`.
    #[must_use]
    pub fn at(self, beat: Duration) -> Duration {
        match self {
            Self::Fixed(time) => time,
            Self::Beats(count) => beat.mul_f64(count),
        }
    }
}

/// The value types that can be present at one point of a flow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TypeSet(u8);

impl TypeSet {
    /// Everything a MIDI port carries, and all that an output accepts.
    pub const MIDI: Self = Self::of(&[ValueType::Note, ValueType::Midi]);

    #[must_use]
    pub const fn of(types: &[ValueType]) -> Self {
        let mut bits = 0;
        let mut i = 0;
        while i < types.len() {
            bits |= 1 << types[i] as u8;
            i += 1;
        }
        Self(bits)
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    #[must_use]
    pub const fn difference(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

impl fmt::Display for TypeSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut separator = "";
        for value_type in ValueType::ALL {
            if !self.intersection(Self::of(&[value_type])).is_empty() {
                write!(f, "{separator}{value_type}")?;
                separator = " or ";
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_combine_and_print() {
        let all = TypeSet::of(&ValueType::ALL);
        assert_eq!(all.intersection(TypeSet::MIDI), TypeSet::MIDI);
        assert!(TypeSet::MIDI.difference(all).is_empty());
        assert_eq!(
            TypeSet::of(&[ValueType::Unipolar, ValueType::OnOff]).to_string(),
            "on/off or unipolar 0..1"
        );
    }
}
