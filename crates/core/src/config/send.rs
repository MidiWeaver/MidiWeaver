//! `send` in `setup.toml`: the settings that a device receives when a scene
//! starts, or when it is connected.

use std::collections::BTreeMap;

use serde::Deserialize;
use toml::{Spanned, Value};

use super::controllers::default_reads;
use super::fields::{Fields, Problems, RawTable};
use super::hardware::{Names, Reads};
use super::params::bank;
use crate::midi::Message;
use crate::node::{bank_parts, bipolar_to_midi, to_midi};

/// Messages for one output, in the order they are sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Send {
    /// `None` for those that do not depend on the scene.
    pub scene: Option<usize>,
    pub to: String,
    pub messages: Vec<Message>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawSend {
    to: Option<Spanned<Value>>,
    channel: Option<Spanned<Value>>,
    bank: Option<Spanned<Value>>,
    program: Option<Spanned<Value>>,
    cc: Option<Spanned<RawTable>>,
}

/// One for each output. `scene` comes with its name.
pub(super) fn send(
    scene: Option<(usize, &str)>,
    raw: Spanned<RawSend>,
    names: Option<&Names>,
    problems: &mut Problems,
) -> Vec<Send> {
    let span = raw.span();
    let RawSend {
        to,
        channel,
        bank: raw_bank,
        program,
        cc,
    } = raw.into_inner();
    let owner = scene.map_or_else(
        || "send".into(),
        |(_, name)| format!("send of scene `{name}`"),
    );
    let mut fields = Fields::new(RawTable::new(), span.clone(), owner, problems);

    let empty = cc.as_ref().is_none_or(|cc| cc.get_ref().is_empty());
    if raw_bank.is_none() && program.is_none() && empty {
        let reason = "nothing to send: give a `bank`, a `program` or a `cc`";
        fields.error(span.clone(), reason);
    }
    if channel.is_none() {
        fields.error(span.clone(), "missing key `channel`");
    }
    let channel = fields.integer("channel", channel, 1..=16);
    let program = fields.integer("program", program, 0..=127);
    let number = raw_bank.as_ref().and_then(|value| bank(value.get_ref()));
    if let (Some(value), None) = (raw_bank, number) {
        let reason = "`bank` must be a number from 0 to 16383 or a pair such as [63, 2]";
        fields.error(value.span(), reason);
    }
    let mut values = BTreeMap::new();
    for (number, value) in cc.into_iter().flat_map(Spanned::into_inner) {
        let Some(cc) = controller(number.get_ref()) else {
            let reason = format!(
                "`{}` must be the number of a CC, 0 to 127",
                number.get_ref()
            );
            fields.error(number.span(), reason);
            continue;
        };
        match midi_value(cc, value.get_ref()) {
            Ok(value) => {
                values.insert(cc, value);
            }
            Err(reason) => fields.error(value.span(), reason),
        }
    }
    let outputs = match to {
        Some(to) => outputs(&to, names, &mut fields),
        None => {
            fields.error(span, "missing key `to`");
            Vec::new()
        }
    };

    let Some(channel) = channel else {
        return Vec::new();
    };
    // The bank first, because a synthesizer takes it into account when it
    // receives the program, which may in turn reset the other settings.
    let control = |(number, value)| Message::ControlChange {
        channel,
        number,
        value,
    };
    let program = program.map(|number| Message::ProgramChange { channel, number });
    let bank = number.into_iter().flat_map(bank_parts).map(control);
    let messages: Vec<Message> = bank
        .chain(program)
        .chain(values.into_iter().map(control))
        .collect();
    let scene = scene.map(|(scene, _)| scene);
    let outputs = outputs.into_iter();
    outputs
        .map(|to| Send {
            scene,
            to,
            messages: messages.clone(),
        })
        .collect()
}

/// Each number can only be written in one way, so none can be there twice.
fn controller(text: &str) -> Option<u8> {
    let number: u8 = text.parse().ok()?;
    (number < 128 && number.to_string() == text).then_some(number)
}

/// Reads a value with the type of its CC.
fn midi_value(cc: u8, value: &Value) -> Result<u8, String> {
    let reads = default_reads(cc)
        .map_err(|name| format!("CC {cc} ({name}) is not a setting: it cannot be sent"))?;
    let number = match value {
        Value::Integer(0) => Some(0.0),
        Value::Integer(1) => Some(1.0),
        Value::Integer(-1) => Some(-1.0),
        Value::Float(number) => Some(*number),
        _ => None,
    };
    let within = |low: f64| number.filter(|number| (low..=1.0).contains(number));
    let on_off = value.as_bool().map(|on| if on { 127 } else { 0 });
    let (midi, expected) = match reads {
        Reads::Unipolar => (within(0.0).map(to_midi), "a number from 0.0 to 1.0"),
        Reads::Bipolar => (
            within(-1.0).map(bipolar_to_midi),
            "a number from -1.0 to 1.0",
        ),
        // A number for a half-pedal, or for a device that uses it otherwise.
        Reads::OnOff => (
            on_off.or(within(0.0).map(to_midi)),
            "true, false or a number from 0.0 to 1.0",
        ),
        Reads::Selector => {
            return Err(format!("CC {cc} is a part of the bank: use `bank`"));
        }
    };
    midi.ok_or_else(|| format!("CC {cc} must be {expected}"))
}

/// One name or a list of names.
pub(super) fn outputs(
    to: &Spanned<Value>,
    names: Option<&Names>,
    fields: &mut Fields,
) -> Vec<String> {
    let list: Option<Vec<&str>> = match to.get_ref() {
        Value::String(name) => Some(vec![name]),
        Value::Array(items) if !items.is_empty() => items.iter().map(Value::as_str).collect(),
        _ => None,
    };
    let Some(list) = list else {
        let reason = "`to` must be the name of an output or a list of names";
        fields.error(to.span(), reason);
        return Vec::new();
    };
    for (i, name) in list.iter().enumerate() {
        if list[..i].contains(name) {
            fields.error(to.span(), format!("`to` contains `{name}` twice"));
        } else if names.is_some_and(|names| !names.outputs.contains_key(*name)) {
            fields.error(to.span(), format!("unknown output `{name}`"));
        }
    }
    list.into_iter().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_have_the_type_of_their_cc() {
        let float = |cc, value| midi_value(cc, &Value::Float(value));
        let integer = |cc, value| midi_value(cc, &Value::Integer(value));
        let boolean = |cc, value| midi_value(cc, &Value::Boolean(value));
        assert_eq!(float(7, 0.5), Ok(64));
        assert_eq!(integer(7, 1), Ok(127));
        assert_eq!(
            [-1.0, 0.0, 1.0].map(|v| float(10, v)),
            [Ok(0), Ok(64), Ok(127)]
        );
        assert_eq!([false, true].map(|v| boolean(64, v)), [Ok(0), Ok(127)]);
        assert_eq!(float(64, 0.5), Ok(64));

        for (result, reason) in [
            (integer(7, 100), "CC 7 must be a number from 0.0 to 1.0"),
            (float(7, -0.1), "CC 7 must be a number from 0.0 to 1.0"),
            (float(7, f64::NAN), "CC 7 must be a number from 0.0 to 1.0"),
            (boolean(7, true), "CC 7 must be a number from 0.0 to 1.0"),
            (boolean(10, true), "CC 10 must be a number from -1.0 to 1.0"),
            (
                integer(64, 127),
                "CC 64 must be true, false or a number from 0.0 to 1.0",
            ),
            (integer(0, 63), "CC 0 is a part of the bank: use `bank`"),
            (integer(32, 2), "CC 32 is a part of the bank: use `bank`"),
            (
                integer(123, 0),
                "CC 123 (All Notes Off) is not a setting: it cannot be sent",
            ),
        ] {
            assert_eq!(result, Err(reason.into()));
        }
    }

    /// As the documentation says: three decimals reach any value of a manual.
    #[test]
    fn three_decimals_are_enough() {
        for value in 0..=127_u8 {
            let written = (f64::from(value) / 127.0 * 1000.0).round() / 1000.0;
            assert_eq!(midi_value(7, &Value::Float(written)), Ok(value));
        }
    }
}
