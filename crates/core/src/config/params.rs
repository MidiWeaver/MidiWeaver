//! The parameters of a patch: their types, and their use in nodes as `"$name"`.

use std::collections::BTreeMap;
use std::time::Duration;

use toml::{Spanned, Value};

use super::fields::{Fields, Problems, RawTable, table};
use super::node::{
    COUNT, HITS, OCTAVES, OFFSET, ORDERS, Order, SHAPES, STEPS, Setting, Shape, Slot,
};
use super::patch::PortType;
use crate::value::{self, Time, TypeSet, ValueType};

/// The type of a value that a node or a parameter takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Unipolar,
    Bipolar,
    OnOff,
    /// Any number. Only a node takes it: a parameter has a range.
    Number,
    Channel,
    Note,
    Cc,
    Semitones,
    Intervals,
    Bank,
    Duration,
    /// Only a node takes them: a parameter gives them with a selector.
    Order,
    Shape,
    Octaves,
    Hits,
    Steps,
    Offset,
    Count,
}

impl Kind {
    const ALL: [Self; 10] = [
        Self::Unipolar,
        Self::Bipolar,
        Self::OnOff,
        Self::Channel,
        Self::Note,
        Self::Cc,
        Self::Semitones,
        Self::Intervals,
        Self::Bank,
        Self::Duration,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Unipolar => "unipolar",
            Self::Bipolar => "bipolar",
            Self::OnOff => "on_off",
            Self::Number => "number",
            Self::Channel => "channel",
            Self::Note => "note",
            Self::Cc => "cc",
            Self::Semitones => "semitones",
            Self::Intervals => "intervals",
            Self::Bank => "bank",
            Self::Duration => "duration",
            Self::Order => "a selector of orders",
            Self::Shape => "a selector of shapes",
            Self::Octaves => "a selector of numbers from 1 to 4",
            Self::Hits => "a selector of numbers from 0 to 32",
            Self::Steps => "a selector of numbers from 1 to 32",
            Self::Offset => "a selector of numbers from 0 to 31",
            Self::Count => "a selector of numbers from 2 to 128",
        }
    }

    const fn expected(self) -> &'static str {
        match self {
            Self::Unipolar => "a number from 0 to 1",
            Self::Bipolar => "a number from -1 to 1",
            Self::OnOff => "true or false",
            Self::Number => "a number",
            Self::Channel => "an integer from 1 to 16",
            Self::Note | Self::Cc => "an integer from 0 to 127",
            Self::Semitones => "an integer from -127 to 127",
            Self::Intervals => "a list of different integers from -127 to 127",
            Self::Bank => "a number from 0 to 16383 or a pair such as [63, 2]",
            Self::Duration => DURATION,
            Self::Order => ORDERS,
            Self::Shape => SHAPES,
            Self::Octaves => "an integer from 1 to 4",
            Self::Hits => "an integer from 0 to 32",
            Self::Steps => "an integer from 1 to 32",
            Self::Offset => "an integer from 0 to 31",
            Self::Count => "an integer from 2 to 128",
        }
    }

    fn accepts(self, value: &Value) -> bool {
        let integer = |value: &Value, min, max| {
            value
                .as_integer()
                .is_some_and(|number| (min..=max).contains(&number))
        };
        match self {
            Self::Unipolar => unit(value).is_some(),
            Self::Bipolar => signed_unit(value).is_some(),
            Self::OnOff => value.as_bool().is_some(),
            Self::Number => number(value).is_some(),
            Self::Channel => integer(value, 1, 16),
            Self::Note | Self::Cc => integer(value, 0, 127),
            Self::Semitones => integer(value, -127, 127),
            Self::Intervals => value.as_array().is_some_and(|items| {
                !items.is_empty()
                    && items.iter().all(|item| integer(item, -127, 127))
                    && (1..items.len()).all(|i| !items[..i].contains(&items[i]))
            }),
            Self::Bank => bank(value).is_some(),
            Self::Duration => duration(value).is_ok(),
            Self::Order => Order::parse(value).is_some(),
            Self::Shape => Shape::parse(value).is_some(),
            Self::Octaves => integer(value, *OCTAVES.start(), *OCTAVES.end()),
            Self::Hits => integer(value, *HITS.start(), *HITS.end()),
            Self::Steps => integer(value, *STEPS.start(), *STEPS.end()),
            Self::Offset => integer(value, *OFFSET.start(), *OFFSET.end()),
            Self::Count => integer(value, *COUNT.start(), *COUNT.end()),
        }
    }

    const fn of(slot: Slot) -> Self {
        match slot {
            Slot::Channel | Slot::Channels(_) | Slot::ExceptChannels(_) => Self::Channel,
            Slot::Note | Slot::First | Slot::Below | Slot::Root => Self::Note,
            Slot::Cc | Slot::Ccs(_) | Slot::ExceptCcs(_) => Self::Cc,
            Slot::Velocity
            | Slot::Gate
            | Slot::Swing
            | Slot::Sustain
            | Slot::Symmetry
            | Slot::Depth
            | Slot::Phase
            | Slot::Margin => Self::Unipolar,
            Slot::Hold | Slot::Retrigger | Slot::OneShot => Self::OnOff,
            Slot::Out(_) | Slot::With(_) | Slot::Threshold => Self::Number,
            Slot::Semitones => Self::Semitones,
            Slot::Intervals => Self::Intervals,
            Slot::Bank => Self::Bank,
            Slot::Time | Slot::Step | Slot::Attack | Slot::Decay | Slot::Release | Slot::Period => {
                Self::Duration
            }
            Slot::Order => Self::Order,
            Slot::Shape => Self::Shape,
            Slot::Octaves => Self::Octaves,
            Slot::Hits => Self::Hits,
            Slot::Steps => Self::Steps,
            Slot::Offset => Self::Offset,
            Slot::Count => Self::Count,
        }
    }

    /// Whether every value of this kind is also one of `other`.
    fn fits(self, other: Self) -> bool {
        self == other || (matches!(self, Self::Unipolar | Self::Bipolar) && other == Self::Number)
    }

    fn setting(self, value: &Value) -> Option<Setting> {
        match self {
            Self::Unipolar => unit(value).map(Setting::Number),
            Self::Bipolar => signed_unit(value).map(Setting::Number),
            Self::OnOff => value.as_bool().map(Setting::OnOff),
            Self::Number => number(value).map(Setting::Number),
            Self::Channel
            | Self::Note
            | Self::Cc
            | Self::Octaves
            | Self::Hits
            | Self::Steps
            | Self::Offset
            | Self::Count => {
                let id = value.as_integer()?.try_into().ok()?;
                Some(Setting::Id(id))
            }
            Self::Semitones => {
                let semitones = value.as_integer()?.try_into().ok()?;
                Some(Setting::Semitones(semitones))
            }
            Self::Intervals => value
                .as_array()?
                .iter()
                .map(|item| item.as_integer()?.try_into().ok())
                .collect::<Option<_>>()
                .map(Setting::Intervals),
            Self::Bank => bank(value).map(Setting::Bank),
            Self::Duration => duration(value).ok().map(Setting::Duration),
            Self::Order => Order::parse(value).map(Setting::Order),
            Self::Shape => Shape::parse(value).map(Setting::Shape),
        }
    }
}

/// The number of a bank, or the two parts that manuals often call MSB and LSB.
pub(super) fn bank(value: &Value) -> Option<u16> {
    let part = |value: &Value, size: u16| {
        let number = u16::try_from(value.as_integer()?).ok()?;
        (number < size).then_some(number)
    };
    match value.as_array().map(Vec::as_slice) {
        None => part(value, 1 << 14),
        Some([coarse, fine]) => Some(part(coarse, 1 << 7)? << 7 | part(fine, 1 << 7)?),
        Some(_) => None,
    }
}

const DURATION: &str = "a duration from 0 to 60 s, such as \"250ms\", \"1.5s\", \"2Hz\" or \"1/8\"";
const LONGEST: f64 = 60.0;
/// Four whole notes, which last less than 60 s at the slowest tempo.
const MOST_BEATS: f64 = 16.0;

/// A frequency gives the duration of one period, and a tempo that of a beat.
/// The error is what the value should have been.
pub(super) fn duration(value: &Value) -> Result<Time, &'static str> {
    let text = value.as_str().ok_or(DURATION)?;
    if text.contains('/') {
        return beats(text).map(Time::Beats).ok_or(DURATION);
    }
    // An amount of digits and one point: `parse` also takes `1e3` or `inf`.
    let amount = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    if !amount.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err(DURATION);
    }
    let unit = &text[amount.len()..];
    let amount: f64 = amount.parse().map_err(|_| DURATION)?;
    let seconds = match unit {
        "ms" => amount / 1000.0,
        "s" => amount,
        "Hz" => 1.0 / amount,
        "bpm" => 60.0 / amount,
        _ => return Err(DURATION),
    };
    if seconds > LONGEST {
        return Err(DURATION);
    }
    let time = Duration::try_from_secs_f64(seconds).map_err(|_| DURATION)?;
    Ok(Time::Fixed(time))
}

/// How many quarter notes a note value lasts: a fraction of a whole note, with
/// `t` for a triplet or a point for a dotted note.
fn beats(text: &str) -> Option<f64> {
    let (fraction, factor) = if let Some(fraction) = text.strip_suffix('t') {
        (fraction, 2.0 / 3.0)
    } else if let Some(fraction) = text.strip_suffix('.') {
        (fraction, 1.5)
    } else {
        (text, 1.0)
    };
    let (count, division) = fraction.split_once('/')?;
    let number = |text: &str| {
        // `parse` also takes a sign.
        let digits = text.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| text.parse::<u8>().ok())?
    };
    let (count, division) = (number(count)?, number(division)?);
    if count == 0 || !division.is_power_of_two() || division > 64 {
        return None;
    }
    let beats = 4.0 * f64::from(count) / f64::from(division) * factor;
    (beats <= MOST_BEATS).then_some(beats)
}

/// A number from 0 to 1.
pub(super) fn unit(value: &Value) -> Option<f64> {
    signed_unit(value).filter(|number| *number >= 0.0)
}

/// A number from -1 to 1.
pub(super) fn signed_unit(value: &Value) -> Option<f64> {
    number(value).filter(|number| (-1.0..=1.0).contains(number))
}

/// Any number except infinity and `nan`, which TOML allows.
pub(super) fn number(value: &Value) -> Option<f64> {
    #[allow(clippy::cast_precision_loss)]
    let number = value
        .as_float()
        .or(value.as_integer().map(|number| number as f64))?;
    number.is_finite().then_some(number)
}

#[derive(Debug)]
enum Type {
    Plain(Kind),
    /// The value is a position in this list, from 0.
    Selector(Vec<Value>),
}

#[derive(Debug)]
pub(super) struct Param {
    kind: Type,
    pub default: Option<Value>,
}

impl Param {
    pub fn parse(name: &str, value: Spanned<Value>, problems: &mut Problems) -> Option<Self> {
        let owner = format!("parameter `{name}`");
        let span = value.span();
        let mut fields = Fields::new(table(value, &owner, problems)?, span, owner, problems);
        let name = fields.required("type");
        let name = fields.string("type", name)?;
        let (name_span, name) = (name.span(), name.into_inner());

        let kind = if name == "selector" {
            let options = fields.required("options")?;
            match options.get_ref().as_array() {
                Some(list) if (1..=128).contains(&list.len()) => {
                    fields.check_names(list.len(), "`options`");
                    Type::Selector(list.clone())
                }
                _ => {
                    fields.error(
                        options.span(),
                        "`options` must be a list of 1 to 128 values",
                    );
                    return None;
                }
            }
        } else if let Some(kind) = Kind::ALL.into_iter().find(|kind| kind.name() == name) {
            Type::Plain(kind)
        } else {
            let reason = format!(
                "unknown type `{name}` (expected unipolar, bipolar, on_off, selector, channel, note, cc, semitones, intervals, bank or duration)"
            );
            fields.error(name_span, reason);
            return None;
        };

        let default = fields.optional("default");
        let param = Self {
            kind,
            default: default.as_ref().map(|value| value.get_ref().clone()),
        };
        match default {
            Some(value) => {
                if let Err(expected) = param.check(value.get_ref()) {
                    fields.error(value.span(), format!("`default` must be {expected}"));
                }
            }
            // The position of the control may be unknown at startup.
            None if param.follows().is_some() => {
                fields.error(name_span, format!("type `{name}` needs a `default`"));
            }
            None => {}
        }
        fields.finish();
        Some(param)
    }

    /// The type of control that this parameter can follow, if any.
    pub const fn follows(&self) -> Option<PortType> {
        match self.kind {
            Type::Plain(Kind::Unipolar) => Some(PortType::Unipolar),
            Type::Plain(Kind::Bipolar) => Some(PortType::Bipolar),
            Type::Plain(Kind::OnOff) => Some(PortType::OnOff),
            Type::Selector(_) => Some(PortType::Selector),
            Type::Plain(_) => None,
        }
    }

    /// The types that a flow may give to this parameter, if it can set it.
    pub fn receives(&self) -> Option<TypeSet> {
        match self.kind {
            Type::Plain(Kind::Duration) => Some(TypeSet::of(&[ValueType::Duration])),
            _ => self.follows().map(PortType::receives),
        }
    }

    /// What `value` gives, for a type that can change while playing.
    pub fn start(&self, value: &Value) -> Option<value::Value> {
        match self.kind {
            Type::Plain(Kind::Unipolar) => number(value).map(value::Value::Number),
            Type::Plain(Kind::Bipolar) => number(value).map(value::Value::Bipolar),
            Type::Plain(Kind::OnOff) => value.as_bool().map(value::Value::OnOff),
            Type::Plain(Kind::Duration) => duration(value).ok().map(value::Value::Duration),
            Type::Selector(_) => {
                let position = value.as_integer()?.try_into().ok()?;
                Some(value::Value::Position(position))
            }
            Type::Plain(_) => None,
        }
    }

    /// The numbers it can give, if it is a list of numbers.
    pub fn numbers(&self) -> impl Iterator<Item = f64> {
        let options = match &self.kind {
            Type::Selector(options) => options.as_slice(),
            Type::Plain(_) => &[],
        };
        options.iter().filter_map(number)
    }

    /// How many positions a selector has.
    pub fn positions(&self) -> Option<u8> {
        match &self.kind {
            Type::Selector(options) => options.len().try_into().ok(),
            Type::Plain(_) => None,
        }
    }

    /// What each position of a selector puts in `slot`.
    pub fn options(&self, slot: Slot) -> Option<Vec<Setting>> {
        match &self.kind {
            Type::Selector(options) => options
                .iter()
                .map(|option| Kind::of(slot).setting(option))
                .collect(),
            Type::Plain(_) => None,
        }
    }

    /// What the value should have been, if it is wrong.
    pub fn check(&self, value: &Value) -> Result<(), String> {
        match &self.kind {
            Type::Plain(kind) if !kind.accepts(value) => Err(kind.expected().into()),
            Type::Selector(options) if self.option(value).is_none() => {
                Err(format!("an integer from 0 to {}", options.len() - 1))
            }
            _ => Ok(()),
        }
    }

    /// Any valid value, to check a patch on its own.
    pub fn sample(&self) -> Value {
        match (&self.default, &self.kind) {
            (Some(value), _) => value.clone(),
            (None, Type::Plain(Kind::Channel)) => Value::Integer(1),
            (None, Type::Plain(Kind::Intervals)) => Value::Array(vec![Value::Integer(0)]),
            (None, Type::Plain(Kind::OnOff)) => Value::Boolean(false),
            (None, Type::Plain(Kind::Duration)) => Value::String("100ms".into()),
            (None, _) => Value::Integer(0),
        }
    }

    fn option(&self, position: &Value) -> Option<&Value> {
        let Type::Selector(options) = &self.kind else {
            return None;
        };
        options.get(usize::try_from(position.as_integer()?).ok()?)
    }

    /// The value for a node that takes a `kind`; `None` if it does not fit.
    fn value(&self, kind: Kind, value: &Value) -> Option<Value> {
        match &self.kind {
            Type::Plain(own) => own.fits(kind).then(|| value.clone()),
            // Every option must fit, not only the one selected now.
            Type::Selector(options) => options
                .iter()
                .all(|option| kind.accepts(option))
                .then(|| self.option(value).cloned())?,
        }
    }

    const fn type_name(&self) -> &'static str {
        match &self.kind {
            Type::Plain(kind) => kind.name(),
            Type::Selector(_) => "selector",
        }
    }
}

/// The parameters of a patch with the values of one route.
pub(super) struct Scope<'a> {
    pub params: &'a BTreeMap<String, Param>,
    pub values: &'a BTreeMap<String, Value>,
}

impl Scope<'_> {
    /// Replaces each `"$name"` in the table of a node, and returns where each
    /// parameter was. `None` if one is wrong.
    pub fn resolve(
        &self,
        node: &mut RawTable,
        problems: &mut Problems,
    ) -> Option<Vec<(String, Slot)>> {
        let owner = node
            .iter()
            .find(|(key, _)| key.get_ref() == "node")
            .and_then(|(_, name)| name.get_ref().as_str())
            .map_or_else(|| "node".into(), |name| format!("node `{name}`"));
        // Their results are not only numbers.
        let fixed = matches!(owner.as_str(), "node `map`" | "node `zones`");
        let mut uses = Vec::new();
        let mut valid = true;
        for (key, value) in node.iter_mut() {
            let span = value.span();
            let found = self.resolve_value(key.get_ref(), value.get_mut(), &mut uses);
            let found = found.and_then(|()| {
                if fixed && !uses.is_empty() {
                    return Err(format!("`{}` cannot take a parameter", key.get_ref()));
                }
                Ok(())
            });
            if let Err(reason) = found {
                problems.add(span, format!("{owner}: {reason}"));
                valid = false;
            }
        }
        valid.then_some(uses)
    }

    fn resolve_value(
        &self,
        key: &str,
        value: &mut Value,
        uses: &mut Vec<(String, Slot)>,
    ) -> Result<(), String> {
        if reference(value).is_some() {
            return self.replace(key, None, value, uses);
        }
        let Value::Array(items) = value else {
            return Ok(());
        };
        // Before replacing: two parameters may have the same value, which is
        // harmless in a filter.
        if matches!(key, "channels" | "cc" | "except_channels" | "except_cc")
            && (1..items.len()).any(|i| items[..i].contains(&items[i]))
        {
            return Err(format!("`{key}` contains the same number twice"));
        }
        for (i, item) in items.iter_mut().enumerate() {
            if reference(item).is_some() {
                self.replace(key, Some(i), item, uses)?;
            }
        }
        Ok(())
    }

    fn replace(
        &self,
        key: &str,
        index: Option<usize>,
        value: &mut Value,
        uses: &mut Vec<(String, Slot)>,
    ) -> Result<(), String> {
        let name = reference(value).unwrap_or_default().to_owned();
        let param = self
            .params
            .get(&name)
            .ok_or_else(|| format!("unknown parameter `${name}`"))?;
        let slot =
            Slot::of(key, index).ok_or_else(|| format!("`{key}` cannot take a parameter"))?;
        let kind = Kind::of(slot);
        *value = self
            .values
            .get(&name)
            .and_then(|value| param.value(kind, value))
            .ok_or_else(|| {
                format!(
                    "`{key}` expects {}, which `${name}` ({}) does not give",
                    kind.name(),
                    param.type_name()
                )
            })?;
        uses.push((name, slot));
        Ok(())
    }
}

fn reference(value: &Value) -> Option<&str> {
    name(value.as_str()?)
}

/// The parameter that a text such as `$name` stands for.
pub(super) fn name(text: &str) -> Option<&str> {
    text.strip_prefix('$')
}
