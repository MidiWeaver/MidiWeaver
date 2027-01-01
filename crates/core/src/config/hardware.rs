//! `hardware.toml`: inputs, outputs, and the switches of panic and of the stage.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;

use serde::Deserialize;
use toml::{Spanned, Value};

use super::controllers::default_reads;
use super::fields::{Fields, Problems, RawTable, table, take};
use super::node::{self, Node};
use crate::midi::Message;
use crate::value::{TypeSet, ValueType};

/// That of a DIN socket, unless `port` gives another one.
pub const SERIAL_PORT: &str = "ttyAMA0";

#[derive(Clone, Debug, PartialEq)]
pub struct Hardware {
    pub inputs: BTreeMap<String, Input>,
    /// The nodes that change what a control gives, for those that have some.
    pub through: BTreeMap<String, Vec<Node>>,
    pub outputs: BTreeMap<String, Output>,
    /// Name of the switch that triggers panic.
    pub panic: Option<String>,
    /// Name of the switch that locks the web interface, on stage.
    pub live: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Midi {
        /// Case-insensitive part of the ALSA port name.
        device: String,
        usb: UsbKeys,
    },
    /// A DIN socket wired to a serial port of the Pi.
    Din {
        /// Such as `ttyAMA0`. An output can use the same one.
        port: String,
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
        /// The same as for a control message.
        toggle: bool,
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
        /// On/off once it has gone through its nodes, each press changes the
        /// state, and releases do nothing.
        toggle: bool,
        /// Its message is not among those of `source`.
        exclusive: bool,
    },
    Switch {
        pins: Pins<1>,
        debounce_ms: u16,
        /// The same as for a control message.
        toggle: bool,
    },
    /// An encoder wired to the Pi.
    Encoder {
        /// The one that closes first when it turns to the right, then the
        /// other.
        pins: Pins<2>,
        /// How many clicks there are while both contacts close and open once.
        clicks_per_pulse: u8,
        reads: Reads,
        /// As for [`Relative::steps`].
        steps: u16,
    },
}

/// Where the contacts of a switch or an encoder are wired. They connect to
/// ground when they close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pins<const N: usize> {
    /// Directly to these GPIOs of the Pi.
    Pi([u8; N]),
    Expander(Expander, [ExpanderPin; N]),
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

    /// The values that one click the other way can give, if `click` is what one
    /// click gives. None if it cannot be that of an encoder.
    pub fn opposites(click: u8) -> impl Iterator<Item = u8> {
        (0..=127).filter(move |other| Self::new(click, *other, 1).is_some())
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
    /// The control that a message can come from, and its channel. `None` for the
    /// release of a key: it comes after a press.
    #[must_use]
    pub const fn of(message: &Message) -> Option<(u8, Self)> {
        Some(match *message {
            Message::ControlChange {
                channel, number, ..
            } => (channel, Self::Cc(number)),
            Message::NoteOn {
                channel,
                note,
                velocity: 1..,
            } => (
                channel,
                Self::Note {
                    note,
                    release_to_zero: false,
                },
            ),
            Message::PitchBend { channel, .. } => (channel, Self::PitchBend),
            Message::ChannelPressure { channel, .. } => (channel, Self::Aftertouch),
            Message::ProgramChange { channel, .. } => (channel, Self::Program),
            _ => return None,
        })
    }

    /// Whether it can be named without saying how it is read. A few CCs are
    /// commands: they are not the position of a control.
    #[must_use]
    pub const fn is_usual(self) -> bool {
        match self {
            Self::Cc(cc) => default_reads(cc).is_ok(),
            _ => true,
        }
    }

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

    /// Whether `message` comes from this control, whatever its channel. The
    /// pressure of a key belongs to the key.
    pub(crate) fn includes(self, message: &Message) -> bool {
        match (self, message) {
            (Self::Cc(own), Message::ControlChange { number, .. }) => own == *number,
            (Self::PitchBend, Message::PitchBend { .. })
            | (Self::Aftertouch, Message::ChannelPressure { .. })
            | (Self::Program, Message::ProgramChange { .. }) => true,
            (
                Self::Note { note: own, .. },
                Message::NoteOn { note, .. }
                | Message::NoteOff { note, .. }
                | Message::PolyPressure { note, .. },
            ) => own == *note,
            _ => false,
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
    const ALL: [Self; 4] = [Self::Unipolar, Self::Bipolar, Self::OnOff, Self::Selector];

    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Unipolar => "unipolar",
            Self::Bipolar => "bipolar",
            Self::OnOff => "on_off",
            Self::Selector => "selector",
        }
    }

    /// `None` if this is not a single one.
    fn of(types: TypeSet) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|reads| reads.produces() == types)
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
    /// The types of value this input produces, before its nodes.
    #[must_use]
    pub const fn produces(&self) -> TypeSet {
        match self {
            Self::Midi { .. } | Self::Din { .. } => TypeSet::MIDI,
            Self::Adc {
                selector: false, ..
            } => Reads::Unipolar.produces(),
            Self::Adc { selector: true, .. } => Reads::Selector.produces(),
            Self::Control { reads, .. } | Self::Encoder { reads, .. } => reads.produces(),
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

impl UsbKeys {
    /// From the keys of `hardware.toml`, where the id can be in capitals.
    #[must_use]
    pub fn new(id: Option<String>, serial: Option<String>, path: Option<String>) -> Self {
        let id = id.map(|id| id.to_ascii_lowercase());
        Self { id, serial, path }
    }
}

/// `spi0.1` is bus 0, chip select 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpiBus {
    pub bus: u8,
    pub chip_select: u8,
}

/// An MCP23017.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expander {
    /// 1 for `i2c-1`.
    pub i2c_bus: u8,
    pub address: u8,
    /// Pi GPIO connected to INTA.
    pub interrupt: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExpanderPin {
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
    live: Option<Spanned<String>>,
    /// For the web interface: the engine only checks its type.
    #[serde(default, rename = "locked")]
    _locked: bool,
    #[serde(default)]
    inputs: BTreeMap<Spanned<String>, RawTable>,
    #[serde(default)]
    outputs: BTreeMap<Spanned<String>, RawTable>,
}

/// Names whose definition is wrong are `None`, so that routes using them are
/// not reported a second time as unknown.
pub(super) struct Names {
    pub inputs: BTreeMap<String, Option<Input>>,
    pub through: BTreeMap<String, Vec<Node>>,
    pub outputs: BTreeMap<String, Option<Output>>,
    panic: Option<String>,
    live: Option<String>,
    /// The inputs with `pickup`, and the line of each.
    pub pickups: Vec<(String, usize)>,
}

impl Names {
    /// `None` if any definition is wrong.
    pub fn complete(self) -> Option<Hardware> {
        Some(Hardware {
            inputs: all_valid(self.inputs)?,
            through: self.through,
            outputs: all_valid(self.outputs)?,
            panic: self.panic,
            live: self.live,
        })
    }
}

fn all_valid<T>(map: BTreeMap<String, Option<T>>) -> Option<BTreeMap<String, T>> {
    map.into_iter().map(|(k, v)| Some((k, v?))).collect()
}

pub(super) fn parse(text: &str, problems: &mut Problems) -> Option<Names> {
    let raw: RawHardware = super::deserialize(text, problems)?;

    let mut inputs = BTreeMap::new();
    let mut chains = BTreeMap::new();
    let mut wires = Wires::default();
    let mut sources = Vec::new();
    let mut pickups = Vec::new();
    // File order, so that the second of two conflicting definitions is reported.
    let mut raw_inputs: Vec<_> = raw.inputs.into_iter().collect();
    raw_inputs.sort_by_key(|(name, _)| name.span().start);
    for (name, mut table) in raw_inputs {
        let icon = take(&mut table, "icon");
        let fields = Fields::new(
            table,
            name.span(),
            format!("input `{}`", name.get_ref()),
            problems,
        );
        let pickup = fields.span_of("pickup");
        let mut chain = Chain::default();
        let input = input(fields, &mut chain, &mut wires, &mut sources);
        if !chain.nodes.is_empty() {
            chains.insert(name.get_ref().clone(), chain.nodes);
        }
        if let Some(Input::Adc { pickup: true, .. } | Input::Control { pickup: true, .. }) = &input
            && let Some(span) = pickup
        {
            pickups.push((name.get_ref().clone(), super::line_of(text, span.start)));
        }
        if let (Some(icon), Some(input)) = (icon, &input) {
            let icons = match input {
                Input::Midi { .. } | Input::Din { .. } => DEVICE_ICONS,
                _ => CONTROL_ICONS,
            };
            check_icon(
                &format!("input `{}`", name.get_ref()),
                &icon,
                icons,
                problems,
            );
        }
        inputs.insert(name.into_inner(), input);
    }
    // Once every input is known, since a source may come later in the file.
    for (owner, source) in sources {
        let reason = match inputs.get(source.get_ref()) {
            Some(Some(Input::Midi { .. } | Input::Din { .. }) | None) => continue,
            Some(Some(_)) => "is not a MIDI input",
            None => "is not an input",
        };
        let reason = format!("{owner}: `source`: `{}` {reason}", source.get_ref());
        problems.add(source.span(), reason);
    }

    let mut outputs = BTreeMap::new();
    let mut raw_outputs: Vec<_> = raw.outputs.into_iter().collect();
    raw_outputs.sort_by_key(|(name, _)| name.span().start);
    for (name, mut table) in raw_outputs {
        let owner = format!("output `{}`", name.get_ref());
        if let Some(icon) = take(&mut table, "icon") {
            check_icon(&owner, &icon, DEVICE_ICONS, problems);
        }
        let fields = Fields::new(table, name.span(), owner, problems);
        outputs.insert(name.into_inner(), output(fields, &mut wires));
    }
    wires.check(problems);

    for (key, name) in [("panic", &raw.panic), ("live", &raw.live)] {
        let Some(name) = name else { continue };
        match inputs.get(name.get_ref()) {
            Some(Some(Input::Switch { .. })) => {
                let reads = Some(Reads::OnOff);
                let result = chains.get(name.get_ref()).map_or(reads, |nodes| {
                    Reads::of(result(nodes, Reads::OnOff.produces()).0)
                });
                if result != reads {
                    let reason = format!(
                        "{key}: input `{}` must be on_off once it has gone through its nodes",
                        name.get_ref()
                    );
                    problems.add(name.span(), reason);
                }
            }
            Some(None) => {}
            Some(Some(_)) => problems.add(
                name.span(),
                format!("{key}: input `{}` is not a switch", name.get_ref()),
            ),
            None => problems.add(
                name.span(),
                format!("{key}: unknown input `{}`", name.get_ref()),
            ),
        }
    }

    Some(Names {
        inputs,
        through: chains,
        outputs,
        panic: raw.panic.map(Spanned::into_inner),
        live: raw.live.map(Spanned::into_inner),
        pickups,
    })
}

/// The pictures of a device in the web interface.
const DEVICE_ICONS: &[&str] = &[
    "usb",
    "midi",
    "keyboard",
    "controller",
    "synth",
    "drums",
    "computer",
];

/// The pictures of a control in the web interface.
const CONTROL_ICONS: &[&str] = &[
    "knob",
    "center_knob",
    "button",
    "selector",
    "pad",
    "wheel",
    "encoder",
    "switch",
    "pedal",
];

/// An unknown icon is only a warning: a picture must not prevent playing.
fn check_icon(owner: &str, icon: &Spanned<Value>, icons: &[&str], problems: &mut Problems) {
    match icon.get_ref().as_str() {
        Some(name) if icons.contains(&name) => {}
        Some(name) => {
            let expected = icons.join(", ");
            let reason = format!("{owner}: unknown icon `{name}` (expected {expected})");
            problems.warn(icon.span(), reason);
        }
        None => problems.add(icon.span(), format!("{owner}: `icon` must be a string")),
    }
}

/// The key `through` of a control.
#[derive(Default)]
struct Chain {
    nodes: Vec<Node>,
    /// Where it is, and the name of each node, until [`Self::check`].
    unchecked: Option<(Range<usize>, Vec<String>)>,
}

/// The nodes that can change what a control gives. The others need several
/// inputs, or make messages.
const CONTROL_NODES: [&str; 15] = [
    "range",
    "curve",
    "abs",
    "invert",
    "map",
    "zones",
    "steps",
    "sum",
    "diff",
    "avg",
    "mul",
    "min",
    "max",
    "to_on_off",
    "to_selector",
];

impl Chain {
    /// Reads the nodes, without knowing what they receive. `None` if one is
    /// wrong.
    fn parse(fields: &mut Fields) -> Option<Self> {
        let Some(value) = fields.optional("through") else {
            return Some(Self::default());
        };
        let span = value.span();
        let Some(items) = value.get_ref().as_array() else {
            fields.error(span, "`through` must be a list of nodes");
            return None;
        };
        let owner = fields.owner().to_owned();
        let mut chain = Self::default();
        let mut names = Vec::new();
        for item in items {
            let Value::Table(_) = item else {
                fields.error(span, "`through` must be a list of nodes");
                return None;
            };
            let raw = table(
                Spanned::new(span.clone(), item.clone()),
                &owner,
                fields.problems(),
            )?;
            if let Some(name) = item.get("node").and_then(Value::as_str)
                && !CONTROL_NODES.contains(&name)
            {
                let reason = format!(
                    "node `{name}` cannot be used here (expected {}): put it in a patch",
                    CONTROL_NODES.join(", ")
                );
                fields.error(span, reason);
                return None;
            }
            let (name, node) = node::parse(Spanned::new(span.clone(), raw), fields.problems())?;
            if let Some(other) = node.with().next() {
                let reason = format!(
                    "node `{name}`: `with` can only have numbers here, not `{other}`: use a patch to combine controls"
                );
                fields.error(span, reason);
                return None;
            }
            // What reads the control may have been moved by something else.
            if node.counts() {
                let reason =
                    format!("node `{name}`: `mode` cannot be next here: put the node in a patch");
                fields.error(span, reason);
                return None;
            }
            chain.nodes.push(node);
            names.push(name);
        }
        chain.unchecked = Some((span, names));
        Some(chain)
    }

    /// Checks that each node can receive what the one before gives, when the
    /// control is read as `reads`. Returns what comes out.
    fn check(&mut self, fields: &mut Fields, reads: Reads) -> Option<Reads> {
        let Some((span, names)) = self.unchecked.take() else {
            return Some(reads);
        };
        let mut types = reads.produces();
        let mut positions = None;
        for (node, name) in self.nodes.iter_mut().zip(names) {
            if let Some(key) = node.large() {
                let reason = format!(
                    "node `{name}`: `{key}` has a number beyond 10: the usual values go up to 1, not 127"
                );
                fields.warn(span.clone(), &reason);
            }
            // Only the type of the value counts: there are no other inputs.
            let connected = node.connect(types, |_| Err(String::new()));
            let checked = if types.intersection(node.accepts()).is_empty() {
                Err(format!(
                    "node `{name}` expects {} but receives {types}",
                    node.accepts()
                ))
            } else {
                connected
                    .and_then(|()| node.check(types))
                    .and_then(|()| node.check_positions(positions))
                    .map_err(|reason| format!("node `{name}`: {reason}"))
            };
            if let Err(reason) = checked {
                fields.error(span, reason);
                return None;
            }
            positions = node.take_positions(positions);
            types = node.output(types);
        }
        Reads::of(types)
    }
}

/// What nodes give when they receive `types`: the types, and the highest position
/// if they choose it.
pub(super) fn result(nodes: &[Node], types: TypeSet) -> (TypeSet, Option<u8>) {
    let mut positions = None;
    let types = nodes.iter().fold(types, |types, node| {
        positions = node.clone().take_positions(positions);
        node.output(types)
    });
    (types, positions.map(|count: u8| count - 1))
}

/// `sources` receives what a control message names, with the owner of that name.
fn input(
    mut fields: Fields,
    chain: &mut Chain,
    wires: &mut Wires,
    sources: &mut Vec<(String, Spanned<String>)>,
) -> Option<Input> {
    let value = fields.required("type");
    let kind = fields.string("type", value)?;
    let span = fields.span_of("through");
    let parsed = Chain::parse(&mut fields);
    let wrong = parsed.is_none();
    *chain = parsed.unwrap_or_default();
    let input = match kind.get_ref().as_str() {
        "midi" => port(&mut fields).map(|(device, usb)| Input::Midi { device, usb }),
        "midi_din" => din(&mut fields, kind.span(), "input", wires).map(|port| Input::Din { port }),
        "adc" => adc(&mut fields, chain, wires),
        "switch" => switch(&mut fields, chain, wires),
        "encoder" => encoder(&mut fields, chain, wires),
        "cc" => cc(&mut fields, chain, sources),
        "note" => note(&mut fields, chain, sources),
        "pitchbend" => message(
            &mut fields,
            chain,
            sources,
            ControlMessage::PitchBend,
            Reads::Bipolar,
        ),
        "aftertouch" => message(
            &mut fields,
            chain,
            sources,
            ControlMessage::Aftertouch,
            Reads::Unipolar,
        ),
        "program" => message(
            &mut fields,
            chain,
            sources,
            ControlMessage::Program,
            Reads::Selector,
        ),
        other => {
            let reason = format!(
                "unknown type `{other}` (expected midi, midi_din, adc, switch, encoder, cc, note, pitchbend, aftertouch or program)"
            );
            fields.error(kind.span(), reason);
            return None;
        }
    };
    if let (Some(Input::Midi { .. } | Input::Din { .. }), Some(span)) = (&input, span) {
        let reason = "`through` is for a control: to change the messages of a device, use a patch";
        fields.error(span, reason);
        fields.finish();
        return None;
    }
    fields.finish();
    input.filter(|_| !wrong)
}

fn output(mut fields: Fields, wires: &mut Wires) -> Option<Output> {
    let value = fields.required("type");
    let kind = fields.string("type", value)?;
    let output = match kind.get_ref().as_str() {
        "midi" => port(&mut fields).map(|(device, usb)| Output::Midi { device, usb }),
        "midi_din" => {
            din(&mut fields, kind.span(), "output", wires).map(|port| Output::Din { port })
        }
        other => {
            let reason = format!("unknown type `{other}` (expected midi or midi_din)");
            fields.error(kind.span(), reason);
            return None;
        }
    };
    fields.finish();
    output
}

/// The serial port of a DIN input or output, which is its `direction`.
fn din(
    fields: &mut Fields,
    kind: Range<usize>,
    direction: &'static str,
    wires: &mut Wires,
) -> Option<String> {
    let span = fields.span_of("port").unwrap_or(kind);
    let port = optional(fields, "port", "like \"ttyAMA0\"", |text| {
        let name = text.strip_prefix("tty")?;
        let valid = name.bytes().all(|b| b.is_ascii_alphanumeric())
            && name.ends_with(|c: char| c.is_ascii_digit());
        valid.then(|| text.to_owned())
    })?;
    let port = port.unwrap_or_else(|| SERIAL_PORT.into());
    if HEADER_PORTS.contains(&port.as_str()) {
        wires.buses.push((vec![14, 15], "the serial port"));
    }
    let used = (direction, port.clone());
    if wires.serial_ports.contains(&used) {
        let reason = format!("port `{port}` is already used by another {direction}");
        fields.error(span, reason);
        return None;
    }
    wires.serial_ports.push(used);
    Some(port)
}

/// `device` and the optional USB keys.
fn port(fields: &mut Fields) -> Option<(String, UsbKeys)> {
    let value = fields.required("device");
    let device = fields.string("device", value).map(Spanned::into_inner);
    let id = optional(fields, "usb_id", "like \"1c75:0288\"", |text| {
        let (vendor, product) = text.split_once(':')?;
        let hex = |part: &str| part.len() == 4 && part.bytes().all(|b| b.is_ascii_hexdigit());
        (hex(vendor) && hex(product)).then(|| text.to_owned())
    });
    let serial = optional(fields, "usb_serial", "a serial number", |text| {
        Some(text.to_owned())
    });
    let path = optional(fields, "usb_path", "like \"1-1.3\"", |text| {
        let (bus, ports) = text.split_once('-')?;
        let number = |part: &str| digits(part).is_some();
        (number(bus) && ports.split('.').all(number)).then(|| text.to_owned())
    });
    let usb = UsbKeys::new(id?, serial?, path?);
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

fn adc(fields: &mut Fields, chain: &mut Chain, wires: &mut Wires) -> Option<Input> {
    let chip = chip(fields, "mcp3008");
    let bus = parsed(fields, "bus", "like \"spi0.0\"", |text| {
        let (bus, chip_select) = text.strip_prefix("spi")?.split_once('.')?;
        Some(SpiBus {
            bus: digits(bus)?,
            chip_select: digits(chip_select)?,
        })
    });
    if let Some(bus) = bus {
        wires.buses.push((spi_pins(bus), "the SPI bus"));
    }
    let channel = fields.required("channel");
    let channel = fields.integer("channel", channel, 0..=7);
    let deadband = fields.optional("deadband");
    let has_deadband = deadband.is_some();
    let deadband = fields.integer("deadband", deadband, 0..=1023);
    let reads = reads(fields, &[Reads::Unipolar, Reads::Selector])
        .map(|reads| reads.unwrap_or(Reads::Unipolar));
    let result = reads.and_then(|reads| chain.check(fields, reads));
    let toggle = late_toggle(fields, result);
    let pickup = pickup(fields, reads.zip(result));
    chip?;
    Some(Input::Adc {
        bus: bus?,
        channel: channel?,
        deadband: or_default(has_deadband, deadband, 4)?,
        selector: reads? == Reads::Selector,
        pickup: pickup?,
        toggle: toggle?,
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
    chain: &mut Chain,
    sources: &mut Vec<(String, Spanned<String>)>,
    message: ControlMessage,
    default: Reads,
) -> Option<Input> {
    let (source, channel) = origin(fields, sources);
    let exclusive = exclusive(fields);
    let reads = reads(fields, message.allowed())?.unwrap_or(default);
    let result = chain.check(fields, reads);
    let toggle = late_toggle(fields, result);
    result?;
    Some(Input::Control {
        source: source?,
        channel: channel?,
        message,
        reads,
        pickup: false,
        relative: None,
        toggle: toggle?,
        exclusive: exclusive?,
    })
}

fn cc(
    fields: &mut Fields,
    chain: &mut Chain,
    sources: &mut Vec<(String, Spanned<String>)>,
) -> Option<Input> {
    let (source, channel) = origin(fields, sources);
    let exclusive = exclusive(fields);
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
    let result = chain.check(fields, reads);
    let toggle = match (relative, result) {
        // It has no presses.
        (Some(Some(_)), Some(Reads::OnOff)) => Some(false),
        _ => toggle(fields, result),
    };
    let pickup = pickup(fields, Some(reads).zip(result));
    if let (Some(Some(_)), Some(true)) = (relative, pickup) {
        let reason = "`pickup` is not for an encoder: it has no position to reach a value with";
        fields.error(pickup_span?, reason);
        return None;
    }
    number?;
    result?;
    Some(Input::Control {
        source: source?,
        channel: channel?,
        message,
        reads,
        pickup: pickup?,
        relative: relative?,
        toggle: toggle?,
        exclusive: exclusive?,
    })
}

fn note(
    fields: &mut Fields,
    chain: &mut Chain,
    sources: &mut Vec<(String, Spanned<String>)>,
) -> Option<Input> {
    let (source, channel) = origin(fields, sources);
    let exclusive = exclusive(fields);
    let note = fields.required("note");
    let note = fields.integer("note", note, 0..=127);
    let mut message = ControlMessage::Note {
        note: note.unwrap_or(0),
        release_to_zero: false,
    };
    let release = fields.optional("release");
    let reads = reads(fields, message.allowed())?.unwrap_or(Reads::OnOff);
    let result = chain.check(fields, reads);
    let toggle = toggle(fields, result);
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
    result?;
    Some(Input::Control {
        source: source?,
        channel: channel?,
        message,
        reads,
        pickup: false,
        relative: None,
        toggle: toggle?,
        exclusive: exclusive?,
    })
}

/// The optional key `exclusive`, for a control of a MIDI input.
fn exclusive(fields: &mut Fields) -> Option<bool> {
    let Some(value) = fields.optional("exclusive") else {
        return Some(false);
    };
    let exclusive = value.get_ref().as_bool();
    if exclusive.is_none() {
        fields.error(value.span(), "`exclusive` must be true or false");
    }
    exclusive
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
    let steps = steps(fields, reads);
    if !ENCODER.contains(&reads) {
        let reason = format!(
            "an encoder cannot be {}: add `as`, which must be {}",
            reads.name(),
            names(ENCODER)
        );
        fields.error(span, reason);
        return None;
    }
    let relative = Relative::new(right?, left?, steps?);
    if relative.is_none() {
        let reason = "`right` and `left` must be 1 and 127, 65 and 63, or 1 and 65, in either order: turn by one click at a time to see them";
        fields.error(span, reason);
    }
    relative.map(Some)
}

/// The optional key `steps` of an encoder read as `reads`.
fn steps(fields: &mut Fields, reads: Reads) -> Option<u16> {
    let span = fields.span_of("steps");
    let steps = fields.optional("steps");
    let steps = fields.integer("steps", steps, 1..=1000);
    match (reads, span) {
        (Reads::Selector, Some(span)) => {
            let reason = "`steps` is not for a selector: one click is one position";
            fields.error(span, reason);
            None
        }
        (Reads::Selector, None) => Some(1),
        (_, span) => or_default(span.is_some(), steps, 64),
    }
}

/// The optional key `pickup`, for an input read as the first of `reads`, that
/// gives the second one after its nodes.
fn pickup(fields: &mut Fields, reads: Option<(Reads, Reads)>) -> Option<bool> {
    let Some(value) = fields.optional("pickup") else {
        return Some(false);
    };
    let Some(pickup) = value.get_ref().as_bool() else {
        fields.error(value.span(), "`pickup` must be true or false");
        return None;
    };
    let (first, last) = reads?;
    let mut all = [first, last].into_iter();
    let wrong = all.find(|reads| matches!(reads, Reads::OnOff | Reads::Selector));
    if let Some(wrong) = wrong.filter(|_| pickup) {
        let reason = format!(
            "`pickup` is for unipolar and bipolar controls, but this one is {}",
            wrong.name()
        );
        fields.error(value.span(), reason);
        return None;
    }
    Some(pickup)
}

/// The optional key `toggle`, for an input that is not on/off by itself: it is
/// unknown if its nodes do not make it so.
fn late_toggle(fields: &mut Fields, result: Option<Reads>) -> Option<bool> {
    match result {
        Some(Reads::OnOff) => toggle(fields, result),
        _ => Some(false),
    }
}

/// The optional key `toggle`, for an input that gives `result`.
fn toggle(fields: &mut Fields, result: Option<Reads>) -> Option<bool> {
    let Some(value) = fields.optional("toggle") else {
        return Some(false);
    };
    let Some(toggle) = value.get_ref().as_bool() else {
        fields.error(value.span(), "`toggle` must be true or false");
        return None;
    };
    let result = result?;
    if toggle && result != Reads::OnOff {
        let reason = format!(
            "`toggle` is for on_off controls, but this one is {}",
            result.name()
        );
        fields.error(value.span(), reason);
        return None;
    }
    Some(toggle)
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

fn switch(fields: &mut Fields, chain: &mut Chain, wires: &mut Wires) -> Option<Input> {
    let pins = pins(fields, "pin", wires);
    let debounce = fields.optional("debounce_ms");
    let has_debounce = debounce.is_some();
    let debounce = fields.integer("debounce_ms", debounce, 0..=1000);
    let result = chain.check(fields, Reads::OnOff);
    let toggle = toggle(fields, result);
    result?;
    Some(Input::Switch {
        pins: pins?,
        debounce_ms: or_default(has_debounce, debounce, 10)?,
        toggle: toggle?,
    })
}

fn encoder(fields: &mut Fields, chain: &mut Chain, wires: &mut Wires) -> Option<Input> {
    let pins = pins(fields, "pins", wires);
    let span = fields.span_of("clicks_per_pulse");
    let clicks = fields.optional("clicks_per_pulse");
    let clicks = fields.integer("clicks_per_pulse", clicks, 1..=4);
    if clicks == Some(3)
        && let Some(span) = &span
    {
        fields.error(span.clone(), "`clicks_per_pulse` must be 1, 2 or 4");
        return None;
    }
    let reads = reads(fields, ENCODER)?.unwrap_or(Reads::Unipolar);
    let steps = steps(fields, reads);
    chain.check(fields, reads)?;
    Some(Input::Encoder {
        pins: pins?,
        clicks_per_pulse: or_default(span.is_some(), clicks, 1)?,
        reads,
        steps: steps?,
    })
}

/// The `N` pins in `key`, and the chip that has them if it is not the Pi.
fn pins<const N: usize>(
    fields: &mut Fields,
    key: &'static str,
    wires: &mut Wires,
) -> Option<Pins<N>> {
    let of_a_chip = ["chip", "bus", "address", "interrupt"];
    if of_a_chip.iter().all(|key| fields.span_of(key).is_none()) {
        let expected = "GPIO2 to GPIO27, or for an MCP23017 add `chip = \"mcp23017\"`";
        let (span, pins) = pin_names(fields, key, expected, |text| {
            gpio(text).filter(|number| *number >= 2)
        })?;
        for pin in pins {
            wires.connect(fields, Place::Gpio(pin), key, &span);
        }
        return Some(Pins::Pi(pins));
    }

    let chip = chip(fields, "mcp23017");
    let i2c_bus = parsed(fields, "bus", "like \"i2c-1\"", |text| {
        digits(text.strip_prefix("i2c-")?)
    });
    let address = fields.optional("address");
    let has_address = address.is_some();
    let address = fields.integer("address", address, 0x20..=0x27);
    let pins = pin_names(fields, key, "GPA0 to GPA6 or GPB0 to GPB6", |text| {
        let (bank, number) = if let Some(number) = text.strip_prefix("GPA") {
            (Bank::A, number)
        } else {
            (Bank::B, text.strip_prefix("GPB")?)
        };
        let number = digits(number).filter(|n| *n <= 6)?;
        Some(ExpanderPin { bank, number })
    });
    let interrupt_span = fields.span_of("interrupt");
    let interrupt = parsed(fields, "interrupt", "GPIO0 to GPIO27", gpio);

    chip?;
    let chip = Expander {
        i2c_bus: i2c_bus?,
        address: or_default(has_address, address, 0x20)?,
        interrupt: interrupt?,
    };
    match chip.i2c_bus {
        0 => wires.buses.push((vec![0, 1], "the I2C bus")),
        1 => wires.buses.push((vec![2, 3], "the I2C bus")),
        // Its pins depend on the Pi and on its settings.
        _ => {}
    }
    check_interrupt(fields, chip, interrupt_span?, wires);
    let (span, pins) = pins?;
    for pin in pins {
        wires.connect(fields, Place::on(chip, pin), key, &span);
    }
    Some(Pins::Expander(chip, pins))
}

/// A string, or a list of `N` strings if there are several, with its place in
/// the file.
fn pin_names<T: Copy, const N: usize>(
    fields: &mut Fields,
    key: &str,
    expected: &str,
    parse: impl Fn(&str) -> Option<T>,
) -> Option<(Range<usize>, [T; N])> {
    let value = fields.required(key)?;
    let span = value.span();
    let names = match value.into_inner() {
        Value::Array(names) if N > 1 => names,
        Value::String(name) if N == 1 => vec![Value::String(name)],
        _ => Vec::new(),
    };
    let names: Option<Vec<&str>> = names.iter().map(Value::as_str).collect();
    let Some(names) = names.filter(|names| names.len() == N) else {
        let reason = if N == 1 {
            format!("`{key}` must be {expected}")
        } else {
            format!("`{key}` must be a list of {N} pins, from {expected}")
        };
        fields.error(span, reason);
        return None;
    };
    let pins: Option<Vec<T>> = names.into_iter().map(parse).collect();
    let Some(pins) = pins else {
        fields.error(span, format!("`{key}` must be {expected}"));
        return None;
    };
    Some((span, pins.try_into().ok()?))
}

fn gpio(text: &str) -> Option<u8> {
    digits(text.strip_prefix("GPIO")?).filter(|number| *number <= 27)
}

/// Serial ports on GPIO14 and GPIO15. The place of the others depends on the
/// Pi.
const HEADER_PORTS: [&str; 2] = ["ttyAMA0", "ttyS0"];

/// The GPIOs of an SPI bus. None for those whose place depends on the Pi.
fn spi_pins(bus: SpiBus) -> Vec<u8> {
    match bus.bus {
        // The driver takes both chip selects.
        0 => (7..=11).collect(),
        1 => {
            // The chip selects 0, 1 and 2, up to this one.
            let selects = [18, 17, 16].into_iter();
            let selects = selects.take(usize::from(bus.chip_select) + 1);
            selects.chain([19, 20, 21]).collect()
        }
        _ => Vec::new(),
    }
}

/// What is wired, to find what is used twice.
#[derive(Default)]
struct Wires {
    expanders: Vec<Expander>,
    pins: Vec<Wire>,
    /// With the direction: an input and an output can share one.
    serial_ports: Vec<(&'static str, String)>,
    /// The GPIOs that the buses and the serial port take.
    buses: Vec<(Vec<u8>, &'static str)>,
}

struct Wire {
    place: Place,
    /// Such as "input `button`".
    owner: String,
    key: &'static str,
    span: Range<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Gpio(u8),
    Expander {
        i2c_bus: u8,
        address: u8,
        pin: ExpanderPin,
    },
}

impl Place {
    const fn on(chip: Expander, pin: ExpanderPin) -> Self {
        Self::Expander {
            i2c_bus: chip.i2c_bus,
            address: chip.address,
            pin,
        }
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gpio(number) => write!(f, "GPIO{number}"),
            Self::Expander { pin, .. } => {
                let bank = match pin.bank {
                    Bank::A => 'A',
                    Bank::B => 'B',
                };
                write!(f, "GP{bank}{}", pin.number)
            }
        }
    }
}

impl Wires {
    fn connect(&mut self, fields: &Fields, place: Place, key: &'static str, span: &Range<usize>) {
        self.pins.push(Wire {
            place,
            owner: fields.owner().into(),
            key,
            span: span.clone(),
        });
    }

    /// Once everything is known, since a bus may come later in the file.
    fn check(&self, problems: &mut Problems) {
        for (i, wire) in self.pins.iter().enumerate() {
            let same = self.pins[..i]
                .iter()
                .find(|other| other.place == wire.place);
            let bus = self
                .buses
                .iter()
                .find(|(pins, _)| matches!(wire.place, Place::Gpio(n) if pins.contains(&n)));
            let user = match (same, bus) {
                (Some(other), _) => other.owner.as_str(),
                (None, Some((_, bus))) => bus,
                (None, None) => continue,
            };
            let Wire {
                place, owner, key, ..
            } = wire;
            let reason = format!("{owner}: `{key}`: {place} is already used by {user}");
            problems.add(wire.span.clone(), reason);
        }
    }
}

/// A chip has one INTA wire, and that wire belongs to one chip.
fn check_interrupt(fields: &mut Fields, chip: Expander, span: Range<usize>, wires: &mut Wires) {
    for known in &wires.expanders {
        let same_chip = (known.i2c_bus, known.address) == (chip.i2c_bus, chip.address);
        let same_interrupt = known.interrupt == chip.interrupt;
        if same_chip && !same_interrupt {
            let reason = format!(
                "`interrupt` must be GPIO{}, as for the other inputs of this chip",
                known.interrupt
            );
            return fields.error(span, reason);
        }
        if same_interrupt && !same_chip {
            let reason = format!("GPIO{} is already used by another chip", chip.interrupt);
            return fields.error(span, reason);
        }
    }
    if !wires.expanders.contains(&chip) {
        wires.expanders.push(chip);
        wires.connect(fields, Place::Gpio(chip.interrupt), "interrupt", &span);
    }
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
