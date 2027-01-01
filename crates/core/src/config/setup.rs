//! `setup.toml`: the routes, which connect the hardware through patches.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::time::Duration;

use serde::Deserialize;
use toml::{Spanned, Value};

use super::Library;
use super::fields::{Fields, Problem, Problems, RawTable, table};
use super::hardware::{ENCODER, Input, Names, Reads, result};
use super::node::{Adsr, Arpeggio, Node, Oscillation, Setting, Slot};
use super::params::{duration, number};
use super::patch::{Instance, Patch, Port, PortType, Target};
use super::send::{RawSend, Send, outputs, send};
use super::sent::{Sent, sent};
use crate::value::{self, Time};

/// What the engine runs: each flow of each patch, between two devices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setup {
    /// In the order they run.
    pub flows: Vec<Flow>,
    /// Those that set a variable instead of sending, each after those that set
    /// what it reads.
    pub setters: Vec<Setter>,
    /// What `setters` set.
    pub variables: Vec<Variable>,
    /// In the order they are sent: those that do not depend on the scene first.
    pub sends: Vec<Send>,
    /// Names of the scenes, in file order. Elsewhere, a scene is a position in
    /// this list.
    pub scenes: Vec<String>,
    /// The first active scene, if there are scenes.
    pub start: Option<usize>,
    /// Whether to start with the scene that was active last, rather than with
    /// `start`.
    pub resume: bool,
    /// The controls that change the scene.
    pub triggers: Vec<Trigger>,
    pub selectors: Vec<Selector>,
    /// Always there when a duration is a note value.
    pub clock: Option<Clock>,
    /// The routes in the order of the file, those of every scene first. The
    /// engine only needs their flows.
    pub routes: Vec<Route>,
}

/// A route, for those who look at the configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    /// `None` when it is always active.
    pub scene: Option<usize>,
    pub sends: Vec<Sent>,
}

/// What gives the tempo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clock {
    /// The duration of a beat, which is a quarter note. With `from`, until the
    /// clock is received.
    pub beat: Duration,
    /// Name of the input whose clock is followed.
    pub from: Option<String>,
    /// What sets the tempo while playing. Never with `from`.
    pub control: Option<TempoControl>,
    /// Names of the outputs that receive the clock, and no other clock.
    pub to: Vec<String>,
    /// Name of the input that sends Start and Stop in turn. Never with `from`.
    pub play: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TempoControl {
    /// Name of an input.
    pub from: String,
    /// The durations of a beat at both ends of its travel.
    pub out: [Duration; 2],
}

impl Setup {
    /// The flows that end with messages: those that send, and those that go to a
    /// `midi` signal.
    pub(super) fn with_messages(&self) -> impl Iterator<Item = &Flow> {
        let to_signal = self
            .setters
            .iter()
            .filter(|setter| self.variables[setter.variable] == Variable::Midi);
        self.flows
            .iter()
            .chain(to_signal.map(|setter| &setter.flow))
    }
}

impl Clock {
    /// 300 bpm.
    pub const SHORTEST_BEAT: Duration = Duration::from_millis(200);
    /// 20 bpm.
    pub const LONGEST_BEAT: Duration = Duration::from_secs(3);
}

/// Buttons that act together as a selector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selector {
    /// Used like the name of an input, and different from all of them.
    pub name: String,
    /// Names of inputs, with the position that each selects.
    pub buttons: Vec<(String, u8)>,
}

/// A control that changes the scene.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trigger {
    /// Name of an input or of a selector.
    pub control: String,
    /// The scene of each position of a selector, or the only one of a button.
    pub scenes: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    /// `None` when it is always active.
    pub scene: Option<usize>,
    /// `None` for a flow that begins with an `lfo`.
    pub from: Option<Control>,
    /// How many positions it has, if it is a selector.
    pub positions: Option<u8>,
    pub through: Vec<Node>,
    /// The settings of `through` that follow a control, and the other inputs
    /// that its nodes combine.
    pub live: Vec<Live>,
    pub to: String,
}

impl Flow {
    fn needs_tempo(&self) -> bool {
        let options = self.live.iter().filter_map(|live| live.options.as_ref());
        let is_beats = |setting: &Setting| matches!(setting, Setting::Duration(Time::Beats(_)));
        options.flatten().any(is_beats)
            || self.through.iter().any(|node| {
                let is_beats = |time: &Time| matches!(time, Time::Beats(_));
                match node {
                    Node::Delay { time } | Node::Smooth { time, .. } => is_beats(time),
                    Node::Arpeggiator(Arpeggio { step, .. }) => is_beats(step),
                    Node::Lfo(Oscillation { period, .. }) => is_beats(period),
                    Node::Envelope(Adsr {
                        attack,
                        decay,
                        release,
                        ..
                    }) => [attack, decay, release].into_iter().any(is_beats),
                    _ => false,
                }
            })
    }

    /// Whether `pickup` on the input `name` has an effect here. A calculation
    /// also depends on other controls, which have no reason to wait, and `smooth`
    /// does not jump.
    pub(super) fn picks_up(&self, name: &str) -> bool {
        matches!(&self.from, Some(Control::Input(from)) if from == name)
            && !self
                .through
                .iter()
                .any(|n| n.is_combined() || matches!(n, Node::Smooth { .. }))
            && self.through.iter().any(|n| matches!(n, Node::ToCc { .. }))
    }
}

/// A flow that sets a variable.
#[derive(Clone, Debug, PartialEq)]
pub struct Setter {
    /// A position in [`Setup::variables`].
    pub variable: usize,
    /// Its `to` is the name of the variable in the patch.
    pub flow: Flow,
}

/// A value that flows set inside a patch, for one route.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Variable {
    /// A parameter, with its value at startup.
    Param(value::Value),
    /// A signal, which has no value before a flow gives it one. This one only
    /// says its type.
    Signal(value::Value),
    /// A signal that carries messages, and has no value.
    Midi,
}

/// What a flow or a setting follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    /// Name of an input or of a selector.
    Input(String),
    /// What flows set: a position in [`Setup::variables`].
    Variable(usize),
}

/// A setting that follows a control. Until the control moves, it keeps the
/// value it has in the node.
#[derive(Clone, Debug, PartialEq)]
pub struct Live {
    pub control: Control,
    /// Position of the node in the flow.
    pub node: usize,
    pub slot: Slot,
    /// For a selector, what each position gives.
    pub options: Option<Vec<Setting>>,
    /// The number or position that an encoder starts from. For a control with
    /// `toggle`, on from 0.5.
    pub start: f64,
}

/// More positions than this are hard to aim at with a potentiometer, and too
/// close to the noise of its readings.
const ADC_POSITIONS: u8 = 16;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSetup {
    start: Option<Spanned<String>>,
    resume: Option<Spanned<bool>>,
    clock: Option<Spanned<RawTable>>,
    #[serde(default)]
    selectors: BTreeMap<Spanned<String>, Spanned<RawTable>>,
    #[serde(default)]
    controls: RawControls,
    #[serde(default)]
    routes: Vec<Spanned<RawRoute>>,
    #[serde(default)]
    send: Vec<Spanned<RawSend>>,
    #[serde(default)]
    scenes: BTreeMap<Spanned<String>, RawScene>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawControls {
    scene: Option<Spanned<RawTable>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawScene {
    #[serde(default)]
    routes: Vec<Spanned<RawRoute>>,
    #[serde(default)]
    send: Vec<Spanned<RawSend>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRoute {
    r#use: Option<Spanned<String>>,
    from: Option<Spanned<Value>>,
    to: Option<Spanned<Value>>,
    inputs: Option<Spanned<RawTable>>,
    outputs: Option<Spanned<RawTable>>,
    #[serde(default)]
    params: RawTable,
}

/// `names` is `None` when `hardware.toml` could not be read: the checks that
/// depend on it are then skipped.
pub(super) fn parse(
    text: &str,
    names: Option<&Names>,
    library: &mut Library,
    problems: &mut Problems,
) -> Option<Setup> {
    let raw: RawSetup = super::deserialize(text, problems)?;
    let selector_names: Vec<_> = raw.selectors.keys().cloned().collect();
    let selectors: BTreeMap<String, Option<Selector>> = raw
        .selectors
        .into_iter()
        .map(|(name, buttons)| {
            let selector = group(&name, buttons, &selector_names, names, problems);
            (name.into_inner(), selector)
        })
        .collect();
    let sources = Sources {
        names,
        selectors: &selectors,
    };

    let mut scenes: Vec<_> = raw.scenes.into_iter().collect();
    scenes.sort_by_key(|(name, _)| name.span().start);
    match (&raw.start, scenes.first()) {
        (Some(start), _) if !scenes.iter().any(|(name, _)| name == start) => problems.add(
            start.span(),
            format!("start: unknown scene `{}`", start.get_ref()),
        ),
        (None, Some((name, _))) => problems.add(
            name.span(),
            format!(
                "scene `{}`: `start` must name the first scene",
                name.get_ref()
            ),
        ),
        (None, None) if raw.routes.is_empty() => problems.errors.push(Problem {
            span: None,
            reason: "no route".into(),
        }),
        _ => {}
    }
    if let Some(resume) = &raw.resume
        && *resume.get_ref()
        && scenes.is_empty()
    {
        problems.warn(resume.span(), "`resume` has no effect: there is no scene");
    }
    for (name, _) in &scenes {
        if [FROM, SCENES].contains(&name.get_ref().as_str()) {
            let reason = format!("a scene cannot be called `{}`", name.get_ref());
            problems.add(name.span(), reason);
        }
    }
    let position = |name: &str| scenes.iter().position(|(n, _)| n.get_ref() == name);
    let start = raw.start.and_then(|start| position(start.get_ref()));
    let triggers = raw.controls.scene.map_or_else(Vec::new, |control| {
        triggers(control, &position, sources, problems)
    });
    for (i, (name, _)) in scenes.iter().enumerate() {
        if start != Some(i) && !triggers.iter().any(|trigger| trigger.scenes.contains(&i)) {
            let reason = format!(
                "scene `{}` is never used: no control selects it",
                name.get_ref()
            );
            problems.warn(name.span(), reason);
        }
    }

    // The routes that are always active run first.
    let mut routes: Vec<_> = raw.routes.into_iter().map(|route| (None, route)).collect();
    let common = raw.send.into_iter();
    let mut sends: Vec<Send> = common
        .flat_map(|raw| send(None, raw, names, problems))
        .collect();
    let mut scene_names = Vec::new();
    for (i, (name, scene)) in scenes.into_iter().enumerate() {
        if scene.routes.is_empty() && scene.send.is_empty() {
            let reason = format!("scene `{}`: no route and no `send`", name.get_ref());
            problems.add(name.span(), reason);
        }
        for raw in scene.send {
            sends.extend(send(Some((i, name.get_ref())), raw, names, problems));
        }
        routes.extend(scene.routes.into_iter().map(|route| (Some(i), route)));
        scene_names.push(name.into_inner());
    }
    let mut all = Setup::default();
    let has_clock = raw.clock.is_some();
    let clock_span = raw.clock.as_ref().map(Spanned::span);
    let clock = raw.clock.and_then(|table| clock(table, sources, problems));
    let mut follows_tempo = false;
    for (scene, raw) in routes {
        let span = raw.span();
        let known = (all.flows.len(), all.setters.len(), all.variables.len());
        route(scene, raw, sources, library, &mut all, problems);
        let setters = all.setters[known.1..].iter().map(|setter| &setter.flow);
        let needs_tempo = all.flows[known.0..]
            .iter()
            .chain(setters)
            .any(Flow::needs_tempo)
            || all.variables[known.2..].iter().any(|value| {
                matches!(
                    value,
                    Variable::Param(value::Value::Duration(Time::Beats(_)))
                )
            });
        follows_tempo |= needs_tempo;
        if needs_tempo && !has_clock {
            let reason =
                "this route uses note values, such as \"1/8\": they need a tempo, in `[clock]`";
            problems.add(span, reason);
        }
    }
    if let Some(span) = clock_span
        && !follows_tempo
        && clock.as_ref().is_some_and(|clock| clock.to.is_empty())
        && problems.errors.is_empty()
    {
        let reason = "`[clock]` has no effect: it has no `to`, and no duration is a note value, such as \"1/8\"";
        problems.warn(span, reason);
    }
    for name in selector_names {
        let used = |control: &String| control == name.get_ref();
        let follows = |control: &Control| matches!(control, Control::Input(name) if used(name));
        let in_flow = |flow: &Flow| {
            let mut live = flow.live.iter();
            flow.from.as_ref().is_some_and(follows) || live.any(|live| follows(&live.control))
        };
        let setters = all.setters.iter().map(|setter| &setter.flow);
        // A route with an error has no flow.
        if problems.errors.is_empty()
            && !all.flows.iter().chain(setters).any(in_flow)
            && !triggers.iter().any(|trigger| used(&trigger.control))
        {
            let reason = format!("selector `{}` is never used", name.get_ref());
            problems.warn(name.span(), reason);
        }
    }
    Some(Setup {
        sends,
        scenes: scene_names,
        start,
        resume: raw.resume.is_some_and(Spanned::into_inner),
        triggers,
        selectors: selectors.into_values().flatten().collect(),
        clock,
        ..all
    })
}

/// The tempo and what receives the clock, in `[clock]`.
fn clock(table: Spanned<RawTable>, sources: Sources, problems: &mut Problems) -> Option<Clock> {
    let span = table.span();
    let owner = "`[clock]`";
    let mut fields = Fields::new(table.into_inner(), span, owner.into(), problems);
    let from = fields.optional("from");
    let from = fields.string("from", from);
    let to = fields.optional("to");
    let to = to.map_or_else(Vec::new, |to| outputs(&to, sources.names, &mut fields));
    let play_span = fields.span_of("play");
    let play = fields.optional("play");
    let play = fields.string("play", play);
    if let Some(span) = play_span {
        if from.is_some() {
            let reason = "`play` cannot be used with `from`: the device that gives the clock also starts and stops it";
            fields.error(span, reason);
        } else if to.is_empty() {
            fields.warn(span, "`play` has no effect without `to`");
        }
    }
    let raw = fields.required("tempo");
    let mut control = None;
    let beat = match raw {
        Some(raw) if raw.get_ref().is_table() => {
            if from.is_some() {
                let reason =
                    "`tempo` cannot follow a control with `from`: the device gives the tempo";
                fields.error(raw.span(), reason);
            }
            let problems = fields.finish();
            control = tempo_control(raw, sources, problems);
            control.as_ref().map(|(_, beat)| *beat)
        }
        raw => {
            let beat = raw.and_then(|raw| tempo("tempo", &raw, &mut fields));
            fields.finish();
            beat
        }
    };
    for (name, kind) in [(&from, PortType::Midi), (&play, PortType::OnOff)] {
        if let Some(name) = name {
            check_source(
                owner,
                (kind, None),
                "input",
                (name.get_ref(), find_input(sources, name.get_ref())),
                name.span(),
                problems,
            );
        }
    }
    Some(Clock {
        beat: beat?,
        from: from.map(Spanned::into_inner),
        control: control.map(|(control, _)| control),
        to,
        play: play.map(Spanned::into_inner),
    })
}

/// A `tempo` that a control sets, and the one that it has before.
fn tempo_control(
    raw: Spanned<Value>,
    sources: Sources,
    problems: &mut Problems,
) -> Option<(TempoControl, Duration)> {
    let span = raw.span();
    let owner = "`tempo` of `[clock]`";
    let mut fields = Fields::new(table(raw, owner, problems)?, span, owner.into(), problems);
    let from = fields.required("from");
    let from = fields.string("from", from);
    let out = fields.required("out").and_then(|out| {
        let ends = match out.get_ref().as_array().map(Vec::as_slice) {
            Some([first, last]) => beat(first).zip(beat(last)),
            _ => None,
        };
        if ends.is_none() {
            let reason =
                "`out` must be two tempos from 20 to 300 bpm, such as [\"60bpm\", \"180bpm\"]";
            fields.error(out.span(), reason);
        }
        ends
    });
    let default = fields.required("default");
    let default = default.and_then(|default| tempo("default", &default, &mut fields));
    let problems = fields.finish();
    let from = from?;
    check_source(
        owner,
        (PortType::Unipolar, None),
        "input",
        (from.get_ref(), find_input(sources, from.get_ref())),
        from.span(),
        problems,
    );
    let (first, last) = out?;
    let control = TempoControl {
        from: from.into_inner(),
        out: [first, last],
    };
    Some((control, default?))
}

fn tempo(key: &str, value: &Spanned<Value>, fields: &mut Fields) -> Option<Duration> {
    let beat = beat(value.get_ref());
    if beat.is_none() {
        let reason = format!("`{key}` must be from 20 to 300 bpm, such as \"120bpm\"");
        fields.error(value.span(), reason);
    }
    beat
}

/// The duration of a beat at this tempo.
fn beat(value: &Value) -> Option<Duration> {
    match duration(value) {
        Ok(Time::Fixed(beat)) => {
            let limits = Clock::SHORTEST_BEAT..=Clock::LONGEST_BEAT;
            limits.contains(&beat).then_some(beat)
        }
        _ => None,
    }
}

/// A group of `[selectors]`: the position that each button selects.
fn group(
    name: &Spanned<String>,
    buttons: Spanned<RawTable>,
    selectors: &[Spanned<String>],
    names: Option<&Names>,
    problems: &mut Problems,
) -> Option<Selector> {
    let before = problems.errors.len();
    let owner = format!("selector `{}`", name.get_ref());
    if names.is_some_and(|names| names.inputs.contains_key(name.get_ref())) {
        let reason = format!("{owner}: an input of hardware.toml already has this name");
        problems.add(name.span(), reason);
    }
    if buttons.get_ref().is_empty() {
        problems.add(buttons.span(), format!("{owner}: it has no button"));
    }
    let hardware = Sources {
        names,
        selectors: &BTreeMap::new(),
    };
    let mut positions = Vec::new();
    for (button, position) in buttons.into_inner() {
        if selectors.contains(&button) {
            let reason = format!(
                "{owner}: `{}` is a selector, not a button",
                button.get_ref()
            );
            problems.add(button.span(), reason);
            continue;
        }
        check_source(
            &owner,
            (PortType::OnOff, None),
            "input",
            (button.get_ref(), find_input(hardware, button.get_ref())),
            button.span(),
            problems,
        );
        let number = position.get_ref().as_integer().filter(|n| *n < 128);
        match number.and_then(|n| u8::try_from(n).ok()) {
            Some(number) => positions.push((button.into_inner(), number)),
            None => problems.add(
                position.span(),
                format!(
                    "{owner}: `{}` must be a position, from 0 to 127",
                    button.get_ref()
                ),
            ),
        }
    }
    (problems.errors.len() == before).then(|| Selector {
        name: name.get_ref().clone(),
        buttons: positions,
    })
}

/// The keys of a `scene` control that is a selector.
const FROM: &str = "from";
const SCENES: &str = "scenes";

/// `scene` in `[controls]`: either a selector and the scene of each of its
/// positions, or a button for each scene.
fn triggers(
    control: Spanned<RawTable>,
    position: &dyn Fn(&str) -> Option<usize>,
    sources: Sources,
    problems: &mut Problems,
) -> Vec<Trigger> {
    let span = control.span();
    let table = control.into_inner();
    let owner = "control `scene`";
    if table.is_empty() {
        problems.add(span, format!("{owner}: it selects no scene"));
        return Vec::new();
    }
    if table
        .keys()
        .any(|key| [FROM, SCENES].contains(&key.get_ref().as_str()))
    {
        return selector(
            Fields::new(table, span, owner.into(), problems),
            position,
            sources,
        )
        .into_iter()
        .collect();
    }

    let mut triggers: Vec<Trigger> = Vec::new();
    for (scene, button) in table {
        let Some(target) = position(scene.get_ref()) else {
            let reason = format!("{owner}: unknown scene `{}`", scene.get_ref());
            problems.add(scene.span(), reason);
            continue;
        };
        let Some(name) = button.get_ref().as_str() else {
            let reason = format!(
                "{owner}: `{}` must be the name of an input",
                scene.get_ref()
            );
            problems.add(button.span(), reason);
            continue;
        };
        if triggers.iter().any(|trigger| trigger.control == name) {
            let reason = format!("{owner}: `{name}` cannot select two scenes");
            problems.add(button.span(), reason);
            continue;
        }
        check_source(
            &format!("{owner}, scene `{}`,", scene.get_ref()),
            (PortType::OnOff, None),
            "input",
            (name, find_input(sources, name)),
            button.span(),
            problems,
        );
        triggers.push(Trigger {
            control: name.to_owned(),
            scenes: vec![target],
        });
    }
    triggers
}

fn selector(
    mut fields: Fields,
    position: &dyn Fn(&str) -> Option<usize>,
    sources: Sources,
) -> Option<Trigger> {
    let from = fields.required(FROM);
    let from = fields.string(FROM, from);
    let list = fields.required(SCENES);
    let mut scenes = Vec::new();
    if let Some(list) = list {
        let items: Option<Vec<&str>> = list
            .get_ref()
            .as_array()
            .filter(|items| (2..=128).contains(&items.len()))
            .and_then(|items| items.iter().map(Value::as_str).collect());
        match items {
            None => fields.error(list.span(), "`scenes` must be a list of 2 to 128 scenes"),
            // The same scene may have several positions.
            Some(items) => {
                for name in items {
                    match position(name) {
                        Some(scene) => scenes.push(scene),
                        None => fields.error(list.span(), format!("unknown scene `{name}`")),
                    }
                }
            }
        }
    }
    let owner = fields.owner().to_owned();
    let problems = fields.finish();
    let from = from?;
    check_source(
        &owner,
        (PortType::Selector, scenes.len().try_into().ok()),
        "input",
        (from.get_ref(), find_input(sources, from.get_ref())),
        from.span(),
        problems,
    );
    Some(Trigger {
        control: from.into_inner(),
        scenes,
    })
}

/// Adds the flows of a route to those of `all`.
fn route(
    scene: Option<usize>,
    raw: Spanned<RawRoute>,
    sources: Sources,
    library: &mut Library,
    all: &mut Setup,
    problems: &mut Problems,
) {
    let span = raw.span();
    let raw = raw.into_inner();
    let (name, name_span) = raw.r#use.map_or_else(
        || ("thru".into(), span.clone()),
        |name| (name.get_ref().clone(), name.span()),
    );
    let patch = match library.get(&name) {
        Ok(Some(patch)) => patch,
        Ok(None) => return,
        Err(reason) => {
            problems.add(name_span, reason);
            return;
        }
    };

    let before = problems.errors.len();
    let mut ends = |side: &Side, ports, short, long| {
        let ends = Ends {
            side,
            patch: &name,
            ports,
            route: span.clone(),
        };
        ends.connect(short, long, problems)
    };
    let inputs = ends(
        &Side {
            what: "input",
            short: "from",
            long: "inputs",
            find: &|name| find_input(sources, name),
        },
        &patch.inputs,
        raw.from,
        raw.inputs,
    );
    let outputs = ends(
        &Side {
            what: "output",
            short: "to",
            long: "outputs",
            find: &|name| find_output(sources.names, name),
        },
        &patch.outputs,
        raw.to,
        raw.outputs,
    );
    let (values, controls) = values(patch, &name, raw.params, sources, &span, problems);
    if problems.errors.len() > before {
        return;
    }

    let instances = in_order(patch.instantiate(&values, problems));
    single_controls(&instances, &inputs, &name, &span, problems);
    // Where the parameters and signals that a flow sets are in `all`. A flow
    // whose input is not connected leaves them as they are, and so does one that
    // comes from a signal without a flow.
    let mut set = BTreeMap::new();
    for flow in &instances {
        let has_source = flow.from.is_none_or(|from| {
            inputs.contains_key(from) || set.contains_key(&Target::Signal(from))
        });
        let start = match flow.to {
            Target::Output(_) => None,
            Target::Param(param) => patch.params[param]
                .start(&values[param])
                .map(Variable::Param),
            Target::Signal(signal) => {
                let rest = patch.signals[signal].kind.rest();
                Some(rest.map_or(Variable::Midi, Variable::Signal))
            }
        };
        if has_source
            && !set.contains_key(&flow.to)
            && let Some(start) = start
        {
            set.insert(flow.to, all.variables.len());
            all.variables.push(start);
        }
    }
    for target in set.keys() {
        if let Target::Param(param) = target
            && controls.contains_key(*param)
        {
            let reason = format!(
                "parameter `{param}` of patch `{name}` is set by a flow: it cannot also follow a control"
            );
            problems.add(span.clone(), reason);
        }
    }
    let is_set = |param: &str| set.contains_key(&Target::Param(param));
    for flow in &instances {
        for (node, zone) in flow.through.iter().enumerate() {
            let mut uses = flow.uses.iter().filter(|(_, place, _)| *place == node);
            // A control may close a zone while playing.
            if !uses.any(|(param, ..)| controls.contains_key(param) || is_set(param))
                && let Err(reason) = zone.check_zone()
            {
                problems.add(
                    span.clone(),
                    format!("node `split` of patch `{name}`: {reason}"),
                );
            }
        }
    }
    let live = |flow: &Instance| {
        let params = flow.uses.iter().filter_map(|(param, node, slot)| {
            let control = match set.get(&Target::Param(param)) {
                Some(place) => Control::Variable(*place),
                None => Control::Input(controls.get(param)?.clone()),
            };
            Some(Live {
                control,
                node: *node,
                slot: *slot,
                options: patch.params[param].options(*slot),
                start: values.get(param).and_then(start).unwrap_or(0.0),
            })
        });
        let nodes = flow.through.iter().enumerate();
        let operands = nodes.flat_map(|(node, n)| n.with().enumerate().map(move |o| (node, n, o)));
        // An optional input that is not connected stays unknown.
        let operands = operands.filter_map(|(node, n, (i, name))| {
            let control = match set.get(&Target::Signal(name)) {
                Some(place) => Control::Variable(*place),
                None => Control::Input(inputs.get(name)?.first()?.clone()),
            };
            Some(Live {
                control,
                node,
                slot: Slot::With(i),
                options: n.options(),
                start: 0.0,
            })
        });
        params.chain(operands).collect::<Vec<_>>()
    };
    let sent = sent(&instances, patch, |param| {
        controls.contains_key(param) || is_set(param)
    });
    let mut sends = Vec::new();
    let mut connected = false;
    for (mut flow, sent) in instances.into_iter().zip(sent) {
        // An optional port may be left unconnected.
        let sources: Vec<_> = match flow.from {
            Some(from) => match (set.get(&Target::Signal(from)), inputs.get(from)) {
                (Some(place), _) => vec![Some(Control::Variable(*place))],
                (None, Some(names)) => {
                    let names = names.iter().cloned();
                    names.map(|name| Some(Control::Input(name))).collect()
                }
                (None, None) => continue,
            },
            None => vec![None],
        };
        let live = live(&flow);
        // Every device of a list plays the same arpeggio or envelope.
        let id = all.flows.len() + all.setters.len();
        for node in &mut flow.through {
            match node {
                Node::Arpeggiator(settings) => settings.id = id,
                Node::Envelope(settings) => settings.id = id,
                Node::Smooth { id: own, .. } => *own = id,
                Node::Lfo(settings) => {
                    settings.id = id;
                    settings.by_keys = flow.from.is_some();
                }
                _ => {}
            }
        }
        let source = flow.from.and_then(|from| patch.source(from).ok());
        let instance = |from: &Option<Control>, to: &str| Flow {
            scene,
            from: from.clone(),
            positions: source.and_then(|port| port.positions),
            through: flow.through.clone(),
            live: live.clone(),
            to: to.to_owned(),
        };
        match flow.to {
            Target::Output(to) => {
                if outputs.contains_key(to) {
                    connected = true;
                    sent.into_iter().for_each(|sent| sent.add_to(&mut sends));
                }
                for to in outputs.get(to).into_iter().flatten() {
                    all.flows
                        .extend(sources.iter().map(|from| instance(from, to)));
                }
            }
            Target::Param(name) | Target::Signal(name) => {
                let variable = set[&flow.to];
                all.setters.extend(sources.iter().map(|from| Setter {
                    variable,
                    flow: instance(from, name),
                }));
            }
        }
    }
    if !connected {
        let reason = format!("no flow of patch `{name}` is connected at both ends");
        problems.add(span, reason);
    }
    all.routes.push(Route { scene, sends });
}

/// Where a control starts from, for the value of the parameter that it changes.
fn start(value: &Value) -> Option<f64> {
    let on = value.as_bool().map(|on| if on { 1.0 } else { 0.0 });
    on.or_else(|| number(value))
}

/// The flows that set a parameter or a signal first, each after those that set
/// what it reads, then the others in the order of the file. Nothing depends on
/// itself.
fn in_order(instances: Vec<Instance>) -> Vec<Instance> {
    let (mut setters, others): (Vec<_>, Vec<_>) =
        instances.into_iter().partition(|flow| !flow.to.is_output());
    let mut ordered = Vec::with_capacity(setters.len() + others.len());
    while !setters.is_empty() {
        let ready = setters
            .iter()
            .position(|flow| !setters.iter().any(|other| flow.reads(other.to)));
        ordered.push(setters.remove(ready.unwrap_or(0)));
    }
    ordered.extend(others);
    ordered
}

/// Values that are calculated together need one value for each input, so each
/// follows a single control.
fn single_controls(
    instances: &[Instance],
    inputs: &BTreeMap<String, Vec<String>>,
    patch: &str,
    route: &Range<usize>,
    problems: &mut Problems,
) {
    let combined: BTreeSet<&str> = instances
        .iter()
        .filter(|flow| flow.through.iter().any(Node::is_combined))
        .flat_map(|flow| {
            let with = flow.through.iter().flat_map(Node::with);
            // An envelope or an LFO can have several keyboards.
            let mut nodes = flow.through.iter();
            let shared = nodes
                .any(|node| matches!(node, Node::Envelope(_) | Node::Lfo(_) | Node::Smooth { .. }));
            with.chain(flow.from.filter(|_| !shared))
        })
        .collect();
    for name in combined {
        if inputs.get(name).is_some_and(|controls| controls.len() > 1) {
            let reason = format!(
                "input `{name}` of patch `{patch}` is combined with others: it can only be connected to one control"
            );
            problems.add(route.clone(), reason);
        }
    }
}

/// What can control a route.
#[derive(Clone, Copy)]
struct Sources<'a> {
    names: Option<&'a Names>,
    /// Those whose definition is wrong are `None`.
    selectors: &'a BTreeMap<String, Option<Selector>>,
}

/// What `hardware.toml` or `[selectors]` says of a name.
#[derive(Clone, Copy)]
enum Found {
    Unknown,
    /// `None` when its type is not known, because its definition is wrong.
    Known(Option<PortType>),
    /// A control message or an encoder, with the types that `as` accepts.
    Control(PortType, &'static [Reads]),
    /// A potentiometer declared as a selector.
    AdcSelector,
    /// A group of buttons, or a control whose nodes choose the position, with the
    /// highest one.
    Buttons(u8),
}

fn find_input(sources: Sources, name: &str) -> Found {
    if let Some(selector) = sources.selectors.get(name) {
        let positions = selector.iter().flat_map(|selector| &selector.buttons);
        return match positions.map(|(_, position)| *position).max() {
            Some(last) => Found::Buttons(last),
            None => Found::Known(None),
        };
    }
    let Some(names) = sources.names else {
        return Found::Known(None);
    };
    if let Some(Some(input)) = names.inputs.get(name)
        && let Some(nodes) = names.through.get(name)
    {
        match result(nodes, input.produces()) {
            (_, Some(last)) => return Found::Buttons(last),
            // It has as many positions as what it is connected to.
            (types, None) if PortType::of(types) == Some(PortType::Selector) => {}
            (types, None) => return Found::Known(PortType::of(types)),
        }
    }
    match names.inputs.get(name) {
        None => Found::Unknown,
        Some(Some(Input::Adc { selector: true, .. })) => Found::AdcSelector,
        Some(input) => {
            let types = input.as_ref().map(Input::produces);
            match (input, types.and_then(PortType::of)) {
                (
                    Some(Input::Control {
                        message, relative, ..
                    }),
                    Some(kind),
                ) => {
                    let allowed = match relative {
                        Some(_) => ENCODER,
                        None => message.allowed(),
                    };
                    Found::Control(kind, allowed)
                }
                (Some(Input::Encoder { .. }), Some(kind)) => Found::Control(kind, ENCODER),
                (_, kind) => Found::Known(kind),
            }
        }
    }
}

fn find_output(names: Option<&Names>, name: &str) -> Found {
    match names {
        Some(names) if !names.outputs.contains_key(name) => Found::Unknown,
        _ => Found::Known(Some(PortType::Midi)),
    }
}

/// How the inputs or the outputs of a route are written.
struct Side<'a> {
    what: &'static str,
    short: &'static str,
    long: &'static str,
    find: &'a dyn Fn(&str) -> Found,
}

struct Ends<'a> {
    side: &'a Side<'a>,
    patch: &'a str,
    ports: &'a BTreeMap<String, Port>,
    route: Range<usize>,
}

impl Ends<'_> {
    /// The devices connected to each port of the patch.
    fn connect(
        &self,
        short: Option<Spanned<Value>>,
        long: Option<Spanned<RawTable>>,
        problems: &mut Problems,
    ) -> BTreeMap<String, Vec<String>> {
        let Side {
            what,
            short: short_key,
            long: long_key,
            ..
        } = self.side;
        let patch = self.patch;
        let only = match self.ports.iter().next() {
            Some((name, _)) if self.ports.len() == 1 => Some(name),
            _ => None,
        };
        let mut connected = BTreeMap::new();
        match (short, long) {
            (Some(short), Some(_)) => {
                let reason = format!("`{short_key}` and `{long_key}` cannot be used together");
                problems.add(short.span(), reason);
                return connected;
            }
            (Some(short), None) => {
                let Some(name) = only else {
                    let reason = if self.ports.is_empty() {
                        format!("patch `{patch}` has no {what}: remove `{short_key}`")
                    } else {
                        format!("patch `{patch}` has several {what}s: use `{long_key}`")
                    };
                    problems.add(short.span(), reason);
                    return connected;
                };
                connected.insert(
                    name.clone(),
                    self.devices(short_key, name, &short, problems),
                );
            }
            (None, Some(long)) => {
                for (name, value) in long.into_inner() {
                    let port = name.get_ref();
                    if self.ports.contains_key(port) {
                        let devices = self.devices(port, port, &value, problems);
                        connected.insert(name.into_inner(), devices);
                    } else {
                        let reason = format!("patch `{patch}` has no {what} `{port}`");
                        problems.add(name.span(), reason);
                    }
                }
            }
            (None, None) => {}
        }
        for (name, port) in self.ports {
            if !port.optional && !connected.contains_key(name) {
                let reason = if only.is_some() {
                    format!("missing key `{short_key}`")
                } else {
                    format!("{what} `{name}` of patch `{patch}` is not connected")
                };
                problems.add(self.route.clone(), reason);
            }
        }
        connected
    }

    /// One name or a list of names. `key` is where they are written.
    fn devices(
        &self,
        key: &str,
        port: &str,
        value: &Spanned<Value>,
        problems: &mut Problems,
    ) -> Vec<String> {
        let what = self.side.what;
        let names: Option<Vec<String>> = match value.get_ref() {
            Value::String(name) => Some(vec![name.clone()]),
            Value::Array(items) if !items.is_empty() => items
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect(),
            _ => None,
        };
        let Some(names) = names else {
            let reason = format!("`{key}` must be the name of an {what} or a list of names");
            problems.add(value.span(), reason);
            return Vec::new();
        };
        for (i, name) in names.iter().enumerate() {
            if names[..i].contains(name) {
                problems.add(value.span(), format!("`{key}` contains `{name}` twice"));
                continue;
            }
            let Port {
                kind, positions, ..
            } = self.ports[port];
            let owner = format!("{what} `{port}` of patch `{}`", self.patch);
            check_source(
                &owner,
                (kind, positions),
                what,
                (name, (self.side.find)(name)),
                value.span(),
                problems,
            );
        }
        names
    }
}

/// Whether what `hardware.toml` says of `source` fits `owner`, which expects
/// a type and a number of positions.
fn check_source(
    owner: &str,
    (expected, positions): (PortType, Option<u8>),
    what: &str,
    (source, found): (&str, Found),
    span: Range<usize>,
    problems: &mut Problems,
) {
    let kind = match found {
        Found::Unknown => {
            problems.add(span, format!("unknown {what} `{source}`"));
            return;
        }
        Found::Known(None) => return,
        Found::Known(Some(kind)) | Found::Control(kind, _) => kind,
        Found::AdcSelector | Found::Buttons(_) => PortType::Selector,
    };
    if !expected.accepts(kind) {
        let reason = format!(
            "{owner} expects {}, but `{source}` is {}{}",
            expected.name(),
            kind.name(),
            match found {
                Found::Control(_, allowed)
                    if allowed.iter().any(|r| r.name() == expected.name()) =>
                {
                    ": `as` in hardware.toml changes it"
                }
                _ => "",
            }
        );
        problems.add(span, reason);
    } else if let Found::AdcSelector = found
        && let Some(positions) = positions.filter(|n| *n > ADC_POSITIONS)
    {
        let reason = format!(
            "{owner} has {positions} positions: more than {ADC_POSITIONS} are hard to reach with the potentiometer `{source}`"
        );
        problems.warn(span, reason);
    } else if let Found::Buttons(last) = found
        && let Some(positions) = positions.filter(|n| *n <= last)
    {
        let reason = format!(
            "{owner} has {positions} positions, from 0 to {}, but `{source}` selects {last}",
            positions - 1
        );
        problems.add(span, reason);
    }
}

/// A value for each parameter of the patch, and the control that some of them
/// follow.
fn values(
    patch: &Patch,
    name: &str,
    given: RawTable,
    sources: Sources,
    route: &Range<usize>,
    problems: &mut Problems,
) -> (BTreeMap<String, Value>, BTreeMap<String, String>) {
    let mut values = BTreeMap::new();
    let mut controls = BTreeMap::new();
    for (key, value) in given {
        let Some(param) = patch.params.get(key.get_ref()) else {
            let reason = format!("patch `{name}` has no parameter `{}`", key.get_ref());
            problems.add(key.span(), reason);
            continue;
        };
        let owner = format!("parameter `{}` of patch `{name}`", key.get_ref());
        // A parameter that can follow a control never has text as its value, so
        // this is the name of one.
        if let Some(control) = value.get_ref().as_str()
            && let Some(kind) = param.follows()
        {
            check_source(
                &owner,
                (kind, param.positions()),
                "input",
                (control, find_input(sources, control)),
                value.span(),
                problems,
            );
            controls.insert(key.into_inner(), control.to_owned());
            continue;
        }
        if let Err(expected) = param.check(value.get_ref()) {
            let control = match param.follows() {
                Some(_) => ", or the name of a control",
                None if value
                    .get_ref()
                    .as_str()
                    .is_some_and(|text| !matches!(find_input(sources, text), Found::Unknown)) =>
                {
                    ": it cannot follow a control"
                }
                None => "",
            };
            problems.add(value.span(), format!("{owner} must be {expected}{control}"));
        }
        values.insert(key.into_inner(), value.into_inner());
    }
    for (key, param) in &patch.params {
        if values.contains_key(key) {
            continue;
        }
        match &param.default {
            Some(default) => {
                values.insert(key.clone(), default.clone());
            }
            None => problems.add(
                route.clone(),
                format!("parameter `{key}` of patch `{name}` needs a value"),
            ),
        }
    }
    (values, controls)
}
