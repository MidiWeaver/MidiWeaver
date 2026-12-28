//! Sends each incoming message along the routes of the scene and keeps track
//! of the notes that are held down.

use std::borrow::Cow;
use std::fmt;

use crate::config::Config;
use crate::midi::Message;
use crate::node::Node;
use crate::notes::{Source, Tracker};

/// Position of an input or output name in alphabetical order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortId(usize);

impl PortId {
    pub(crate) const fn new(index: usize) -> Self {
        Self(index)
    }

    pub(crate) const fn index(self) -> usize {
        self.0
    }
}

#[derive(Debug)]
pub struct Router {
    inputs: Vec<String>,
    outputs: Vec<String>,
    routes: Vec<Route>,
    tracker: Tracker,
}

#[derive(Debug)]
struct Route {
    from: PortId,
    through: Vec<Node>,
    to: PortId,
}

/// A valid configuration that the engine cannot run yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported {
    /// The input of the route.
    pub from: String,
    pub node: &'static str,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "route from `{}`: node `{}` is not implemented yet",
            self.from, self.node
        )
    }
}

impl std::error::Error for Unsupported {}

impl Router {
    /// # Errors
    /// Fails if a route has a node that cannot run yet.
    pub fn new(config: &Config) -> Result<Self, Unsupported> {
        let inputs: Vec<String> = config.hardware.inputs.keys().cloned().collect();
        let outputs: Vec<String> = config.hardware.outputs.keys().cloned().collect();
        let mut routes = Vec::new();
        for route in &config.patch.routes {
            let through = route
                .through
                .iter()
                .map(Node::new)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|node| Unsupported {
                    from: route.from.clone(),
                    node,
                })?;
            // A valid configuration only names known ports.
            let from = position(&inputs, &route.from);
            let to = position(&outputs, &route.to);
            if let Some((from, to)) = from.zip(to) {
                routes.push(Route { from, through, to });
            }
        }
        Ok(Self {
            tracker: Tracker::new(outputs.len()),
            inputs,
            outputs,
            routes,
        })
    }

    #[must_use]
    pub fn input(&self, name: &str) -> Option<PortId> {
        position(&self.inputs, name)
    }

    #[must_use]
    pub fn output_name(&self, id: PortId) -> &str {
        &self.outputs[id.0]
    }

    /// Runs `message` through the routes of `input`, in file order, and calls
    /// `send` for each message to put out.
    pub fn handle(
        &mut self,
        input: PortId,
        message: &Message,
        mut send: impl FnMut(PortId, &Message),
    ) {
        let as_note_off;
        let message = match *message {
            Message::NoteOn {
                channel,
                note,
                velocity: 0,
            } => {
                as_note_off = Message::NoteOff {
                    channel,
                    note,
                    velocity: 0,
                };
                &as_note_off
            }
            _ => message,
        };
        let key = match *message {
            Message::NoteOn { channel, note, .. } | Message::NoteOff { channel, note, .. } => {
                (channel, note)
            }
            _ => (0, 0),
        };
        let tracker = &mut self.tracker;
        let routes = self.routes.iter().enumerate();
        for (index, route) in routes.filter(|(_, route)| route.from == input) {
            let source = Source {
                input,
                route: index,
                key,
            };
            run(&route.through, Cow::Borrowed(message), &mut |message| {
                if tracker.record(route.to, source, message) {
                    send(route.to, message);
                }
            });
        }
    }

    /// Releases the notes and pedals that `input` holds, when its device is
    /// unplugged.
    pub fn unplug(&mut self, input: PortId, mut send: impl FnMut(PortId, &Message)) {
        self.tracker.release(input, &mut send);
    }

    /// Releases every note, then resets sustain and sounding notes on every
    /// channel used since startup. Also meant to run when the engine stops.
    pub fn panic(&mut self, mut send: impl FnMut(PortId, &Message)) {
        self.tracker.panic(&mut send);
    }
}

fn run<'a>(through: &[Node], message: Cow<'a, Message>, send: &mut dyn FnMut(&Message)) {
    match through.split_first() {
        Some((node, rest)) => node.apply(message, &mut |message| run(rest, message, send)),
        None => send(&message),
    }
}

fn position(names: &[String], name: &str) -> Option<PortId> {
    names.iter().position(|n| n == name).map(PortId)
}
