//! `patch.toml`: the scene and its routes.

use std::collections::BTreeMap;

use serde::Deserialize;
use toml::{Spanned, Value};

use super::fields::{Fields, Problems, RawTable};
use super::hardware::Names;
use crate::value::{TypeSet, ValueType};

/// MIDI velocity 100.
const DEFAULT_VELOCITY: f64 = 100.0 / 127.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    /// Name of the only scene.
    pub scene: String,
    /// In file order.
    pub routes: Vec<Route>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub from: String,
    pub through: Vec<Node>,
    pub to: String,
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
    },
    SetChannel {
        channel: u8,
    },
    Range {
        /// Values for an input of 0 and 1. The first may be the larger.
        out: [f64; 2],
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

impl Node {
    const fn accepts(&self) -> TypeSet {
        match self {
            Self::Filter { .. } | Self::SetChannel { .. } => TypeSet::MIDI,
            Self::Range { .. } | Self::ToCc { .. } => {
                TypeSet::of(&[ValueType::OnOff, ValueType::Unipolar])
            }
            Self::ToNote { .. } => TypeSet::of(&[ValueType::OnOff]),
            Self::Chord { .. } => TypeSet::of(&[ValueType::Note]),
        }
    }

    /// The types after this node, which passes what it does not accept.
    const fn output(&self, input: TypeSet) -> TypeSet {
        let accepted = input.intersection(self.accepts());
        let passed = input.difference(self.accepts());
        let produced = match self {
            Self::Filter { message, .. } => match message {
                None => accepted,
                Some(MessageType::Note) => accepted.intersection(TypeSet::of(&[ValueType::Note])),
                Some(_) => accepted.intersection(TypeSet::of(&[ValueType::Midi])),
            },
            Self::SetChannel { .. } | Self::Chord { .. } => accepted,
            Self::Range { .. } => TypeSet::of(&[ValueType::Unipolar]),
            Self::ToCc { .. } => TypeSet::of(&[ValueType::Midi]),
            Self::ToNote { .. } => TypeSet::of(&[ValueType::Note]),
        };
        passed.union(produced)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPatch {
    start: Spanned<String>,
    scenes: BTreeMap<Spanned<String>, RawScene>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawScene {
    routes: Vec<RawRoute>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRoute {
    from: Spanned<String>,
    #[serde(default)]
    through: Vec<Spanned<RawTable>>,
    to: Spanned<String>,
}

/// `names` is `None` when `hardware.toml` could not be read: the checks that
/// depend on it are then skipped.
pub(super) fn parse(text: &str, names: Option<&Names>, problems: &mut Problems) -> Option<Patch> {
    let raw: RawPatch = super::deserialize(text, problems)?;

    if !raw.scenes.keys().any(|name| name == &raw.start) {
        problems.add(
            raw.start.span(),
            format!("start: unknown scene `{}`", raw.start.get_ref()),
        );
    }
    let mut scenes: Vec<_> = raw.scenes.into_iter().collect();
    scenes.sort_by_key(|(name, _)| name.span().start);
    for (name, _) in scenes.iter().skip(1) {
        problems.add(
            name.span(),
            format!(
                "scene `{}`: only one scene is supported for now",
                name.get_ref()
            ),
        );
    }

    let mut routes = Vec::new();
    for (name, scene) in scenes {
        if scene.routes.is_empty() {
            problems.add(name.span(), format!("scene `{}`: no route", name.get_ref()));
        }
        for raw_route in scene.routes {
            routes.extend(route(raw_route, names, problems));
        }
    }
    Some(Patch {
        scene: raw.start.into_inner(),
        routes,
    })
}

fn route(raw: RawRoute, names: Option<&Names>, problems: &mut Problems) -> Option<Route> {
    let mut types = None;
    if let Some(names) = names {
        match names.inputs.get(raw.from.get_ref()) {
            Some(input) => types = input.as_ref().map(super::Input::produces),
            None => problems.add(
                raw.from.span(),
                format!("unknown input `{}`", raw.from.get_ref()),
            ),
        }
        if !names.outputs.contains_key(raw.to.get_ref()) {
            problems.add(
                raw.to.span(),
                format!("unknown output `{}`", raw.to.get_ref()),
            );
        }
    }

    let mut through = Vec::new();
    let mut complete = true;
    for raw_node in raw.through {
        let span = raw_node.span();
        let Some((name, node)) = node(raw_node, problems) else {
            // The types after a wrong node are unknown.
            types = None;
            complete = false;
            continue;
        };
        if let Some(input) = types {
            let output = node.output(input);
            if input.intersection(node.accepts()).is_empty() {
                let reason = format!(
                    "node `{name}` expects {} but receives {input}",
                    node.accepts()
                );
                problems.add(span, reason);
                types = None;
            } else if output.is_empty() {
                problems.add(span, format!("node `{name}` lets nothing through"));
                types = None;
            } else {
                types = Some(output);
            }
        }
        through.push(node);
    }

    if let Some(types) = types
        && !types.difference(TypeSet::MIDI).is_empty()
    {
        problems.add(
            raw.to.span(),
            format!(
                "output `{}` expects MIDI but receives {types}: add `to_cc` or `to_note`",
                raw.to.get_ref()
            ),
        );
    }

    complete.then(|| Route {
        from: raw.from.into_inner(),
        through,
        to: raw.to.into_inner(),
    })
}

fn node(raw: Spanned<RawTable>, problems: &mut Problems) -> Option<(String, Node)> {
    let span = raw.span();
    let mut fields = Fields::new(raw.into_inner(), span.clone(), "node".into(), problems);
    let value = fields.required("node");
    let name = fields.string("node", value)?;
    let name_span = name.span();
    let name = name.into_inner();
    fields.set_owner(format!("node `{name}`"));

    let node = match name.as_str() {
        "filter" => filter(&mut fields, span),
        "set_channel" => channel(&mut fields).map(|channel| Node::SetChannel { channel }),
        "range" => range(&mut fields).map(|out| Node::Range { out }),
        "to_cc" => {
            let cc = fields.required("cc");
            let cc = fields.integer("cc", cc, 0..=127);
            let channel = channel(&mut fields);
            cc.zip(channel)
                .map(|(cc, channel)| Node::ToCc { cc, channel })
        }
        "to_note" => to_note(&mut fields),
        "chord" => {
            let intervals = fields.required("intervals");
            fields
                .integers("intervals", intervals, -127..=127)
                .map(|intervals| Node::Chord { intervals })
        }
        _ => {
            fields.error(name_span, "unknown node");
            return None;
        }
    };
    fields.finish();
    Some((name, node?))
}

fn channel(fields: &mut Fields) -> Option<u8> {
    let channel = fields.required("channel");
    fields.integer("channel", channel, 1..=16)
}

fn filter(fields: &mut Fields, span: std::ops::Range<usize>) -> Option<Node> {
    let raw_type = fields.optional("type");
    let raw_channels = fields.optional("channels");
    let raw_cc = fields.optional("cc");
    if raw_type.is_none() && raw_channels.is_none() && raw_cc.is_none() {
        fields.error(span, "needs `type`, `channels` or `cc`");
        return None;
    }
    let given = (
        raw_type.is_some(),
        raw_channels.is_some(),
        raw_cc.as_ref().map(Spanned::span),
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

    if let Some(cc_span) = given.2.clone()
        && (!given.0 || message.is_some_and(|m| m != MessageType::Cc))
    {
        fields.error(cc_span, "`cc` needs `type = \"cc\"`");
        return None;
    }
    let valid = message.is_some() == given.0
        && channels.is_some() == given.1
        && cc.is_some() == given.2.is_some();
    valid.then_some(Node::Filter {
        message,
        channels,
        cc,
    })
}

fn range(fields: &mut Fields) -> Option<[f64; 2]> {
    let value = fields.required("out")?;
    let numbers = value.get_ref().as_array().and_then(|items| {
        let numbers: Option<Vec<f64>> = items.iter().map(unit).collect();
        <[f64; 2]>::try_from(numbers?).ok()
    });
    if numbers.is_none() {
        fields.error(value.span(), "`out` must be two numbers from 0 to 1");
    }
    numbers
}

/// A number from 0 to 1.
fn unit(value: &Value) -> Option<f64> {
    #[allow(clippy::cast_precision_loss)]
    let number = value
        .as_float()
        .or(value.as_integer().map(|number| number as f64))?;
    (0.0..=1.0).contains(&number).then_some(number)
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
