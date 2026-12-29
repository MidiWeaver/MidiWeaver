//! `patches/<name>.toml`: a reusable transformation, which names no device.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use serde::Deserialize;
use toml::{Spanned, Value};

use super::fields::{Fields, Problems, RawTable, table};
use super::node::{self, Node, Slot};
use super::params::{Param, Scope};
use crate::value::{TypeSet, ValueType};

/// Patches built into MidiWeaver. Their names are reserved.
pub(super) const SYSTEM: [(&str, &str); 4] = [
    ("thru", include_str!("system/thru.toml")),
    ("set_channel", include_str!("system/set_channel.toml")),
    ("to_cc", include_str!("system/to_cc.toml")),
    ("to_note", include_str!("system/to_note.toml")),
];

#[derive(Debug)]
pub(super) struct Patch {
    pub inputs: BTreeMap<String, Port>,
    pub outputs: BTreeMap<String, Port>,
    pub params: BTreeMap<String, Param>,
    flows: Vec<RawFlow>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Port {
    pub kind: PortType,
    pub optional: bool,
    /// Only for a selector.
    pub positions: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PortType {
    Midi,
    Unipolar,
    Bipolar,
    OnOff,
    Selector,
}

impl PortType {
    const ALL: [Self; 5] = [
        Self::Midi,
        Self::Unipolar,
        Self::Bipolar,
        Self::OnOff,
        Self::Selector,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Midi => "midi",
            Self::Unipolar => "unipolar",
            Self::Bipolar => "bipolar",
            Self::OnOff => "on_off",
            Self::Selector => "selector",
        }
    }

    const fn carries(self) -> TypeSet {
        match self {
            Self::Midi => TypeSet::MIDI,
            Self::Unipolar => TypeSet::of(&[ValueType::Unipolar]),
            Self::Bipolar => TypeSet::of(&[ValueType::Bipolar]),
            Self::OnOff => TypeSet::of(&[ValueType::OnOff]),
            Self::Selector => TypeSet::of(&[ValueType::Selector]),
        }
    }

    /// The type of a source that produces `types`.
    pub fn of(types: TypeSet) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.carries() == types)
    }

    /// Whether a `source` can be connected here. The nodes that take a number
    /// read a switch as 0 or 1.
    pub fn accepts(self, source: Self) -> bool {
        self == source || (self, source) == (Self::Unipolar, Self::OnOff)
    }
}

/// A flow with the values of a route, between two ports of its patch.
pub(super) struct Instance<'a> {
    pub from: &'a str,
    pub through: Vec<Node>,
    /// Where each parameter is: its name, the position of the node, the slot.
    pub uses: Vec<(String, usize, Slot)>,
    pub to: &'a str,
}

type RawPorts = BTreeMap<Spanned<String>, Spanned<Value>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPatch {
    inputs: RawPorts,
    outputs: RawPorts,
    #[serde(default)]
    params: RawPorts,
    flows: Vec<RawFlow>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFlow {
    from: Spanned<String>,
    #[serde(default)]
    through: Vec<Spanned<RawTable>>,
    to: Spanned<String>,
}

/// `None` if there is any error.
pub(super) fn parse(text: &str, problems: &mut Problems) -> Option<Patch> {
    let raw: RawPatch = super::deserialize(text, problems)?;

    let names = |raw: &RawPorts| -> Vec<(String, Range<usize>)> {
        raw.keys()
            .map(|name| (name.get_ref().clone(), name.span()))
            .collect()
    };
    let declared = [
        ("input", names(&raw.inputs)),
        ("output", names(&raw.outputs)),
        ("parameter", names(&raw.params)),
    ];

    let inputs = ports("input", &PortType::ALL, raw.inputs, problems);
    let outputs = ports("output", &[PortType::Midi], raw.outputs, problems);
    let mut params = BTreeMap::new();
    for (name, value) in raw.params {
        let name = name.into_inner();
        if let Some(param) = Param::parse(&name, value, problems) {
            params.insert(name, param);
        }
    }
    // A wrong contract would cause misleading problems in the flows.
    if !problems.errors.is_empty() {
        return None;
    }

    let patch = Patch {
        inputs,
        outputs,
        params,
        flows: raw.flows,
    };
    let used = patch.check(problems);
    for ((what, names), used) in declared.into_iter().zip(used) {
        for (name, span) in names {
            if !used.contains(&name) {
                problems.warn(span, format!("{what} `{name}` is not used by any flow"));
            }
        }
    }
    problems.errors.is_empty().then_some(patch)
}

fn ports(
    what: &str,
    kinds: &[PortType],
    raw: RawPorts,
    problems: &mut Problems,
) -> BTreeMap<String, Port> {
    raw.into_iter()
        .filter_map(|(name, value)| {
            let name = name.into_inner();
            let port = port(&format!("{what} `{name}`"), kinds, value, problems)?;
            Some((name, port))
        })
        .collect()
}

fn port(
    owner: &str,
    kinds: &[PortType],
    value: Spanned<Value>,
    problems: &mut Problems,
) -> Option<Port> {
    let span = value.span();
    let table = table(value, owner, problems)?;
    let mut fields = Fields::new(table, span, owner.into(), problems);
    let name = fields.required("type");
    let name = fields.string("type", name)?;
    let kind = kinds.iter().find(|kind| kind.name() == name.get_ref());
    if kind.is_none() {
        let expected: Vec<_> = kinds.iter().map(|kind| kind.name()).collect();
        let reason = format!(
            "unknown type `{}` (expected {})",
            name.get_ref(),
            expected.join(", ")
        );
        fields.error(name.span(), reason);
    }
    let optional = match fields.optional("optional") {
        None => false,
        Some(value) => value.get_ref().as_bool().unwrap_or_else(|| {
            fields.error(value.span(), "`optional` must be true or false");
            false
        }),
    };
    let positions = if kind == Some(&PortType::Selector) {
        let positions = fields.required("positions");
        Some(fields.integer("positions", positions, 2..=128)?)
    } else {
        None
    };
    fields.finish();
    Some(Port {
        kind: *kind?,
        optional,
        positions,
    })
}

/// Probably a MIDI value written by mistake.
fn is_large(number: f64) -> bool {
    number.abs() > 10.0
}

impl Patch {
    /// Checks the flows without any route. Returns the names of the inputs,
    /// outputs and parameters they use.
    fn check(&self, problems: &mut Problems) -> [BTreeSet<String>; 3] {
        let samples = self
            .params
            .iter()
            .map(|(name, param)| (name.clone(), param.sample()))
            .collect();
        let scope = Scope {
            params: &self.params,
            values: &samples,
        };
        let [mut inputs, mut outputs, mut params] = [const { BTreeSet::new() }; 3];
        for flow in &self.flows {
            self.check_flow(flow, &scope, (&mut inputs, &mut params), problems);
            inputs.insert(flow.from.get_ref().clone());
            outputs.insert(flow.to.get_ref().clone());
        }
        [inputs, outputs, params]
    }

    /// Adds to `used` the names of the inputs and parameters that the nodes use.
    fn check_flow(
        &self,
        flow: &RawFlow,
        scope: &Scope,
        (used_inputs, used): (&mut BTreeSet<String>, &mut BTreeSet<String>),
        problems: &mut Problems,
    ) {
        let (from, to) = (flow.from.get_ref(), flow.to.get_ref());
        let mut types = self.inputs.get(from).map(|port| port.kind.carries());
        if types.is_none() {
            problems.add(flow.from.span(), format!("unknown input `{from}`"));
        }
        if !self.outputs.contains_key(to) {
            problems.add(flow.to.span(), format!("unknown output `{to}`"));
        }

        for raw in &flow.through {
            let mut raw = raw.clone();
            let span = raw.span();
            let node = scope.resolve(raw.get_mut(), problems).and_then(|uses| {
                let large = uses
                    .iter()
                    .filter(|(_, slot)| matches!(slot, Slot::Out(_)))
                    .flat_map(|(name, _)| self.params[name].numbers())
                    .any(is_large);
                // The values of the parameters are checked in the routes.
                let constant = uses.is_empty();
                used.extend(uses.into_iter().map(|(name, _)| name));
                let (name, node) = node::parse(raw, problems)?;
                if constant && let Err(reason) = node.check_zone() {
                    problems.add(span.clone(), format!("node `{name}`: {reason}"));
                }
                Some((name, node, large))
            });
            let Some((name, mut node, large)) = node else {
                // The types after a wrong node are unknown.
                types = None;
                continue;
            };
            if large || node.out().iter().any(|number| is_large(*number)) {
                let reason = format!(
                    "node `{name}`: `out` has a number beyond 10: the usual values go up to 1, not 127"
                );
                problems.warn(span.clone(), reason);
            }
            used_inputs.extend(node.with().iter().map(|operand| operand.input.clone()));
            if let Err(reason) = node.connect(types.unwrap_or_default(), |name| self.kind(name)) {
                problems.add(span, format!("node `{name}`: {reason}"));
                types = None;
                continue;
            }
            let Some(input) = types else { continue };
            let output = node.output(input);
            types = None;
            if input.intersection(node.accepts()).is_empty() {
                let reason = format!(
                    "node `{name}` expects {} but receives {input}",
                    node.accepts()
                );
                problems.add(span, reason);
            } else if let Err(reason) = node.check(input) {
                problems.add(span, format!("node `{name}`: {reason}"));
            } else if output.is_empty() {
                problems.add(span, format!("node `{name}` lets nothing through"));
            } else {
                types = Some(output);
            }
        }

        if let Some(types) = types
            && !types.difference(TypeSet::MIDI).is_empty()
        {
            problems.add(
                flow.to.span(),
                format!(
                    "output `{to}` expects MIDI but receives {types}: add a node such as `to_cc` or `to_note`"
                ),
            );
        }
    }

    fn kind(&self, input: &str) -> Option<PortType> {
        self.inputs.get(input).map(|port| port.kind)
    }

    /// The flows with `values`, which holds a valid value for each parameter.
    pub fn instantiate<'a>(
        &'a self,
        values: &BTreeMap<String, Value>,
        problems: &mut Problems,
    ) -> Vec<Instance<'a>> {
        let scope = Scope {
            params: &self.params,
            values,
        };
        let mut instance = |flow: &'a RawFlow| {
            let (mut through, mut uses) = (Vec::new(), Vec::new());
            let mut types = self.inputs[flow.from.get_ref()].kind.carries();
            for raw in &flow.through {
                let mut raw = raw.clone();
                let found = scope.resolve(raw.get_mut(), problems)?;
                let position = through.len();
                uses.extend(found.into_iter().map(|(name, slot)| (name, position, slot)));
                let mut node = node::parse(raw, problems)?.1;
                node.connect(types, |name| self.kind(name)).ok()?;
                types = node.output(types);
                through.push(node);
            }
            Some(Instance {
                from: flow.from.get_ref(),
                through,
                uses,
                to: flow.to.get_ref(),
            })
        };
        self.flows.iter().filter_map(&mut instance).collect()
    }
}
