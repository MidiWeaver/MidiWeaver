//! Sends each incoming message along the routes of the scene.

use std::borrow::Cow;
use std::fmt;

use crate::config::Config;
use crate::midi::Message;
use crate::node::Node;

/// Position of an input or output name in alphabetical order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortId(usize);

#[derive(Debug)]
pub struct Router {
    inputs: Vec<String>,
    outputs: Vec<String>,
    routes: Vec<Route>,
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

    /// Calls `send` once per route from `input` that keeps the message, in file
    /// order.
    /// Does not allocate.
    pub fn handle(&self, input: PortId, message: &Message, mut send: impl FnMut(PortId, &Message)) {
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
        for route in self.routes.iter().filter(|route| route.from == input) {
            let result = route
                .through
                .iter()
                .try_fold(Cow::Borrowed(message), |message, node| node.apply(message));
            if let Some(message) = result {
                send(route.to, &message);
            }
        }
    }
}

fn position(names: &[String], name: &str) -> Option<PortId> {
    names.iter().position(|n| n == name).map(PortId)
}
