//! What the engine currently holds down on the outputs: notes, sustain pedals,
//! pitch bends and aftertouch. A note off is sent only when nothing holds the
//! note any more. Also the last value of each controller.

use crate::chains::Chains;
use crate::midi::Message;
use crate::router::PortId;

pub(crate) const SUSTAIN: u8 = 64;
const ALL_NOTES_OFF: u8 = 123;
/// The most note offs sent for one note. A drum machine may never send any, and
/// would otherwise cause an endless burst.
const MAX_STRIKES: u8 = 16;

/// The key or pedal that is held, as seen by one flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Source {
    pub input: PortId,
    pub flow: usize,
    /// Channel, and note or controller number, before the nodes.
    pub key: (u8, u8),
    /// Tells apart the steps of an `arpeggiator`, and the notes that a `delay`
    /// holds back if the same key is pressed again before they come out. 0 for
    /// all the others.
    pub press: u32,
}

/// A note on an output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    output: PortId,
    channel: u8,
    note: u8,
}

/// A message that belongs at 0 when nobody touches the control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spring {
    PitchBend,
    ChannelPressure,
}

impl Spring {
    pub const ALL: [Self; 2] = [Self::PitchBend, Self::ChannelPressure];

    /// With the value of the message.
    pub fn of(message: &Message) -> Option<(Self, i16)> {
        match *message {
            Message::PitchBend { value, .. } => Some((Self::PitchBend, value)),
            Message::ChannelPressure { value, .. } => Some((Self::ChannelPressure, value.into())),
            _ => None,
        }
    }

    const fn at_rest(self, channel: u8) -> Message {
        match self {
            Self::PitchBend => Message::PitchBend { channel, value: 0 },
            Self::ChannelPressure => Message::ChannelPressure { channel, value: 0 },
        }
    }
}

#[derive(Debug)]
pub(crate) struct Tracker {
    /// From this one, the outputs are signals of the patches.
    signals: usize,
    /// In the order they started.
    notes: Chains<(Target, Source)>,
    /// For each output, channel and note, in this order.
    targets: Vec<Sounding>,
    /// Pedals that are down: output, channel and what holds them.
    sustain: Chains<(PortId, u8, Source)>,
    /// For each output and channel, in this order, how many hold the pedal.
    pedals: Vec<u16>,
    /// For each output, channel and [`Spring`], in this order, what moved it
    /// last. `None` when it is at 0.
    bent: Vec<Option<Source>>,
    /// For each output, one bit per channel that received a message.
    used: Vec<u16>,
    controllers: Controllers,
    /// The last program sent for each output and channel, in this order.
    programs: Vec<Option<u8>>,
}

/// A note of an output.
#[derive(Clone, Copy, Debug, Default)]
struct Sounding {
    /// How many hold it.
    holders: u16,
    /// How many note ons it received.
    strikes: u8,
}

/// The last value sent for each output, channel and CC, in this order.
#[derive(Debug)]
struct Controllers(Vec<Option<u8>>);

impl Controllers {
    const PER_OUTPUT: usize = 16 * 128;

    fn place(output: PortId, channel: u8, number: u8) -> usize {
        output.index() * Self::PER_OUTPUT + usize::from(channel - 1) * 128 + usize::from(number)
    }

    fn set(&mut self, output: PortId, message: &Message) {
        if let Message::ControlChange {
            channel,
            number,
            value,
        } = *message
        {
            self.0[Self::place(output, channel, number)] = Some(value);
        }
    }
}

impl Sounding {
    /// Sends as many note offs as there were note ons: a synthesizer may have
    /// started a voice for each. Behind a signal, one of those from `signals`, the
    /// flows that read it do this.
    fn silence(
        &mut self,
        target: Target,
        signals: usize,
        velocity: u8,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        let strikes = std::mem::take(&mut self.strikes);
        let is_signal = target.output.index() >= signals;
        for _ in 0..if is_signal { strikes.min(1) } else { strikes } {
            send(target.output, &note_off(target, velocity));
        }
    }
}

impl Target {
    fn place(self) -> usize {
        Controllers::place(self.output, self.channel, self.note)
    }
}

impl Tracker {
    /// The signals come after the outputs.
    pub fn new(outputs: usize, signals: usize, flows: usize) -> Self {
        let (signals, outputs) = (outputs, outputs + signals);
        Self {
            signals,
            // Large enough not to grow while playing.
            notes: Chains::new(flows, 1024),
            targets: vec![Sounding::default(); outputs * Controllers::PER_OUTPUT],
            sustain: Chains::new(flows, 64.max(flows)),
            pedals: vec![0; outputs * 16],
            bent: vec![None; outputs * 16 * Spring::ALL.len()],
            used: vec![0; outputs],
            controllers: Controllers(vec![None; outputs * Controllers::PER_OUTPUT]),
            programs: vec![None; outputs * 16],
        }
    }

    /// Records a channel message that no control holds.
    pub fn mark(&mut self, output: PortId, message: &Message) {
        if let Some(channel) = message.channel() {
            self.used[output.index()] |= 1 << (channel - 1);
        }
        self.controllers.set(output, message);
        if let Message::ProgramChange { channel, number } = *message {
            self.programs[output.index() * 16 + usize::from(channel - 1)] = Some(number);
        }
    }

    /// The last program sent on a channel, if there is one.
    pub fn program(&self, output: PortId, channel: u8) -> Option<u8> {
        self.programs[output.index() * 16 + usize::from(channel - 1)]
    }

    /// The last value sent for a CC, if there is one.
    pub fn controller(&self, output: PortId, channel: u8, number: u8) -> Option<u8> {
        self.controllers.0[Controllers::place(output, channel, number)]
    }

    /// The device on this output may have been changed or switched off.
    pub fn forget_values(&mut self, output: PortId) {
        self.programs[output.index() * 16..][..16].fill(None);
        let start = Controllers::place(output, 1, 0);
        self.controllers.0[start..start + Controllers::PER_OUTPUT].fill(None);
    }

    /// Takes the last values that another one sent to `from`, which is the same
    /// output, and the channels that it used.
    pub fn resume(&mut self, output: PortId, other: &Self, from: PortId) {
        self.used[output.index()] = other.used[from.index()];
        let programs = &other.programs[from.index() * 16..][..16];
        self.programs[output.index() * 16..][..16].copy_from_slice(programs);
        let place = |output| Controllers::place(output, 1, 0);
        let values = &other.controllers.0[place(from)..][..Controllers::PER_OUTPUT];
        self.controllers.0[place(output)..][..Controllers::PER_OUTPUT].copy_from_slice(values);
    }

    /// Records a message about to be sent. `false` means it must not be sent.
    pub fn record(&mut self, output: PortId, source: Source, message: &Message) -> bool {
        self.mark(output, message);
        if let Some(channel) = message.channel()
            && let Some((spring, value)) = Spring::of(message)
        {
            let channel = output.index() * 16 + usize::from(channel - 1);
            let place = channel * Spring::ALL.len() + spring as usize;
            self.bent[place] = (value != 0).then_some(source);
        }
        match *message {
            Message::NoteOn { channel, note, .. } => {
                let held = (
                    Target {
                        output,
                        channel,
                        note,
                    },
                    source,
                );
                let target = &mut self.targets[held.0.place()];
                target.strikes = MAX_STRIKES.min(target.strikes + 1);
                // A repeated note on from the same key counts once.
                if !self.notes.of(source.flow).any(|(_, other)| *other == held) {
                    self.notes.push(source.flow, held);
                    target.holders += 1;
                }
            }
            Message::NoteOff { channel, note, .. } => {
                let target = Target {
                    output,
                    channel,
                    note,
                };
                let mut own = self.notes.of(source.flow);
                let found = own.find(|(_, held)| **held == (target, source));
                let found = found.map(|(id, _)| id);
                drop(own);
                let holders = &mut self.targets[target.place()].holders;
                if let Some(id) = found {
                    self.notes.remove(id);
                    *holders -= 1;
                }
                return *holders == 0;
            }
            Message::ControlChange {
                channel,
                number: SUSTAIN,
                value,
            } => {
                let pedal = (output, channel, source);
                let holders = &mut self.pedals[output.index() * 16 + usize::from(channel - 1)];
                self.sustain.remove_all(
                    Some(source.flow),
                    |held| *held == pedal,
                    |_| *holders -= 1,
                );
                if value >= 64 {
                    self.sustain.push(source.flow, pedal);
                    *holders += 1;
                }
            }
            _ => {}
        }
        true
    }

    /// The keys that hold notes.
    pub fn keys(&self) -> impl Iterator<Item = Source> {
        self.notes.iter().map(|(_, source)| *source)
    }

    /// The controls that hold pedals.
    pub fn pedals(&self) -> impl Iterator<Item = Source> {
        self.sustain.iter().map(|(.., source)| *source)
    }

    /// The controls that hold pitch bends or aftertouch.
    pub fn springs(&self) -> impl Iterator<Item = Source> {
        self.bent.iter().copied().flatten()
    }

    /// Whether this control holds a pedal.
    pub fn holds_pedal(&self, control: Source) -> bool {
        let mut own = self.sustain.of(control.flow);
        own.any(|(_, (.., source))| *source == control)
    }

    /// Whether this control holds a pedal, a pitch bend or an aftertouch.
    pub fn holds(&self, control: Source) -> bool {
        self.holds_pedal(control) || self.bent.contains(&Some(control))
    }

    /// Releases what `input` holds and nothing else holds.
    pub fn release(&mut self, input: PortId, send: &mut dyn FnMut(PortId, &Message)) {
        self.release_notes(None, |source| source.input == input, 0, send);
        self.release_pedals(None, |source| source.input == input, send);
        self.straighten(|_, source| source.input == input, send);
    }

    /// Sends 0 wherever `control` still holds a pitch bend or an aftertouch.
    pub fn release_spring(
        &mut self,
        spring: Spring,
        control: Source,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        self.straighten(|moved, source| (moved, source) == (spring, control), send);
    }

    fn straighten(
        &mut self,
        matches: impl Fn(Spring, Source) -> bool,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        for (output, channels) in self.bent.chunks_mut(16 * Spring::ALL.len()).enumerate() {
            for (channel, springs) in (1..=16).zip(channels.chunks_mut(Spring::ALL.len())) {
                for (spring, held) in Spring::ALL.into_iter().zip(springs) {
                    if held.is_some_and(|source| matches(spring, source)) {
                        *held = None;
                        send(PortId::new(output), &spring.at_rest(channel));
                    }
                }
            }
        }
    }

    /// Releases the notes started by a key. `false` if there is none.
    pub fn release_key(
        &mut self,
        key: Source,
        velocity: u8,
        send: &mut dyn FnMut(PortId, &Message),
    ) -> bool {
        self.release_notes(Some(key.flow), |source| source == key, velocity, send)
    }

    /// The same, for all the presses of the key.
    pub fn release_presses(&mut self, key: Source, send: &mut dyn FnMut(PortId, &Message)) {
        let key = Source { press: 0, ..key };
        let matches = |source| Source { press: 0, ..source } == key;
        self.release_notes(Some(key.flow), matches, 0, send);
    }

    /// Releases the pedals that `pedal` still holds.
    pub fn release_pedal(&mut self, pedal: Source, send: &mut dyn FnMut(PortId, &Message)) {
        self.release_pedals(Some(pedal.flow), |source| source == pedal, send);
    }

    /// Looks only at the notes of `flow`, if there is one. `false` if no note
    /// matches.
    fn release_notes(
        &mut self,
        flow: Option<usize>,
        matches: impl Fn(Source) -> bool,
        velocity: u8,
        send: &mut dyn FnMut(PortId, &Message),
    ) -> bool {
        let mut found = false;
        let (targets, signals) = (&mut self.targets, self.signals);
        self.notes.remove_all(
            flow,
            |(_, source)| matches(*source),
            |(target, _)| {
                found = true;
                let sounding = &mut targets[target.place()];
                sounding.holders -= 1;
                if sounding.holders == 0 {
                    sounding.silence(target, signals, velocity, send);
                }
            },
        );
        found
    }

    fn release_pedals(
        &mut self,
        flow: Option<usize>,
        matches: impl Fn(Source) -> bool,
        send: &mut dyn FnMut(PortId, &Message),
    ) {
        let (pedals, controllers) = (&mut self.pedals, &mut self.controllers);
        self.sustain.remove_all(
            flow,
            |(.., source)| matches(*source),
            |(output, channel, _)| {
                let holders = &mut pedals[output.index() * 16 + usize::from(channel - 1)];
                *holders -= 1;
                if *holders == 0 {
                    let message = control_change(channel, SUSTAIN);
                    controllers.set(output, &message);
                    send(output, &message);
                }
            },
        );
    }

    /// Releases every note, then resets every channel that was used.
    pub fn panic(&mut self, send: &mut dyn FnMut(PortId, &Message)) {
        for (target, _) in self.notes.iter() {
            let sounding = &mut self.targets[target.place()];
            if std::mem::take(&mut sounding.holders) > 0 {
                sounding.silence(*target, self.signals, 0, send);
            }
        }
        self.notes.clear();
        self.sustain.clear();
        self.pedals.fill(0);
        self.straighten(|_, _| true, send);

        for (output, used) in self.used.iter().enumerate() {
            for channel in (1..=16).filter(|channel| used & (1 << (channel - 1)) != 0) {
                for number in [SUSTAIN, ALL_NOTES_OFF] {
                    let message = control_change(channel, number);
                    self.controllers.set(PortId::new(output), &message);
                    send(PortId::new(output), &message);
                }
            }
        }
    }
}

const fn note_off(target: Target, velocity: u8) -> Message {
    Message::NoteOff {
        channel: target.channel,
        note: target.note,
        velocity,
    }
}

/// A controller set to 0.
const fn control_change(channel: u8, number: u8) -> Message {
    Message::ControlChange {
        channel,
        number,
        value: 0,
    }
}
