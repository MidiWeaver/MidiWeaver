//! `patches/<name>.toml`: a reusable transformation, which names no device.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;

use serde::Deserialize;
use toml::{Spanned, Value};

use super::fields::{Fields, Problems, RawTable, is_title, table};
use super::node::{self, Node, Oscillation, Shape, Slot, is_large};
use super::params::{self, Param, Scope};
use super::tap::Tap;
use crate::value::{self, TypeSet, ValueType};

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
    /// Never optional.
    pub signals: BTreeMap<String, Port>,
    flows: Vec<RawFlow>,
    /// See [`Files::taps`](super::Files). Usually empty.
    taps: Vec<Vec<Tap>>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Port {
    /// What it is called in the messages: input, output or signal.
    pub what: &'static str,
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

    /// The types that a flow may give to a parameter or a signal of this type.
    pub fn receives(self) -> TypeSet {
        Self::ALL
            .into_iter()
            .filter(|source| self.accepts(*source))
            .fold(TypeSet::default(), |all, source| {
                all.union(source.carries())
            })
    }

    pub const fn carries(self) -> TypeSet {
        match self {
            Self::Midi => TypeSet::MIDI,
            Self::Unipolar => TypeSet::of(&[ValueType::Unipolar]),
            Self::Bipolar => TypeSet::of(&[ValueType::Bipolar]),
            Self::OnOff => TypeSet::of(&[ValueType::OnOff]),
            Self::Selector => TypeSet::of(&[ValueType::Selector]),
        }
    }

    /// The value of this type when nothing moves it. `None` for `midi`.
    pub const fn rest(self) -> Option<value::Value> {
        match self {
            Self::Midi => None,
            Self::Unipolar => Some(value::Value::Number(0.0)),
            Self::Bipolar => Some(value::Value::Bipolar(0.0)),
            Self::OnOff => Some(value::Value::OnOff(false)),
            Self::Selector => Some(value::Value::Position(0)),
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
    /// `None` for a flow that begins with an `lfo`.
    pub from: Option<&'a str>,
    pub through: Vec<Node>,
    /// Where each parameter is: its name, the position of the node, the slot.
    pub uses: Vec<(String, usize, Slot)>,
    pub to: Target<'a>,
}

impl Instance<'_> {
    /// Whether it depends on what the flows to `target` set.
    pub fn reads(&self, target: Target) -> bool {
        match target {
            Target::Output(_) => false,
            Target::Param(name) => self.uses.iter().any(|(read, ..)| read == name),
            Target::Signal(name) => {
                let mut with = self.through.iter().flat_map(Node::with);
                self.from == Some(name) || with.any(|read| read == name)
            }
        }
    }
}

/// Where a flow ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Target<'a> {
    Output(&'a str),
    /// The flow sets this parameter, and sends nothing.
    Param(&'a str),
    /// The flow moves this signal, which other flows read.
    Signal(&'a str),
}

impl Target<'_> {
    pub const fn is_output(&self) -> bool {
        matches!(self, Self::Output(_))
    }
}

impl fmt::Display for Target<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Output(name) => write!(f, "output `{name}`"),
            Self::Param(name) => write!(f, "parameter `{name}`"),
            Self::Signal(name) => write!(f, "signal `{name}`"),
        }
    }
}

type RawPorts = BTreeMap<Spanned<String>, Spanned<Value>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPatch {
    /// A patch may only have an `lfo`.
    #[serde(default)]
    inputs: RawPorts,
    outputs: RawPorts,
    #[serde(default)]
    params: RawPorts,
    #[serde(default)]
    signals: RawPorts,
    flows: Vec<RawFlow>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFlow {
    /// A title for the reader. Nothing refers to it.
    name: Option<Spanned<String>>,
    from: Option<Spanned<String>>,
    #[serde(default)]
    through: Vec<Spanned<RawTable>>,
    to: Spanned<String>,
}

impl RawFlow {
    fn from(&self) -> Option<&str> {
        self.from.as_ref().map(|from| from.get_ref().as_str())
    }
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
        ("signal", names(&raw.signals)),
    ];

    let inputs = ports("input", &PortType::ALL, raw.inputs, problems);
    let outputs = ports("output", &[PortType::Midi], raw.outputs, problems);
    let signals = ports(SIGNAL, &PortType::ALL, raw.signals, problems);
    for (name, span) in &declared[3].1 {
        for (what, ports) in [("an input", &inputs), ("an output", &outputs)] {
            if ports.contains_key(name) {
                let reason = format!("signal `{name}`: {what} already has this name");
                problems.add(span.clone(), reason);
            }
        }
    }
    let mut params = BTreeMap::new();
    for (name, value) in raw.params {
        let name = name.into_inner();
        if let Some(param) = Param::parse(&name, value, problems) {
            params.insert(name, param);
        }
    }
    for name in raw.flows.iter().filter_map(|flow| flow.name.as_ref()) {
        if !is_title(name.get_ref()) {
            let reason = "the `name` of a flow must be a text of one line";
            problems.add(name.span(), reason);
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
        signals,
        flows: raw.flows,
        taps: Vec::new(),
    };
    let used = patch.check(&declared[3].1, problems);
    for ((what, names), used) in declared.into_iter().zip(used) {
        let verb = if what == SIGNAL { "read" } else { "used" };
        for (name, span) in names {
            if !used.contains(&name) {
                problems.warn(span, format!("{what} `{name}` is not {verb} by any flow"));
            }
        }
    }
    problems.errors.is_empty().then_some(patch)
}

/// What a signal is called in the messages.
const SIGNAL: &str = "signal";

fn ports(
    what: &'static str,
    kinds: &[PortType],
    raw: RawPorts,
    problems: &mut Problems,
) -> BTreeMap<String, Port> {
    raw.into_iter()
        .filter_map(|(name, value)| {
            let name = name.into_inner();
            let port = port(what, &name, kinds, value, problems)?;
            Some((name, port))
        })
        .collect()
}

fn port(
    what: &'static str,
    name: &str,
    kinds: &[PortType],
    value: Spanned<Value>,
    problems: &mut Problems,
) -> Option<Port> {
    let span = value.span();
    let owner = format!("{what} `{name}`");
    let table = table(value, &owner, problems)?;
    let mut fields = Fields::new(table, span, owner, problems);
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
    // A signal is never connected in a route.
    let optional = (what != SIGNAL).then(|| fields.optional("optional"));
    let optional = match optional.flatten() {
        None => false,
        Some(value) => value.get_ref().as_bool().unwrap_or_else(|| {
            fields.error(value.span(), "`optional` must be true or false");
            false
        }),
    };
    let positions = if kind == Some(&PortType::Selector) {
        let positions = fields.required("positions");
        let positions = fields.integer("positions", positions, 2..=128)?;
        // Nothing outside the patch chooses the position of a signal.
        if what != SIGNAL {
            fields.check_names(usize::from(positions), "`positions` says");
        }
        Some(positions)
    } else {
        None
    };
    fields.finish();
    Some(Port {
        what,
        kind: *kind?,
        optional,
        positions,
    })
}

/// Checks that nothing depends on itself, from where each flow ends and what
/// it reads.
fn check_order(ends: &[(Target, Vec<Target>, Range<usize>)], problems: &mut Problems) {
    for (end, _, span) in ends {
        let mut found = BTreeSet::from([end]);
        let mut left = vec![end];
        while let Some(next) = left.pop() {
            let read = ends.iter().filter(|(other, ..)| other == next);
            for other in read.flat_map(|(_, read, _)| read) {
                if other == end {
                    problems.add(span.clone(), format!("{end} depends on itself"));
                    return;
                }
                if found.insert(other) {
                    left.push(other);
                }
            }
        }
    }
}

impl Patch {
    /// Checks the flows without any route. Returns the names of the inputs,
    /// outputs, parameters and signals they use.
    /// `signals` says where these are declared.
    fn check(
        &self,
        signals: &[(String, Range<usize>)],
        problems: &mut Problems,
    ) -> [BTreeSet<String>; 4] {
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
        // What the flows read, and where they end.
        let mut read = Vec::new();
        for flow in &self.flows {
            let [mut sources, mut set] = [const { BTreeSet::new() }; 2];
            self.check_flow(flow, &scope, (&mut sources, &mut set), problems);
            sources.extend(flow.from().map(str::to_owned));
            params.extend(set.iter().cloned());
            if let Target::Output(output) = self.target(flow) {
                outputs.insert(output.to_owned());
            }
            read.push((flow, sources, set));
        }
        let ends: Vec<_> = read
            .iter()
            .map(|(flow, sources, set)| {
                let known = |name: &&String| self.signals.contains_key(*name);
                let signals = sources.iter().filter(known);
                let signals = signals.map(|name| Target::Signal(name));
                let reads: Vec<_> = signals
                    .chain(set.iter().map(|name| Target::Param(name)))
                    .collect();
                (self.target(flow), reads, flow.to.span())
            })
            .collect();
        check_order(&ends, problems);
        for (name, span) in signals {
            let signal = Target::Signal(name);
            if ends.iter().any(|(_, read, _)| read.contains(&signal))
                && !ends.iter().any(|(end, ..)| *end == signal)
            {
                problems.add(span.clone(), format!("no flow goes to {signal}"));
            }
        }
        let mut signals = BTreeSet::new();
        for (_, sources, _) in read {
            for name in sources {
                if self.signals.contains_key(&name) {
                    signals.insert(name);
                } else {
                    inputs.insert(name);
                }
            }
        }
        [inputs, outputs, params, signals]
    }

    /// Where the flow ends, as its name says.
    fn target<'a>(&self, flow: &'a RawFlow) -> Target<'a> {
        let to = flow.to.get_ref();
        match params::name(to) {
            Some(name) => Target::Param(name),
            None if self.signals.contains_key(to) => Target::Signal(to),
            None => Target::Output(to),
        }
    }

    /// Adds to `used` the names of the inputs, signals and parameters that the
    /// nodes use.
    fn check_flow(
        &self,
        flow: &RawFlow,
        scope: &Scope,
        (used_inputs, used): (&mut BTreeSet<String>, &mut BTreeSet<String>),
        problems: &mut Problems,
    ) {
        let mut types = match &flow.from {
            Some(from) => {
                let port = self.source(from.get_ref());
                let port = port.map_err(|reason| problems.add(from.span(), reason));
                port.ok().map(|port| port.kind.carries())
            }
            None => Some(TypeSet::default()),
        };
        let mut positions = flow
            .from()
            .and_then(|from| self.source(from).ok())
            .and_then(|port| port.positions);
        // Whether a node chooses the position, instead of what the flow reads.
        let mut chosen = false;
        // Whether something gives a value to the next node.
        let mut has_source = flow.from.is_some();
        let expected = match self.target_type(flow) {
            Ok(expected) => expected,
            Err(reason) => {
                problems.add(flow.to.span(), reason);
                // Anything goes.
                PortType::ALL
                    .into_iter()
                    .fold(TypeSet::default(), |all, kind| all.union(kind.carries()))
            }
        };

        let mut delayed = false;
        let mut arpeggiated = false;
        let mut enveloped = false;
        let mut oscillates = false;
        let mut smoothed = false;
        let mut combined = false;
        let mut reads_messages = false;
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
                let has_no_effect = constant
                    && matches!(
                        node,
                        Node::Lfo(Oscillation {
                            shape: Shape::Saw | Shape::Random | Shape::Drift,
                            symmetry,
                            ..
                        }) if symmetry != 0.5
                    );
                if flow.from.is_none()
                    && matches!(node, Node::Lfo(Oscillation { retrigger, .. }) if !retrigger)
                {
                    let reason = "node `lfo`: `retrigger` has no effect without `from`";
                    problems.warn(span.clone(), reason);
                }
                if has_no_effect {
                    let reason = "node `lfo`: `symmetry` has no effect on this shape";
                    problems.warn(span.clone(), reason);
                }
                Some((name, node, large))
            });
            let Some((name, mut node, large)) = node else {
                has_source = true;
                // The types after a wrong node are unknown.
                types = None;
                continue;
            };
            if let Some(key) = large.then_some("out").or(node.large()) {
                let reason = format!(
                    "node `{name}`: `{key}` has a number beyond 10: the usual values go up to 1, not 127"
                );
                problems.warn(span.clone(), reason);
            }
            used_inputs.extend(node.with().map(str::to_owned));
            let moves = enveloped || oscillates || smoothed;
            let needs_source = !has_source;
            has_source = true;
            let reason = match (&node, self.target(flow)) {
                (Node::Lfo(_), _) if needs_source => None,
                _ if needs_source => {
                    types = None;
                    Some("needs a value: only a flow that begins with `lfo` can leave out `from`")
                }
                (Node::Delay { .. }, _) if oscillates && flow.from.is_none() => {
                    Some("cannot come after `lfo`: use its setting `phase`")
                }
                (Node::Delay { .. }, _) if oscillates => {
                    Some("must come before `lfo`: it then delays the whole movement")
                }
                (Node::Delay { .. } | Node::Arpeggiator(_), Target::Param(_)) => {
                    Some("cannot be used in a flow that sets a parameter")
                }
                (Node::Delay { .. } | Node::Arpeggiator(_), Target::Signal(name))
                    if self.signals[name].kind != PortType::Midi =>
                {
                    Some("cannot be used in a flow that goes to a signal, unless this is `midi`")
                }
                (Node::Delay { .. }, _) if enveloped => {
                    Some("must come before `envelope`: it then delays the whole movement")
                }
                (Node::Delay { .. }, _) if smoothed => {
                    Some("must come before `smooth`: it then delays the whole movement")
                }
                (node, _) if delayed && !moves && node.with().next().is_some() => {
                    Some("must come before `delay`, because it reads other inputs")
                }
                (
                    Node::Arpeggiator(_) | Node::Envelope(_) | Node::Lfo(_) | Node::Smooth { .. },
                    _,
                ) if (combined || moves)
                    && types.is_some_and(|t| !t.intersection(node.accepts()).is_empty()) =>
                {
                    Some(
                        "cannot come after a movement or a calculation with other inputs: put the result in a signal, from which another flow begins",
                    )
                }
                (Node::Arpeggiator(_), _) if arpeggiated => Some("can only be used once in a flow"),
                _ => None,
            };
            if let Some(reason) = reason {
                problems.add(span.clone(), format!("node `{name}` {reason}"));
            }
            combined |= node.is_combined();
            reads_messages |= node.reads_messages();
            delayed |= matches!(node, Node::Delay { .. });
            arpeggiated |= matches!(node, Node::Arpeggiator(_));
            enveloped |= matches!(node, Node::Envelope(_));
            oscillates |= matches!(node, Node::Lfo(_));
            smoothed |= matches!(node, Node::Smooth { .. });
            if let Err(reason) = node.connect(types.unwrap_or_default(), |name| self.source(name)) {
                problems.add(span, format!("node `{name}`: {reason}"));
                types = None;
                continue;
            }
            let Some(input) = types else { continue };
            let output = node.output(input);
            types = None;
            if !needs_source && input.intersection(node.accepts()).is_empty() {
                let reason = format!(
                    "node `{name}` expects {} but receives {input}",
                    node.accepts()
                );
                problems.add(span, reason);
            } else if let Err(reason) = node
                .check(input)
                .and_then(|()| node.check_positions(positions))
            {
                problems.add(span, format!("node `{name}`: {reason}"));
            } else if output.is_empty() {
                problems.add(span, format!("node `{name}` lets nothing through"));
            } else {
                types = Some(output);
            }
            chosen |= node.chooses();
            positions = node.take_positions(positions);
        }

        if !has_source {
            let reason = "a flow without `from` must begin with the node `lfo`";
            problems.add(flow.to.span(), reason);
        }
        let Some(mut types) = types else { return };
        // The messages that no `from_` node has read stop there.
        if reads_messages && expected.intersection(TypeSet::MIDI).is_empty() {
            types = types.difference(TypeSet::MIDI);
        }
        if types.difference(expected).is_empty() {
            let checked = self.check_positions(flow, positions.zip(Some(chosen)));
            if let Err(reason) = checked {
                problems.add(flow.to.span(), reason);
            }
        } else {
            let reason = match self.target(flow) {
                Target::Output(to) => format!(
                    "output `{to}` expects MIDI but receives {types}: add a node such as `to_cc` or `to_note`"
                ),
                Target::Signal(name) if self.signals[name].kind == PortType::Midi => format!(
                    "signal `{name}` expects MIDI but receives {types}: add a node such as `to_cc` or `to_note`"
                ),
                to => format!("{to} expects {expected} but receives {types}"),
            };
            problems.add(flow.to.span(), reason);
        }
    }

    /// The types that the flow must end with.
    fn target_type(&self, flow: &RawFlow) -> Result<TypeSet, String> {
        let target = self.target(flow);
        let name = match target {
            Target::Output(name) if self.outputs.contains_key(name) => return Ok(TypeSet::MIDI),
            Target::Output(name) if self.signals.is_empty() => {
                return Err(format!("unknown output `{name}`"));
            }
            Target::Output(name) => return Err(format!("unknown output or signal `{name}`")),
            Target::Signal(name) => {
                return Ok(self.signals[name].kind.receives());
            }
            Target::Param(name) => name,
        };
        let param = self
            .params
            .get(name)
            .ok_or_else(|| format!("unknown parameter `${name}`"))?;
        let receives = param.receives().ok_or_else(|| {
            format!(
                "a flow cannot set parameter `{name}`: its type must be unipolar, bipolar, on_off, selector or duration"
            )
        })?;
        Ok(receives)
    }

    /// Checks that a selector goes to one of the same size, or that has all the
    /// positions that a node chooses. `given` is the number of positions, and
    /// whether a node chooses them.
    fn check_positions(&self, flow: &RawFlow, given: Option<(u8, bool)>) -> Result<(), String> {
        let target = self.target(flow);
        let (own, what) = match target {
            Target::Output(_) => return Ok(()),
            Target::Signal(name) => (self.signals[name].positions, "positions"),
            Target::Param(name) => {
                let param = self.params.get(name);
                (param.and_then(Param::positions), "options")
            }
        };
        let (Some(own), Some((given, chosen))) = (own, given) else {
            return Ok(());
        };
        if chosen && given > own {
            return Err(format!(
                "{target} has {own} {what}, from 0 to {}, but it receives the position {}",
                own - 1,
                given - 1
            ));
        }
        if !chosen
            && given != own
            && let Some(from) = flow.from()
            && let Ok(port) = self.source(from)
        {
            return Err(format!(
                "{target} has {own} {what}, but {} `{from}` has {given} positions",
                port.what
            ));
        }
        Ok(())
    }

    /// What a flow can read: an input or a signal.
    pub fn source(&self, name: &str) -> Result<Port, String> {
        let port = self.inputs.get(name).or_else(|| self.signals.get(name));
        port.copied().ok_or_else(|| {
            let or_signal = if self.signals.is_empty() {
                ""
            } else {
                " or signal"
            };
            format!("unknown input{or_signal} `{name}`")
        })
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
        let mut instance = |(place, flow): (usize, &'a RawFlow)| {
            let mut taps = self.taps.get(place).into_iter().flatten().cloned();
            let (mut through, mut uses) = (Vec::new(), Vec::new());
            let from = flow.from();
            let mut types = from
                .and_then(|from| self.source(from).ok())
                .map_or_else(TypeSet::default, |port| port.kind.carries());
            let mut positions = from
                .and_then(|from| self.source(from).ok())
                .and_then(|port| port.positions);
            // Nothing comes before an `lfo` that runs by itself.
            through.extend(taps.next().filter(|_| from.is_some()).map(Node::Tap));
            for raw in &flow.through {
                let mut raw = raw.clone();
                let found = scope.resolve(raw.get_mut(), problems)?;
                let position = through.len();
                uses.extend(found.into_iter().map(|(name, slot)| (name, position, slot)));
                let mut node = node::parse(raw, problems)?.1;
                node.connect(types, |name| self.source(name)).ok()?;
                types = node.output(types);
                positions = node.take_positions(positions);
                through.push(node);
                through.extend(taps.next().map(Node::Tap));
            }
            Some(Instance {
                from,
                through,
                uses,
                to: self.target(flow),
            })
        };
        let flows = self.flows.iter().enumerate();
        flows.filter_map(&mut instance).collect()
    }

    pub fn with_taps(mut self, taps: &[Vec<Tap>]) -> Self {
        self.taps = taps.to_vec();
        self
    }

    /// Where each flow ends.
    pub fn targets(&self) -> impl Iterator<Item = Target<'_>> {
        self.flows.iter().map(|flow| self.target(flow))
    }

    /// How many nodes each flow has.
    pub fn lengths(&self) -> impl Iterator<Item = usize> {
        self.flows.iter().map(|flow| flow.through.len())
    }
}
