//! `hardware.toml`: inputs, outputs and the panic switch.

use std::collections::BTreeMap;
use std::ops::Range;

use serde::Deserialize;
use toml::Spanned;

use super::controllers::default_reads;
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
        /// Read as a selector instead of a number.
        selector: bool,
        /// Sends a CC only once it has reached the current value.
        pickup: bool,
    },
    /// One kind of message of a MIDI input, used as a control.
    Control {
        /// Name of a MIDI input.
        source: String,
        channel: u8,
        message: ControlMessage,
        reads: Reads,
        /// The same as for a potentiometer.
        pickup: bool,
        /// Only for an encoder that sends its movements.
        relative: Option<Relative>,
    },
    Switch {
        chip: SwitchChip,
        pin: SwitchPin,
        debounce_ms: u16,
    },
}

/// How an encoder without a position sends its movements in a CC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relative {
    coding: Coding,
    /// It turns the other way.
    reversed: bool,
    /// How many clicks go from one end to the other. 1 for a selector, which
    /// moves by one position.
    pub steps: u16,
}

/// The ways to write a number of clicks and their direction in 7 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Coding {
    /// 1 is one click up, 127 one click down.
    TwosComplement,
    /// 65 is one click up, 63 one click down.
    Offset,
    /// 1 is one click up, 65 one click down.
    Sign,
}

impl Coding {
    fn clicks(self, value: u8) -> i16 {
        let value = i16::from(value);
        match self {
            Self::TwosComplement if value >= 64 => value - 128,
            Self::TwosComplement => value,
            Self::Offset => value - 64,
            Self::Sign if value >= 64 => 64 - value,
            Self::Sign => value,
        }
    }
}

impl Relative {
    /// From the values received for one click to the right and one to the left.
    fn new(right: u8, left: u8, steps: u16) -> Option<Self> {
        let codings = [Coding::TwosComplement, Coding::Offset, Coding::Sign];
        codings.into_iter().find_map(|coding| {
            let reversed = match (coding.clicks(right), coding.clicks(left)) {
                (1, -1) => false,
                (-1, 1) => true,
                _ => return None,
            };
            Some(Self {
                coding,
                reversed,
                steps,
            })
        })
    }

    /// The clicks in a value of the CC, positive to the right.
    #[must_use]
    pub fn clicks(self, value: u8) -> i16 {
        let clicks = self.coding.clicks(value);
        if self.reversed { -clicks } else { clicks }
    }
}

/// The messages that can be a control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlMessage {
    /// With its number.
    Cc(u8),
    PitchBend,
    /// The pressure of the channel, not of each key.
    Aftertouch,
    Program,
    /// One key or pad.
    Note {
        note: u8,
        /// Read as a number, its release gives 0 instead of nothing.
        release_to_zero: bool,
    },
}

impl ControlMessage {
    /// What `as` accepts.
    pub(super) const fn allowed(self) -> &'static [Reads] {
        match self {
            Self::Cc(_) => &[
                Reads::Unipolar,
                Reads::Bipolar,
                Reads::OnOff,
                Reads::Selector,
            ],
            // At rest in the middle, so it is neither on nor off.
            Self::PitchBend => &[Reads::Bipolar, Reads::Unipolar, Reads::Selector],
            // It has no centre.
            Self::Aftertouch => &[Reads::Unipolar, Reads::OnOff, Reads::Selector],
            // The number of something, not an amount.
            Self::Program => &[Reads::Selector],
            // The number is its velocity.
            Self::Note { .. } => &[Reads::OnOff, Reads::Unipolar],
        }
    }
}

/// What `as` accepts for an encoder.
pub(super) const ENCODER: &[Reads] = &[Reads::Unipolar, Reads::Bipolar, Reads::Selector];

/// What the value of a control message means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reads {
    Unipolar,
    Bipolar,
    OnOff,
    Selector,
}

impl Reads {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Unipolar => "unipolar",
            Self::Bipolar => "bipolar",
            Self::OnOff => "on_off",
            Self::Selector => "selector",
        }
    }

    const fn produces(self) -> TypeSet {
        match self {
            Self::Unipolar => TypeSet::of(&[ValueType::Unipolar]),
            Self::Bipolar => TypeSet::of(&[ValueType::Bipolar]),
            Self::OnOff => TypeSet::of(&[ValueType::OnOff]),
            Self::Selector => TypeSet::of(&[ValueType::Selector]),
        }
    }
}

impl Input {
    /// The types of value this input produces.
    #[must_use]
    pub const fn produces(&self) -> TypeSet {
        match self {
            Self::Midi { .. } => TypeSet::MIDI,
            Self::Adc {
                selector: false, ..
            } => Reads::Unipolar.produces(),
            Self::Adc { selector: true, .. } => Reads::Selector.produces(),
            Self::Control { reads, .. } => reads.produces(),
            Self::Switch { .. } => Reads::OnOff.produces(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    Midi {
        /// Case-insensitive part of the ALSA port name.
        device: String,
        usb: UsbKeys,
    },
    /// A DIN socket wired to a serial port of the Pi.
    Din {
        /// Such as `ttyAMA0`.
        port: String,
    },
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
    /// The inputs with `pickup`, and the line of each.
    pub pickups: Vec<(String, usize)>,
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
    let mut sources = Vec::new();
    let mut pickups = Vec::new();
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
        let pickup = fields.span_of("pickup");
        let input = input(fields, &mut chips, &mut sources);
        if let Some(Input::Adc { pickup: true, .. } | Input::Control { pickup: true, .. }) = &input
            && let Some(span) = pickup
        {
            pickups.push((name.get_ref().clone(), super::line_of(text, span.start)));
        }
        inputs.insert(name.into_inner(), input);
    }
    // Once every input is known, since a source may come later in the file.
    for (owner, source) in sources {
        let reason = match inputs.get(source.get_ref()) {
            Some(Some(Input::Midi { .. }) | None) => continue,
            Some(Some(_)) => "is not a MIDI input",
            None => "is not an input",
        };
        let reason = format!("{owner}: `source`: `{}` {reason}", source.get_ref());
        problems.add(source.span(), reason);
    }

    let mut outputs = BTreeMap::new();
    let mut serial_ports = Vec::new();
    let mut raw_outputs: Vec<_> = raw.outputs.into_iter().collect();
    raw_outputs.sort_by_key(|(name, _)| name.span().start);
    for (name, table) in raw_outputs {
        let fields = Fields::new(
            table,
            name.span(),
            format!("output `{}`", name.get_ref()),
            problems,
        );
        outputs.insert(name.into_inner(), output(fields, &mut serial_ports));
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
        pickups,
    })
}

/// `sources` receives what a control message names, with the owner of that name.
fn input(
    mut fields: Fields,
    chips: &mut Vec<SwitchChip>,
    sources: &mut Vec<(String, Spanned<String>)>,
) -> Option<Input> {
    let value = fields.required("type");
    let kind = fields.string("type", value)?;
    let input = match kind.get_ref().as_str() {
        "midi" => port(&mut fields).map(|(device, usb)| Input::Midi { device, usb }),
        "adc" => adc(&mut fields),
        "switch" => switch(&mut fields, chips),
        "cc" => cc(&mut fields, sources),
        "note" => note(&mut fields, sources),
        "pitchbend" => message(
            &mut fields,
            sources,
            ControlMessage::PitchBend,
            Reads::Bipolar,
        ),
        "aftertouch" => message(
            &mut fields,
            sources,
            ControlMessage::Aftertouch,
            Reads::Unipolar,
        ),
        "program" => message(
            &mut fields,
            sources,
            ControlMessage::Program,
            Reads::Selector,
        ),
        other => {
            let reason = format!(
                "unknown type `{other}` (expected midi, adc, switch, cc, note, pitchbend, aftertouch or program)"
            );
            fields.error(kind.span(), reason);
            return None;
        }
    };
    fields.finish();
    input
}

/// `serial_ports` holds those already used.
fn output(mut fields: Fields, serial_ports: &mut Vec<String>) -> Option<Output> {
    let value = fields.required("type");
    let kind = fields.string("type", value)?;
    let output = match kind.get_ref().as_str() {
        "midi" => port(&mut fields).map(|(device, usb)| Output::Midi { device, usb }),
        "midi_din" => din(&mut fields, kind.span(), serial_ports),
        other => {
            let reason = format!("unknown type `{other}` (expected midi or midi_din)");
            fields.error(kind.span(), reason);
            return None;
        }
    };
    fields.finish();
    output
}

fn din(fields: &mut Fields, kind: Range<usize>, serial_ports: &mut Vec<String>) -> Option<Output> {
    let span = fields.span_of("port").unwrap_or(kind);
    let port = optional(fields, "port", "like \"ttyAMA0\"", |text| {
        let name = text.strip_prefix("tty")?;
        let valid = name.bytes().all(|b| b.is_ascii_alphanumeric())
            && name.ends_with(|c: char| c.is_ascii_digit());
        valid.then(|| text.to_owned())
    })?;
    let port = port.unwrap_or_else(|| "ttyAMA0".into());
    if serial_ports.contains(&port) {
        let reason = format!("port `{port}` is already used by another output");
        fields.error(span, reason);
        return None;
    }
    serial_ports.push(port.clone());
    Some(Output::Din { port })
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
    let reads = reads(fields, &[Reads::Unipolar, Reads::Selector])
        .map(|reads| reads.unwrap_or(Reads::Unipolar));
    let pickup = pickup(fields, reads);
    chip?;
    Some(Input::Adc {
        bus: bus?,
        channel: channel?,
        deadband: or_default(has_deadband, deadband, 4)?,
        selector: reads? == Reads::Selector,
        pickup: pickup?,
    })
}

/// `source` and `channel`, common to all the control messages.
fn origin(
    fields: &mut Fields,
    sources: &mut Vec<(String, Spanned<String>)>,
) -> (Option<String>, Option<u8>) {
    let source = fields.required("source");
    let source = fields.string("source", source);
    if let Some(source) = &source {
        sources.push((fields.owner().into(), source.clone()));
    }
    let channel = fields.required("channel");
    let channel = fields.integer("channel", channel, 1..=16);
    (source.map(Spanned::into_inner), channel)
}

fn message(
    fields: &mut Fields,
    sources: &mut Vec<(String, Spanned<String>)>,
    message: ControlMessage,
    default: Reads,
) -> Option<Input> {
    let (source, channel) = origin(fields, sources);
    let reads = reads(fields, message.allowed())?.unwrap_or(default);
    Some(Input::Control {
        source: source?,
        channel: channel?,
        message,
        reads,
        pickup: false,
        relative: None,
    })
}

fn cc(fields: &mut Fields, sources: &mut Vec<(String, Spanned<String>)>) -> Option<Input> {
    let (source, channel) = origin(fields, sources);
    let number = fields.required("cc");
    let number_span = number.as_ref().map(Spanned::span);
    let pickup_span = fields.span_of("pickup");
    let number = fields.integer("cc", number, 0..=127);
    let message = ControlMessage::Cc(number.unwrap_or(0));
    let reads = reads(fields, message.allowed())?;
    let reads = match reads {
        Some(reads) => reads,
        None => match default_reads(number?) {
            Ok(reads) => reads,
            Err(name) => {
                let reason = format!(
                    "CC {} ({name}) is not the position of a control: say how to read it with `as`",
                    number?
                );
                fields.error(number_span?, reason);
                return None;
            }
        },
    };
    let relative = relative(fields, reads);
    let pickup = pickup(fields, Some(reads));
    if let (Some(Some(_)), Some(true)) = (relative, pickup) {
        let reason = "`pickup` is not for an encoder: it has no position to reach a value with";
        fields.error(pickup_span?, reason);
        return None;
    }
    number?;
    Some(Input::Control {
        source: source?,
        channel: channel?,
        message,
        reads,
        pickup: pickup?,
        relative: relative?,
    })
}

fn note(fields: &mut Fields, sources: &mut Vec<(String, Spanned<String>)>) -> Option<Input> {
    let (source, channel) = origin(fields, sources);
    let note = fields.required("note");
    let note = fields.integer("note", note, 0..=127);
    let mut message = ControlMessage::Note {
        note: note.unwrap_or(0),
        release_to_zero: false,
    };
    let release = fields.optional("release");
    let reads = reads(fields, message.allowed())?.unwrap_or(Reads::OnOff);
    if let Some(release) = release {
        let text = fields.string("release", Some(release))?;
        let zero = match text.get_ref().as_str() {
            "keep" => false,
            "zero" => true,
            _ => {
                fields.error(text.span(), "`release` must be keep or zero");
                return None;
            }
        };
        if reads != Reads::Unipolar {
            fields.error(text.span(), "`release` needs `as = \"unipolar\"`");
            return None;
        }
        message = ControlMessage::Note {
            note: note?,
            release_to_zero: zero,
        };
    }
    note?;
    Some(Input::Control {
        source: source?,
        channel: channel?,
        message,
        reads,
        pickup: false,
        relative: None,
    })
}

/// The keys `right`, `left` and `steps` of an encoder. The outer `None` means
/// that one is wrong.
fn relative(fields: &mut Fields, reads: Reads) -> Option<Option<Relative>> {
    let span = fields.span_of("right").or(fields.span_of("left"));
    let Some(span) = span else {
        // `steps` alone is then reported as unknown.
        return Some(None);
    };
    let right = fields.required("right");
    let right = fields.integer("right", right, 0..=127);
    let left = fields.required("left");
    let left = fields.integer("left", left, 0..=127);
    let steps_span = fields.span_of("steps");
    let steps = fields.optional("steps");
    let steps = fields.integer("steps", steps, 1..=1000);
    if !ENCODER.contains(&reads) {
        let reason = format!(
            "an encoder cannot be {}: add `as`, which must be {}",
            reads.name(),
            names(ENCODER)
        );
        fields.error(span, reason);
        return None;
    }
    let steps = match (reads, steps_span) {
        (Reads::Selector, Some(span)) => {
            fields.error(
                span,
                "`steps` is not for a selector: one click is one position",
            );
            return None;
        }
        (Reads::Selector, None) => 1,
        (_, steps_span) => or_default(steps_span.is_some(), steps, 64)?,
    };
    let relative = Relative::new(right?, left?, steps);
    if relative.is_none() {
        let reason = "`right` and `left` must be 1 and 127, 65 and 63, or 1 and 65, in either order: turn by one click at a time to see them";
        fields.error(span, reason);
    }
    relative.map(Some)
}

/// The optional key `pickup`, for an input read as `reads`.
fn pickup(fields: &mut Fields, reads: Option<Reads>) -> Option<bool> {
    let Some(value) = fields.optional("pickup") else {
        return Some(false);
    };
    let Some(pickup) = value.get_ref().as_bool() else {
        fields.error(value.span(), "`pickup` must be true or false");
        return None;
    };
    if pickup && matches!(reads?, Reads::OnOff | Reads::Selector) {
        let reason = format!(
            "`pickup` is for unipolar and bipolar controls, but this one is {}",
            reads?.name()
        );
        fields.error(value.span(), reason);
        return None;
    }
    Some(pickup)
}

fn names(allowed: &[Reads]) -> String {
    let names: Vec<_> = allowed.iter().map(|reads| reads.name()).collect();
    names.join(" or ")
}

/// The optional key `as`. The outer `None` means it is wrong.
fn reads(fields: &mut Fields, allowed: &[Reads]) -> Option<Option<Reads>> {
    let Some(value) = fields.optional("as") else {
        return Some(None);
    };
    let text = fields.string("as", Some(value))?;
    let found = allowed
        .iter()
        .copied()
        .find(|reads| reads.name() == text.get_ref());
    if found.is_none() {
        fields.error(text.span(), format!("`as` must be {}", names(allowed)));
    }
    found.map(Some)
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
    span: Range<usize>,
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
