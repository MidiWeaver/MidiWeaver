//! What the devices send, for someone who wants to give a name to a control.

use std::any::Any;
use std::collections::BTreeMap;
use std::sync::mpsc::Sender;

use midiweaver_core::midi::Message;
use midiweaver_io::midi::{Backend, Received};
use serde_json::{Value, json};

#[derive(Debug, PartialEq, Eq)]
pub struct Heard {
    /// The name of the port.
    pub port: String,
    pub message: Message,
}

/// Keeps every MIDI input open, as devices come and go.
pub struct Listener<B> {
    backend: B,
    /// By port id. `None` for a port that could not be opened, not to try
    /// again at each scan.
    ports: BTreeMap<String, Option<Box<dyn Any>>>,
    heard: Sender<Heard>,
}

impl<B: Backend> Listener<B> {
    pub const fn new(backend: B, heard: Sender<Heard>) -> Self {
        Self {
            backend,
            ports: BTreeMap::new(),
            heard,
        }
    }

    /// Returns what is new.
    pub fn scan(&mut self) -> Vec<String> {
        let present = self.backend.inputs();
        self.ports
            .retain(|id, _| present.iter().any(|port| port.id == *id));
        let mut notices = Vec::new();
        for port in present {
            if self.ports.contains_key(&port.id) {
                continue;
            }
            let (heard, name) = (self.heard.clone(), port.name.clone());
            let opened = self.backend.open_input(
                &port,
                Box::new(move |received| {
                    if let Received::Message(bytes) = received
                        && let Some(message) = Message::parse(bytes)
                    {
                        let _ = heard.send(Heard {
                            port: name.clone(),
                            message,
                        });
                    }
                }),
            );
            notices.push(match &opened {
                Ok(_) => format!("listening to `{}`", port.name),
                Err(error) => format!("cannot listen to `{}`: {error}", port.name),
            });
            self.ports.insert(port.id, opened.ok());
        }
        notices
    }
}

/// Whether a message can be that of a control.
pub const fn is_control(message: &Message) -> bool {
    matches!(
        message,
        Message::ControlChange { .. }
            | Message::NoteOn { .. }
            | Message::NoteOff { .. }
            | Message::PitchBend { .. }
            | Message::ChannelPressure { .. }
            | Message::ProgramChange { .. }
    )
}

/// The message of a control, with the keys that name it in `hardware.toml`.
/// A key that is released has 0 as its value.
pub fn described(message: &Message) -> Option<Value> {
    Some(match *message {
        Message::ControlChange {
            channel,
            number,
            value,
        } => json!({ "type": "cc", "channel": channel, "cc": number, "value": value }),
        Message::NoteOn {
            channel,
            note,
            velocity,
        } => json!({ "type": "note", "channel": channel, "note": note, "value": velocity }),
        Message::NoteOff { channel, note, .. } => {
            json!({ "type": "note", "channel": channel, "note": note, "value": 0 })
        }
        Message::PitchBend { channel, value } => {
            json!({ "type": "pitchbend", "channel": channel, "value": value })
        }
        Message::ChannelPressure { channel, value } => {
            json!({ "type": "aftertouch", "channel": channel, "value": value })
        }
        Message::ProgramChange { channel, number } => {
            json!({ "type": "program", "channel": channel, "value": number })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;
    use crate::test_support::FakeBackend;

    fn message(bytes: &[u8]) -> Message {
        Message::parse(bytes).unwrap()
    }

    #[test]
    fn every_device_is_heard_as_it_comes_and_goes() {
        let fake = FakeBackend::default();
        let (heard, received) = mpsc::channel();
        let mut listener = Listener::new(fake.clone(), heard);
        assert!(listener.scan().is_empty());
        fake.plug_input("1", "MPK mini");
        assert_eq!(listener.scan(), ["listening to `MPK mini`"]);
        assert!(listener.scan().is_empty());
        fake.receive("1", &[0xF8]);
        fake.receive("1", &[0xFE]);
        let clock = Heard {
            port: "MPK mini".into(),
            message: message(&[0xF8]),
        };
        assert_eq!(received.try_iter().collect::<Vec<_>>(), [clock]);

        fake.unplug("1");
        listener.scan();
        assert!(!fake.is_open("1"));
        fake.plug_input("1", "MPK mini");
        assert_eq!(listener.scan().len(), 1);
    }

    #[test]
    fn a_control_is_described_by_its_message() {
        let messages: [(&[u8], Value); 8] = [
            (
                &[0xB0, 16, 90],
                json!({ "type": "cc", "channel": 1, "cc": 16, "value": 90 }),
            ),
            (
                &[0x99, 36, 101],
                json!({ "type": "note", "channel": 10, "note": 36, "value": 101 }),
            ),
            (
                &[0x99, 36, 0],
                json!({ "type": "note", "channel": 10, "note": 36, "value": 0 }),
            ),
            (
                &[0x89, 36, 64],
                json!({ "type": "note", "channel": 10, "note": 36, "value": 0 }),
            ),
            (
                &[0xE1, 0, 64],
                json!({ "type": "pitchbend", "channel": 2, "value": 0 }),
            ),
            (
                &[0xD0, 9],
                json!({ "type": "aftertouch", "channel": 1, "value": 9 }),
            ),
            (
                &[0xC0, 9],
                json!({ "type": "program", "channel": 1, "value": 9 }),
            ),
            (&[0xF8], Value::Null),
        ];
        for (bytes, expected) in messages {
            let message = message(bytes);
            assert_eq!(described(&message).unwrap_or_default(), expected);
            assert_eq!(is_control(&message), !expected.is_null());
        }
    }
}
