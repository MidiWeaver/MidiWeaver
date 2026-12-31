//! What arrives at the outputs of a patch, for those who look at a configuration.

use std::collections::BTreeSet;

use serde::Serialize;

use super::node::{MessageType, Node, Slot};
use super::patch::{Instance, Patch, PortType, Target};
use crate::value::{TypeSet, ValueType};

/// One kind of message that a route sends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Sent {
    /// The output of the patch.
    pub port: String,
    /// `None` for the one of the message received, or if a control chooses it.
    pub channel: Option<u8>,
    /// As in a filter, or `other` for everything but the notes.
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// The number of a CC or of a note, if there is only one.
    pub number: Option<u8>,
    /// The inputs and parameters of the patch that have an effect on it.
    pub reads: BTreeSet<String>,
}

impl Sent {
    /// Two flows of a patch can send the same message.
    pub(super) fn add_to(self, all: &mut Vec<Self>) {
        let key = |sent: &Self| (sent.port.clone(), sent.channel, sent.kind, sent.number);
        match all.iter_mut().find(|sent| key(sent) == key(&self)) {
            Some(sent) => sent.reads.extend(self.reads),
            None => all.push(self),
        }
    }
}

/// What travels along a flow.
#[derive(Clone, Debug)]
struct Stream {
    types: TypeSet,
    channel: Option<u8>,
    messages: Messages,
    /// See [`Sent::reads`].
    reads: BTreeSet<String>,
}

#[derive(Clone, Debug)]
enum Messages {
    /// Those received, or only these types and these CCs.
    Received(Option<Vec<MessageType>>, Option<Vec<u8>>),
    /// Those that a node makes, with their number.
    Made(MessageType, Option<u8>),
}

/// For each flow, what it sends. Empty if it does not go to an output.
/// `is_moved` tells the parameters that follow something.
pub(super) fn sent(
    flows: &[Instance],
    patch: &Patch,
    is_moved: impl Fn(&str) -> bool,
) -> Vec<Vec<Sent>> {
    let all = All {
        flows,
        patch,
        is_moved: &is_moved,
    };
    flows.iter().map(|flow| all.sent(flow)).collect()
}

struct All<'a> {
    flows: &'a [Instance<'a>],
    patch: &'a Patch,
    is_moved: &'a dyn Fn(&str) -> bool,
}

impl All<'_> {
    fn sent(&self, flow: &Instance) -> Vec<Sent> {
        let Target::Output(port) = flow.to else {
            return Vec::new();
        };
        let mut all = Vec::new();
        for stream in self.streams(flow) {
            for (kind, number) in stream.contents() {
                let sent = Sent {
                    port: port.to_owned(),
                    channel: stream.channel,
                    kind,
                    number,
                    reads: stream.reads.clone(),
                };
                sent.add_to(&mut all);
            }
        }
        all
    }

    /// Everything that has an effect on a flow. No signal depends on itself.
    fn read(&self, flow: &Instance, reads: &mut BTreeSet<String>) {
        let with = flow.through.iter().flat_map(Node::with);
        for name in flow.from.into_iter().chain(with) {
            if self.patch.inputs.contains_key(name) {
                reads.insert(name.to_owned());
            }
        }
        reads.extend(flow.uses.iter().map(|(param, ..)| param.clone()));
        // Each message of a signal has its own.
        let is_message = |to| {
            flow.from
                .is_some_and(|from| to == Target::Signal(from) && self.carries_messages(from))
        };
        let sources = self
            .flows
            .iter()
            .filter(|other| flow.reads(other.to) && !is_message(other.to));
        for source in sources {
            self.read(source, reads);
        }
    }

    fn carries_messages(&self, signal: &str) -> bool {
        let port = self.patch.signals.get(signal);
        port.is_some_and(|port| port.kind == PortType::Midi)
    }

    fn streams(&self, flow: &Instance) -> Vec<Stream> {
        let mut reads = BTreeSet::new();
        self.read(flow, &mut reads);
        let port = flow.from.and_then(|from| self.patch.source(from).ok());
        let before: Vec<Stream> = match flow.from {
            Some(from) if self.carries_messages(from) => {
                let sources = self.flows.iter();
                let sources = sources.filter(|other| other.to == Target::Signal(from));
                sources.flat_map(|source| self.streams(source)).collect()
            }
            _ => vec![Stream {
                types: port.map_or_else(TypeSet::default, |port| port.kind.carries()),
                channel: None,
                messages: Messages::Received(None, None),
                reads: BTreeSet::new(),
            }],
        };
        let through = |mut stream: Stream| {
            stream.reads.extend(reads.iter().cloned());
            for (place, node) in flow.through.iter().enumerate() {
                let is_moved = |slot| {
                    let mut uses = flow.uses.iter();
                    uses.any(|(param, node, at)| {
                        (*node, *at) == (place, slot) && (self.is_moved)(param)
                    })
                };
                stream.enter(node, |value, slot| (!is_moved(slot)).then_some(value));
            }
            stream
        };
        before.into_iter().map(through).collect()
    }
}

impl Stream {
    /// `known` gives a value of the node, unless something changes it.
    fn enter(&mut self, node: &Node, known: impl Fn(u8, Slot) -> Option<u8>) {
        self.types = node.output(self.types);
        let (channel, kind, number) = match node {
            Node::Filter { keep, except } => {
                if let Some([channel]) = keep.channels.as_deref() {
                    self.channel = known(*channel, Slot::Channels(0));
                }
                self.filter(keep.types.as_deref(), keep.cc.as_deref(), |i, cc| {
                    known(cc, Slot::Ccs(i))
                });
                if let Some(types) = &except.types {
                    self.drop(types);
                }
                return;
            }
            Node::SetChannel { channel } => {
                self.channel = known(*channel, Slot::Channel);
                return;
            }
            Node::Arpeggiator(_)
            | Node::Transpose { .. }
            | Node::Chord { .. }
            | Node::Scale { .. } => {
                if let Messages::Made(MessageType::Note, number) = &mut self.messages {
                    *number = None;
                }
                return;
            }
            Node::ToCc { cc, channel } => (channel, MessageType::Cc, known(*cc, Slot::Cc)),
            Node::ToNote { note, channel, .. } => {
                (channel, MessageType::Note, known(*note, Slot::Note))
            }
            Node::ToPitchBend { channel } => (channel, MessageType::PitchBend, None),
            Node::ToAftertouch { channel } => (channel, MessageType::Aftertouch, None),
            Node::ToProgram { channel, .. } => (channel, MessageType::Program, None),
            _ => return,
        };
        self.channel = known(*channel, Slot::Channel);
        self.messages = Messages::Made(kind, number);
    }

    fn filter(
        &mut self,
        types: Option<&[MessageType]>,
        cc: Option<&[u8]>,
        known: impl Fn(usize, u8) -> Option<u8>,
    ) {
        match &mut self.messages {
            Messages::Received(kept, numbers) => {
                if let Some(types) = types {
                    match kept {
                        Some(kept) => kept.retain(|kind| types.contains(kind)),
                        None => *kept = Some(types.to_vec()),
                    }
                }
                if let Some(cc) = cc {
                    let cc = cc.iter().enumerate();
                    // One that a control chooses could be any of them.
                    let all: Option<Vec<u8>> = cc.map(|(i, cc)| known(i, *cc)).collect();
                    match (numbers.as_mut(), all) {
                        (Some(numbers), Some(all)) => numbers.retain(|cc| all.contains(cc)),
                        (None, all) => *numbers = all,
                        (Some(_), None) => {}
                    }
                }
            }
            Messages::Made(kind, _) => {
                if types.is_some_and(|types| !types.contains(kind)) {
                    self.types = TypeSet::default();
                }
            }
        }
    }

    fn drop(&mut self, types: &[MessageType]) {
        match &mut self.messages {
            Messages::Received(Some(kept), _) => kept.retain(|kind| !types.contains(kind)),
            Messages::Received(None, _) => {}
            Messages::Made(kind, _) => {
                if types.contains(kind) {
                    self.types = TypeSet::default();
                }
            }
        }
    }

    fn contents(&self) -> Vec<(&'static str, Option<u8>)> {
        let has = |kind| !self.types.intersection(TypeSet::of(&[kind])).is_empty();
        let (note, others) = (has(ValueType::Note), has(ValueType::Midi));
        let mut all = Vec::new();
        match &self.messages {
            Messages::Made(kind, number) if note || others => all.push((kind.name(), *number)),
            Messages::Made(..) => {}
            Messages::Received(kept, cc) => {
                if note {
                    all.push((MessageType::Note.name(), None));
                }
                for kind in kept.iter().flatten().filter(|_| others) {
                    match (kind, cc) {
                        (MessageType::Note, _) => {}
                        (MessageType::Cc, Some(cc)) => {
                            all.extend(cc.iter().map(|cc| (kind.name(), Some(*cc))));
                        }
                        _ => all.push((kind.name(), None)),
                    }
                }
                if others && kept.is_none() {
                    all.push(("other", None));
                }
            }
        }
        all
    }
}
