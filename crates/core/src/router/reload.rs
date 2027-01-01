//! Replaces a router by another one while playing: the scene, the positions of
//! the controls and the clock are kept.
//!
//! What a control does may have changed, so where it is matters more than what
//! it had given. The last event of each control goes through the new
//! configuration, in the order in which they moved, and nothing is sent. An
//! encoder, a toggle or a node that goes to its next position has none of its own:
//! the new one takes it from the flow that had the same place.

use super::{
    ControlMessage, Encoder, Event, Flow, Flows, Kind, Message, Origin, PortId, RealTime, Router,
    Selector, Signal, Value, set, value,
};
use crate::config::{Config, Input, Node};

/// Where the controls are, and which one moved last.
#[derive(Debug)]
pub(super) struct Positions {
    controls: Vec<Position>,
    /// Those of the groups of buttons.
    selectors: Vec<Position>,
    /// How many movements there have been.
    count: u64,
}

#[derive(Debug)]
struct Position {
    /// The device, or the group of buttons.
    input: PortId,
    /// For a control of a MIDI input.
    control: Option<(u8, ControlMessage)>,
    reading: Option<Reading>,
    /// Its rank among the movements.
    moved: u64,
    /// Its device has been unplugged since. What it controls stays where it was,
    /// but the control may have moved.
    gone: bool,
}

#[derive(Clone, Debug)]
pub(super) enum Reading {
    Message(Message),
    Raw(u16),
    /// The router knows its state.
    Switch,
    Position(u8),
}

impl Position {
    const fn new(input: PortId, control: Option<(u8, ControlMessage)>) -> Self {
        Self {
            input,
            control,
            reading: None,
            moved: 0,
            gone: false,
        }
    }
}

impl Positions {
    pub fn new(config: &Config) -> Self {
        let inputs = &config.hardware.inputs;
        let place = |name: &str| inputs.keys().position(|other| other == name);
        let mut controls = Vec::new();
        for (index, input) in inputs.values().enumerate() {
            let position = match input {
                Input::Control {
                    source,
                    channel,
                    message,
                    relative: None,
                    ..
                } => place(source)
                    .map(|source| Position::new(PortId(source), Some((*channel, *message)))),
                Input::Adc { .. } | Input::Switch { .. } => {
                    Some(Position::new(PortId(index), None))
                }
                Input::Control { .. }
                | Input::Midi { .. }
                | Input::Din { .. }
                | Input::Encoder { .. } => None,
            };
            controls.extend(position);
        }
        let groups = 0..config.setup.selectors.len();
        Self {
            controls,
            selectors: groups
                .map(|group| Position::new(PortId(inputs.len() + group), None))
                .collect(),
            count: 0,
        }
    }

    /// The place of an input that has a position, or of a group of buttons.
    pub fn find(&self, input: PortId, control: Option<(u8, ControlMessage)>) -> Option<usize> {
        let mut all = self.controls.iter().chain(&self.selectors);
        all.position(|position| position.input == input && position.control == control)
    }

    /// Where it is. `None` if nothing tells it.
    pub fn reading(&self, place: usize) -> Option<&Reading> {
        let mut all = self.controls.iter().chain(&self.selectors);
        let position = all.nth(place).filter(|position| !position.gone)?;
        position.reading.as_ref()
    }

    /// A message of a MIDI input.
    pub fn receive(&mut self, input: PortId, message: &Message) {
        // The pressure of a key is not a position.
        if matches!(message, Message::PolyPressure { .. }) {
            return;
        }
        let count = &mut self.count;
        for position in &mut self.controls {
            if position.input == input
                && let Some((channel, control)) = position.control
                && message.channel() == Some(channel)
                && control.includes(message)
            {
                *count += 1;
                position.moved = *count;
                position.gone = false;
                position.reading = Some(Reading::Message(message.clone()));
            }
        }
    }

    /// The device of `input` is unplugged.
    pub fn unplug(&mut self, input: PortId) {
        let controls = self.controls.iter_mut();
        for position in controls.filter(|position| position.input == input) {
            position.gone = true;
        }
    }

    /// A reading of a potentiometer.
    pub fn read(&mut self, input: PortId, raw: u16) {
        self.set(input, Reading::Raw(raw));
    }

    /// A switch has changed.
    pub fn switch(&mut self, input: PortId) {
        self.set(input, Reading::Switch);
    }

    fn set(&mut self, input: PortId, reading: Reading) {
        let mut controls = self.controls.iter_mut();
        if let Some(position) = controls.find(|position| position.input == input) {
            self.count += 1;
            position.moved = self.count;
            position.reading = Some(reading);
        }
    }

    /// The groups of buttons in which one has just been pressed.
    pub fn select(&mut self, selectors: &[Selector]) {
        for (position, selector) in self.selectors.iter_mut().zip(selectors) {
            if let Some(pressed) = selector.pressed {
                self.count += 1;
                position.moved = self.count;
                position.reading = Some(Reading::Position(pressed));
            }
        }
    }
}

/// What an [`Origin`] reads, whatever the configuration.
type Identity<'a> = (&'a str, Option<(u8, ControlMessage)>);

/// A flow and the one that had the same place, with their live settings that
/// had the same one.
struct Pair {
    new: usize,
    old: usize,
    live: Vec<(usize, usize)>,
}

impl Origin {
    /// Whether what it gives depends on more than the position of its control.
    pub const fn is_by_hand(&self) -> bool {
        self.encoder.is_some() || self.toggle.is_some()
    }

    /// Takes the position of another encoder, or the state of another toggle,
    /// if somebody has moved it. Returns what it gives.
    fn resume(&mut self, other: &Self) -> Option<Signal<'static>> {
        if !other.moved {
            return None;
        }
        if let (Some(on), Some(other)) = (&mut self.toggle, other.toggle) {
            *on = other;
            self.moved = true;
            return Some(Signal::OnOff(*on));
        }
        match (&mut self.encoder, &other.encoder) {
            (Some(own), Some(Encoder { bipolar, value, .. })) => {
                match (self.positions, other.positions) {
                    (Some(positions), Some(_)) => {
                        self.state = other.state.map(|state| state.min(positions - 1));
                    }
                    (None, None) if own.bipolar == *bipolar => own.value = *value,
                    _ => return None,
                }
            }
            _ => return None,
        }
        self.moved = true;
        self.settle()
    }
}

impl Flow {
    /// Takes the positions of the encoders and the states of the toggles.
    fn resume(&mut self, other: &Self, live: &[(usize, usize)]) {
        if let Some(signal) = self.origin.resume(&other.origin)
            && let Some(combined) = &mut self.combined
        {
            combined.first = value(&signal);
        }
        self.resume_next(other);
        for (new, old) in live {
            let live = &mut self.live[*new];
            if let Some(signal) = live.origin.resume(&other.live[*old].origin) {
                let node = &mut self.through[live.node];
                set(node, live.slot, live.options.as_deref(), signal);
            }
        }
        self.update_ends();
    }

    /// Takes the position that the presses have led to.
    fn resume_next(&mut self, other: &Self) {
        let find = |flow: &Self| {
            let mut nodes = flow.through.iter();
            nodes.find_map(|node| match node {
                Node::ToSelector {
                    positions,
                    next: true,
                    memory,
                } => Some((*positions, memory.last())),
                _ => None,
            })
        };
        let (Some((positions, _)), Some((_, Some(last)))) = (find(self), find(other)) else {
            return;
        };
        let nodes = self.through.iter().filter(|node| node.counts());
        for memory in nodes.filter_map(Node::memory) {
            memory.set_last(Some(last).filter(|last| *last < positions));
        }
        if let (Some(own), Some(other)) = (&mut self.combined, &other.combined) {
            own.first = own.first.or(other.first);
        }
    }

    /// Whether an encoder, a toggle or a node that goes to its next position takes
    /// part in it, and somebody has moved it.
    fn is_by_hand(&self) -> bool {
        let has_gone = |node: &Node| node.memory().is_some_and(|memory| memory.last().is_some());
        if self
            .through
            .iter()
            .any(|node| node.counts() && has_gone(node))
        {
            return true;
        }
        let live = self.live.iter().map(|live| &live.origin);
        live.chain([&self.origin])
            .any(|origin| origin.moved && origin.is_by_hand())
    }
}

impl Flows {
    /// The flows that set a variable, or the others.
    const fn all(&self, setters: bool) -> &Vec<Flow> {
        if setters { &self.setters } else { &self.list }
    }

    /// A control is where it was before: nothing is sent.
    fn replay(&mut self, input: PortId, event: Event<'_>) {
        let ignored: &mut dyn FnMut(PortId, &Message) = &mut |_, _| {};
        self.waiting.clear();
        // Which buttons are down. This is not a press.
        self.read_selectors(input, event);
        for trigger in &mut self.triggers {
            // It takes the position, but the scene does not change.
            let _ = trigger.selected(input, event, self.scene);
        }
        self.control_clock(input, event, ignored);
        self.set_variables(0, Some((input, (0, 0), event)));
        self.run(0, Some((input, (0, 0), event)), ignored);
        self.changed.clear();
        self.waiting.clear();
    }

    /// Gives the variables that an encoder or a toggle moved last their value.
    fn resume_variables(&mut self, old: &Self, pairs: &[Pair]) {
        self.changed.clear();
        for Pair { new, old: from, .. } in pairs {
            let setter = &mut self.setters[*new];
            let place = |setter: &Flow, first: usize| setter.to.0 - first;
            let last = &old.variables.list[place(&old.setters[*from], old.variables.first)];
            if last.mover != Some(*from) || !setter.is_by_hand() || setter.motion.is_some() {
                continue;
            }
            let variable = &mut self.variables.list[place(setter, self.variables.first)];
            variable.mover = Some(*new);
            // Its nodes must give their result, even if they already have.
            setter.changed = setter.through.len();
            if setter.set(variable, true) {
                self.changed.push((setter.to, Event::Set(variable.value)));
            }
        }
        self.set_variables(0, None);
        self.tell();
    }
}

impl Router {
    /// Hands over to `new`, made from another configuration: releases what is
    /// held, as [`Self::panic`] does, then gives `new` the time, the scene, the
    /// positions of the controls and the clock. `send` puts out messages for the
    /// outputs of `self`: these releases, and the settings of the scene that are new.
    ///
    /// What has the same name is the same thing in both. A scene that no longer
    /// exists gives way to the first one of `new`. A control sends its value the
    /// next time it moves.
    pub fn replace(&mut self, new: &mut Self, mut send: impl FnMut(PortId, &Message)) {
        let send: &mut dyn FnMut(PortId, &Message) = &mut send;
        self.release(send);
        new.flows.agenda.now = self.flows.agenda.now;
        let scene = self.flows.scene.map(|scene| &self.scenes[scene]);
        let scene = scene.and_then(|name| new.scenes.iter().position(|scene| scene == name));
        new.flows.scene = scene.or(new.flows.scene);
        new.flows.wake();
        for (place, name) in new.outputs.iter().enumerate() {
            if let Some(from) = self.output(name) {
                let tracker = &mut new.flows.tracker;
                tracker.resume(PortId(place), &self.flows.tracker, from);
            }
        }
        self.replace_clock(new, send);

        for motion in new.motions() {
            motion.sleep();
        }
        new.flows.silent = true;
        let list = pairs(self, new, false);
        for pair in &list {
            new.flows.list[pair.new].resume(&self.flows.list[pair.old], &pair.live);
        }
        let setters = pairs(self, new, true);
        for pair in &setters {
            let setter = &self.flows.setters[pair.old];
            new.flows.setters[pair.new].resume(setter, &pair.live);
        }
        self.replay(new);
        if let Some(old) = &self.stage
            && let Some(mut stage) = new.stage.take()
        {
            if identity(new, &stage.origin) == identity(self, &old.origin)
                && let Some(Signal::OnOff(on)) = stage.origin.resume(&old.origin)
            {
                stage.is_on = on;
            }
            new.stage = Some(stage);
        }
        new.flows.resume_variables(&self.flows, &setters);
        new.flows.silent = false;
        for pair in list {
            let last = self.flows.list[pair.old].combined.as_ref();
            if let (Some(own), Some(last)) = (&mut new.flows.list[pair.new].combined, last) {
                // Not to send it again.
                own.last.clone_from(&last.last);
            }
        }
        let active = new.flows.scene;
        let Flows {
            motions,
            setter_motions,
            list,
            setters,
            ..
        } = &mut new.flows;
        for (motions, flows) in [(motions, list), (setter_motions, setters)] {
            for motion in motions {
                let scene = flows[motion.flow].scene;
                if scene.is_none() || scene == active {
                    motion.wake();
                }
            }
        }
        self.send_new_settings(new, send);
    }

    /// The clock goes on, unless it comes from elsewhere. What no longer
    /// receives it stops.
    fn replace_clock(&mut self, new: &mut Self, send: &mut dyn FnMut(PortId, &Message)) {
        let source = |router: &Self| {
            let source = router.flows.tempo.source();
            source.map(|input| router.input_name(input).to_owned())
        };
        let same_source = source(self) == source(new);
        // Without its button, our own clock could never stop.
        let can_stop = new.flows.tempo.source().is_some() || new.flows.play.is_some();
        let goes_on = same_source && can_stop;
        let playing = self.flows.tempo.is_playing();
        for to in self.flows.tempo.to.iter().filter(|_| playing) {
            let is_new = |id: PortId| new.output_name(id) == self.output_name(*to);
            if !goes_on || !new.flows.tempo.to.iter().copied().any(is_new) {
                send(*to, &Message::RealTime(RealTime::Stop));
            }
        }
        let now = new.flows.agenda.now;
        if !goes_on {
            self.flows.tempo.stop();
        }
        if same_source {
            new.flows.tempo.resume(&mut self.flows.tempo, now);
        }
        let same = |new_origin: &Origin, old_origin: &Origin| {
            identity(new, new_origin) == identity(self, old_origin)
        };
        let old = self.flows.tempo_control.as_ref();
        let old = old.filter(|old| {
            let control = new.flows.tempo_control.as_ref();
            control.is_some_and(|control| same(&control.origin, &old.origin))
        });
        if let (Some(control), Some(old)) = (&mut new.flows.tempo_control, old)
            && let Some(position) = control.origin.resume(&old.origin).and_then(|s| s.number())
        {
            new.flows.tempo.set(control.beat(position.clamp(0.0, 1.0)));
        }
    }

    /// Puts the controls of `new` where they are here, in the order in which they
    /// moved.
    fn replay(&self, new: &mut Self) {
        let mut moved: Vec<(&Position, &str)> = Vec::new();
        for position in &self.positions.controls {
            moved.push((position, self.input_name(position.input)));
        }
        for (position, selector) in self.positions.selectors.iter().zip(&self.flows.selectors) {
            moved.push((position, &selector.name));
        }
        moved.retain(|(position, _)| position.reading.is_some());
        moved.sort_by_key(|(position, _)| position.moved);
        for (position, name) in &moved {
            match &position.reading {
                Some(Reading::Message(message)) => {
                    if let Some(input) = new.input(name)
                        && matches!(new.inputs[input.0].1, Kind::Midi)
                    {
                        new.positions.receive(input, message);
                        new.flows.replay(input, Event::Known(message));
                    }
                }
                Some(Reading::Raw(raw)) => {
                    if let Some(input) = new.input(name)
                        && let Kind::Adc { deadband, read } = &mut new.inputs[input.0].1
                    {
                        *read = true;
                        let event = Event::Raw {
                            raw: *raw,
                            deadband: *deadband,
                            first: true,
                        };
                        new.positions.read(input, *raw);
                        new.flows.replay(input, event);
                    }
                }
                Some(Reading::Switch) => {
                    if let Some(input) = new.input(name)
                        && let Kind::Switch(old) = &self.inputs[position.input.0].1
                        && let Kind::Switch(_) = &new.inputs[input.0].1
                    {
                        new.init_switch(input, old.is_closed());
                        if let Kind::Switch(switch) = &mut new.inputs[input.0].1 {
                            switch.resume(old);
                        }
                    }
                }
                Some(Reading::Position(position)) => {
                    let mut selectors = new.flows.selectors.iter();
                    if let Some(group) = selectors.position(|selector| selector.name == *name) {
                        let id = new.flows.selectors[group].id;
                        let event = Event::Set(Value::Position(*position));
                        new.flows.replay(id, event);
                        let own = &mut new.positions;
                        own.count += 1;
                        own.selectors[group].moved = own.count;
                        own.selectors[group].reading = Some(Reading::Position(*position));
                    }
                }
                None => {}
            }
        }
        for (position, name) in moved {
            if position.gone
                && let Some(input) = new.input(name)
            {
                let is_same = |device, control| device == input && control == position.control;
                new.flows
                    .forget(|origin| is_same(origin.device, message_of(origin)));
                for own in &mut new.positions.controls {
                    own.gone |= is_same(own.input, own.control);
                }
            }
        }
    }

    /// Sends the settings of the active scene that `new` has and that this one
    /// did not have.
    fn send_new_settings(&self, new: &mut Self, send: &mut dyn FnMut(PortId, &Message)) {
        for (place, name) in new.outputs.iter().enumerate() {
            let Some(output) = self.output(name) else {
                continue;
            };
            let last: Vec<&Message> = self.settings(output).collect();
            let next: Vec<&Message> = new.settings(PortId(place)).collect();
            let is_new = |message: &Message| {
                if !is_program(message) {
                    return !last.contains(&message);
                }
                // A bank does nothing without its program, and the other way
                // round.
                let whole = |all: &[&Message]| -> Vec<Message> {
                    let same = |m: &&&Message| is_program(m) && m.channel() == message.channel();
                    all.iter().filter(same).map(|m| (*m).clone()).collect()
                };
                whole(&last) != whole(&next)
            };
            let wanted = next.iter().filter(|message| is_new(message));
            let wanted: Vec<Message> = wanted.copied().cloned().collect();
            for message in &wanted {
                new.flows.tracker.mark(PortId(place), message);
                send(output, message);
            }
        }
    }

    /// What this output receives in the active scene.
    fn settings(&self, output: PortId) -> impl Iterator<Item = &Message> {
        let scene = self.flows.scene;
        let settings = self.flows.settings.iter().filter(move |settings| {
            settings.to == output && (settings.scene.is_none() || settings.scene == scene)
        });
        settings.flat_map(|settings| &settings.messages)
    }

    fn motions(&mut self) -> impl Iterator<Item = &mut crate::motion::Motion> {
        let motions = self.flows.motions.iter_mut();
        motions.chain(&mut self.flows.setter_motions)
    }
}

/// The program, and the two controllers that choose its bank.
const fn is_program(message: &Message) -> bool {
    matches!(
        message,
        Message::ProgramChange { .. } | Message::ControlChange { number: 0 | 32, .. }
    )
}

/// The message of a control of a MIDI input, with its channel.
pub(super) fn message_of(origin: &Origin) -> Option<(u8, ControlMessage)> {
    let (channel, message, _) = origin.control?;
    Some((channel, message))
}

fn identity<'a>(router: &'a Router, origin: &Origin) -> Identity<'a> {
    let place = origin.device.0;
    let selectors = router.inputs.len();
    let variables = router.flows.variables.first;
    let name = if place < selectors {
        router.inputs.get(place).map(|(name, _)| name)
    } else if place < variables {
        let selector = router.flows.selectors.get(place - selectors);
        selector.map(|selector| &selector.name)
    } else {
        let variable = router.flows.variables.list.get(place - variables);
        variable.map(|variable| &variable.name)
    };
    (name.map_or("", String::as_str), message_of(origin))
}

/// The flows of `new` that have the same place as one of `old`: the same scene,
/// the same control and the same destination. When several do, they follow the
/// same order. Either those that set a variable or the others.
fn pairs(old: &Router, new: &Router, setters: bool) -> Vec<Pair> {
    let place = |router: &'_ Router, flow: &Flow| {
        let scene = flow.scene.map(|scene| router.scenes[scene].clone());
        let (from, control) = identity(router, &flow.origin);
        let variables = &router.flows.variables;
        let variable = |id: PortId| variables.list[id.0 - variables.first].name.clone();
        let to = if setters {
            variable(flow.to)
        } else if let Some(relay) = flow.to.0.checked_sub(router.outputs.len()) {
            variable(router.flows.relays[relay].port)
        } else {
            router.outputs[flow.to.0].clone()
        };
        (scene, from.to_owned(), control, to)
    };
    let mut free: Vec<_> = old
        .flows
        .all(setters)
        .iter()
        .map(|f| Some(place(old, f)))
        .collect();
    let mut pairs = Vec::new();
    for (index, flow) in new.flows.all(setters).iter().enumerate() {
        let wanted = Some(place(new, flow));
        let Some(found) = free.iter().position(|other| *other == wanted) else {
            continue;
        };
        free[found] = None;
        let mut settings: Vec<_> = old.flows.all(setters)[found]
            .live
            .iter()
            .map(|live| Some((identity(old, &live.origin), live.slot)))
            .collect();
        let mut live = Vec::new();
        for (index, own) in flow.live.iter().enumerate() {
            let wanted = Some((identity(new, &own.origin), own.slot));
            if let Some(found) = settings.iter().position(|other| *other == wanted) {
                settings[found] = None;
                live.push((index, found));
            }
        }
        pairs.push(Pair {
            new: index,
            old: found,
            live,
        });
    }
    pairs
}
