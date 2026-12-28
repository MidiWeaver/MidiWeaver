//! `hardware.toml`: inputs, outputs and the panic switch.

use std::collections::BTreeMap;

use serde::Deserialize;
use toml::Spanned;

use super::fields::{Fields, Problems, RawTable};
use crate::value::{TypeSet, ValueType};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hardware {
    pub inputs: BTreeMap<String, Input>,
    pub outputs: BTreeMap<String, Output>,
    /// Name of the switch that triggers panic.
    pub panic: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Midi {
        /// Case-insensitive part of the ALSA port name.
        device: String,
        usb: UsbKeys,
    },
    Adc {
        bus: SpiBus,
        channel: u8,
        /// Smallest raw movement that is reported.
        deadband: u16,
    },
    Switch {
        chip: SwitchChip,
        pin: SwitchPin,
        debounce_ms: u16,
    },
}

impl Input {
    /// The types of value this input produces.
    #[must_use]
    pub const fn produces(&self) -> TypeSet {
        match self {
            Self::Midi { .. } => TypeSet::MIDI,
            Self::Adc { .. } => TypeSet::of(&[ValueType::Unipolar]),
            Self::Switch { .. } => TypeSet::of(&[ValueType::OnOff]),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    /// Case-insensitive part of the ALSA port name.
    pub device: String,
    pub usb: UsbKeys,
}

/// Optional keys that tell apart devices with the same name. Every key given
/// must match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UsbKeys {
    /// `vendor:product`, in lowercase hexadecimal.
    pub id: Option<String>,
    pub serial: Option<String>,
    /// Where the device is plugged, such as `1-1.3`.
    pub path: Option<String>,
}

/// `spi0.1` is bus 0, chip select 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpiBus {
    pub bus: u8,
    pub chip_select: u8,
}

/// The MCP23017 a switch is wired to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchChip {
    /// 1 for `i2c-1`.
    pub i2c_bus: u8,
    pub address: u8,
    /// Pi GPIO connected to INTA.
    pub interrupt: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchPin {
    pub bank: Bank,
    /// 0 to 6.
    pub number: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bank {
    A,
    B,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawHardware {
    panic: Option<Spanned<String>>,
    #[serde(default)]
    inputs: BTreeMap<Spanned<String>, RawTable>,
    #[serde(default)]
    outputs: BTreeMap<Spanned<String>, RawTable>,
}

/// Names whose definition is wrong are `None`, so that routes using them are
/// not reported a second time as unknown.
pub(super) struct Names {
    pub inputs: BTreeMap<String, Option<Input>>,
    pub outputs: BTreeMap<String, Option<Output>>,
    panic: Option<String>,
}

impl Names {
    /// `None` if any definition is wrong.
    pub fn complete(self) -> Option<Hardware> {
        Some(Hardware {
            inputs: all_valid(self.inputs)?,
            outputs: all_valid(self.outputs)?,
            panic: self.panic,
        })
    }
}

fn all_valid<T>(map: BTreeMap<String, Option<T>>) -> Option<BTreeMap<String, T>> {
    map.into_iter().map(|(k, v)| Some((k, v?))).collect()
}

pub(super) fn parse(text: &str, problems: &mut Problems) -> Option<Names> {
    let raw: RawHardware = super::deserialize(text, problems)?;

    let mut inputs = BTreeMap::new();
    let mut chips = Vec::new();
    // File order, so that the second of two conflicting definitions is reported.
    let mut raw_inputs: Vec<_> = raw.inputs.into_iter().collect();
    raw_inputs.sort_by_key(|(name, _)| name.span().start);
    for (name, table) in raw_inputs {
        let fields = Fields::new(
            table,
            name.span(),
            format!("input `{}`", name.get_ref()),
            problems,
        );
        inputs.insert(name.into_inner(), input(fields, &mut chips));
    }

    let mut outputs = BTreeMap::new();
    for (name, table) in raw.outputs {
        let fields = Fields::new(
            table,
            name.span(),
            format!("output `{}`", name.get_ref()),
            problems,
        );
        outputs.insert(name.into_inner(), output(fields));
    }

    if let Some(name) = &raw.panic {
        match inputs.get(name.get_ref()) {
            Some(Some(Input::Switch { .. }) | None) => {}
            Some(Some(_)) => problems.add(
                name.span(),
                format!("panic: input `{}` is not a switch", name.get_ref()),
            ),
            None => problems.add(
                name.span(),
                format!("panic: unknown input `{}`", name.get_ref()),
            ),
        }
    }

    Some(Names {
        inputs,
        outputs,
        panic: raw.panic.map(Spanned::into_inner),
    })
}

fn input(mut fields: Fields, chips: &mut Vec<SwitchChip>) -> Option<Input> {
    let value = fields.required("type");
    let kind = fields.string("type", value)?;
    let input = match kind.get_ref().as_str() {
        "midi" => port(&mut fields).map(|(device, usb)| Input::Midi { device, usb }),
        "adc" => adc(&mut fields),
        "switch" => switch(&mut fields, chips),
        other => {
            let reason = format!("unknown type `{other}` (expected midi, adc or switch)");
            fields.error(kind.span(), reason);
            return None;
        }
    };
    fields.finish();
    input
}

fn output(mut fields: Fields) -> Option<Output> {
    let value = fields.required("type");
    let kind = fields.string("type", value)?;
    if kind.get_ref() != "midi" {
        let reason = format!("unknown type `{}` (expected midi)", kind.get_ref());
        fields.error(kind.span(), reason);
        return None;
    }
    let port = port(&mut fields);
    fields.finish();
    port.map(|(device, usb)| Output { device, usb })
}

/// `device` and the optional USB keys.
fn port(fields: &mut Fields) -> Option<(String, UsbKeys)> {
    let value = fields.required("device");
    let device = fields.string("device", value).map(Spanned::into_inner);
    let id = optional(fields, "usb_id", "like \"1c75:0288\"", |text| {
        let (vendor, product) = text.split_once(':')?;
        let hex = |part: &str| part.len() == 4 && part.bytes().all(|b| b.is_ascii_hexdigit());
        (hex(vendor) && hex(product)).then(|| text.to_ascii_lowercase())
    });
    let serial = optional(fields, "usb_serial", "a serial number", |text| {
        Some(text.to_owned())
    });
    let path = optional(fields, "usb_path", "like \"1-1.3\"", |text| {
        let (bus, ports) = text.split_once('-')?;
        let number = |part: &str| digits(part).is_some();
        (number(bus) && ports.split('.').all(number)).then(|| text.to_owned())
    });
    let usb = UsbKeys {
        id: id?,
        serial: serial?,
        path: path?,
    };
    Some((device?, usb))
}

/// An optional string with a fixed format. The outer `None` means it is wrong.
fn optional(
    fields: &mut Fields,
    key: &str,
    expected: &str,
    parse: impl Fn(&str) -> Option<String>,
) -> Option<Option<String>> {
    if fields.span_of(key).is_none() {
        return Some(None);
    }
    parsed(fields, key, expected, parse).map(Some)
}

fn adc(fields: &mut Fields) -> Option<Input> {
    let chip = chip(fields, "mcp3008");
    let bus = parsed(fields, "bus", "like \"spi0.0\"", |text| {
        let (bus, chip_select) = text.strip_prefix("spi")?.split_once('.')?;
        Some(SpiBus {
            bus: digits(bus)?,
            chip_select: digits(chip_select)?,
        })
    });
    let channel = fields.required("channel");
    let channel = fields.integer("channel", channel, 0..=7);
    let deadband = fields.optional("deadband");
    let has_deadband = deadband.is_some();
    let deadband = fields.integer("deadband", deadband, 0..=1023);
    chip?;
    Some(Input::Adc {
        bus: bus?,
        channel: channel?,
        deadband: or_default(has_deadband, deadband, 4)?,
    })
}

fn switch(fields: &mut Fields, chips: &mut Vec<SwitchChip>) -> Option<Input> {
    let chip = chip(fields, "mcp23017");
    let i2c_bus = parsed(fields, "bus", "like \"i2c-1\"", |text| {
        digits(text.strip_prefix("i2c-")?)
    });
    let address = fields.optional("address");
    let has_address = address.is_some();
    let address = fields.integer("address", address, 0x20..=0x27);
    let pin = parsed(fields, "pin", "GPA0 to GPA6 or GPB0 to GPB6", |text| {
        let (bank, number) = if let Some(number) = text.strip_prefix("GPA") {
            (Bank::A, number)
        } else {
            (Bank::B, text.strip_prefix("GPB")?)
        };
        let number = digits(number).filter(|n| *n <= 6)?;
        Some(SwitchPin { bank, number })
    });
    let interrupt_span = fields.span_of("interrupt");
    let interrupt = parsed(fields, "interrupt", "GPIO0 to GPIO27", |text| {
        digits(text.strip_prefix("GPIO")?).filter(|n| *n <= 27)
    });
    let debounce = fields.optional("debounce_ms");
    let has_debounce = debounce.is_some();
    let debounce = fields.integer("debounce_ms", debounce, 0..=1000);

    chip?;
    let chip = SwitchChip {
        i2c_bus: i2c_bus?,
        address: or_default(has_address, address, 0x20)?,
        interrupt: interrupt?,
    };
    check_interrupt(fields, chip, interrupt_span?, chips);
    Some(Input::Switch {
        chip,
        pin: pin?,
        debounce_ms: or_default(has_debounce, debounce, 10)?,
    })
}

/// A chip has one INTA wire, and that wire belongs to one chip.
fn check_interrupt(
    fields: &mut Fields,
    chip: SwitchChip,
    span: std::ops::Range<usize>,
    chips: &mut Vec<SwitchChip>,
) {
    for known in chips.iter() {
        let same_chip = (known.i2c_bus, known.address) == (chip.i2c_bus, chip.address);
        let same_interrupt = known.interrupt == chip.interrupt;
        if same_chip && !same_interrupt {
            let reason = format!(
                "`interrupt` must be GPIO{}, as for the other switches of this chip",
                known.interrupt
            );
            return fields.error(span, reason);
        }
        if same_interrupt && !same_chip {
            let reason = format!("GPIO{} is already used by another chip", chip.interrupt);
            return fields.error(span, reason);
        }
    }
    chips.push(chip);
}

fn chip(fields: &mut Fields, expected: &str) -> Option<()> {
    parsed(fields, "chip", &format!("\"{expected}\""), |text| {
        (text == expected).then_some(())
    })
}

/// A required string with a fixed format.
fn parsed<T>(
    fields: &mut Fields,
    key: &str,
    expected: &str,
    parse: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    let value = fields.required(key);
    let text = fields.string(key, value)?;
    let result = parse(text.get_ref());
    if result.is_none() {
        fields.error(text.span(), format!("`{key}` must be {expected}"));
    }
    result
}

/// Plain decimal digits: `u8::from_str` alone would accept a leading `+`.
fn digits(text: &str) -> Option<u8> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())?
}

/// The default applies to an absent key, not to a wrong one.
fn or_default<T>(present: bool, value: Option<T>, default: T) -> Option<T> {
    if present { value } else { Some(default) }
}
