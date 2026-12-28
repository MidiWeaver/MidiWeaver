//! Keeps the configured devices connected: ports are listed again and again,
//! away from the real-time thread.

use std::any::Any;
use std::fmt;
use std::sync::mpsc::Sender;

use midiweaver_core::config::{Config, Input};
use midiweaver_core::midi::Message;
use midiweaver_core::router::{PortId, Router};
use midiweaver_io::midi::{Backend, Port};

use crate::engine::Event;

/// What changed for a configured device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Connected(String, String),
    Disconnected(String),
    Missing(String, String),
    Ambiguous(String, Vec<String>),
    Failed(String, String),
}

impl fmt::Display for Notice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connected(name, port) => write!(f, "{name}: connected to `{port}`"),
            Self::Disconnected(name) => write!(f, "{name}: disconnected"),
            Self::Missing(name, device) => {
                write!(f, "{name}: no port matches `{device}`, waiting for it")
            }
            Self::Ambiguous(name, ports) => write!(
                f,
                "{name}: several ports match, make `device` more precise: `{}`",
                ports.join("`, `")
            ),
            Self::Failed(name, error) => write!(f, "{name}: cannot connect: {error}"),
        }
    }
}

enum Link {
    Disconnected,
    Connected {
        port: String,
        /// Keeps an input open until it is dropped.
        _input: Option<Box<dyn Any>>,
    },
}

struct Device {
    /// `input x` or `output x`, as in `hardware.toml`.
    name: String,
    id: PortId,
    output: bool,
    device: String,
    link: Link,
    /// The last problem reported, not to repeat it at each scan.
    problem: Option<Notice>,
}

pub struct Devices<B> {
    backend: B,
    devices: Vec<Device>,
    events: Sender<Event>,
}

impl<B: Backend> Devices<B> {
    pub fn new(backend: B, config: &Config, router: &Router, events: Sender<Event>) -> Self {
        let device = |name: String, id: Option<PortId>, output, device: &str| Device {
            name,
            id: id.expect("the router knows every configured port"),
            output,
            device: device.to_owned(),
            link: Link::Disconnected,
            problem: None,
        };
        // Outputs first, so that they are ready when the inputs start.
        let outputs = config.hardware.outputs.iter().map(|(name, output)| {
            let id = router.output(name);
            device(format!("output {name}"), id, true, &output.device)
        });
        let inputs = config
            .hardware
            .inputs
            .iter()
            .filter_map(|(name, input)| match input {
                Input::Midi { device: wanted } => Some(device(
                    format!("input {name}"),
                    router.input(name),
                    false,
                    wanted,
                )),
                Input::Adc { .. } | Input::Switch { .. } => None,
            });
        Self {
            backend,
            devices: outputs.chain(inputs).collect(),
            events,
        }
    }

    /// Drops the devices that are gone and connects those that appeared.
    pub fn scan(&mut self) -> Vec<Notice> {
        let inputs = self.backend.inputs();
        let outputs = self.backend.outputs();
        let mut notices = Vec::new();

        for device in &mut self.devices {
            let ports = if device.output { &outputs } else { &inputs };
            if let Link::Connected { port: id, .. } = &device.link {
                if ports.iter().any(|port| port.id == *id) {
                    continue;
                }
                // Closing the input first: nothing can arrive after the event.
                device.link = Link::Disconnected;
                let event = if device.output {
                    Event::OutputDisconnected(device.id)
                } else {
                    Event::Unplugged(device.id)
                };
                let _ = self.events.send(event);
                notices.push(Notice::Disconnected(device.name.clone()));
            }

            let problem = match matching(ports, &device.device).as_slice() {
                [port] => match connect(&mut self.backend, device, port, &self.events) {
                    Ok(link) => {
                        device.link = link;
                        device.problem = None;
                        notices.push(Notice::Connected(device.name.clone(), port.name.clone()));
                        continue;
                    }
                    Err(error) => Notice::Failed(device.name.clone(), error),
                },
                [] => Notice::Missing(device.name.clone(), device.device.clone()),
                several => Notice::Ambiguous(
                    device.name.clone(),
                    several.iter().map(|port| port.name.clone()).collect(),
                ),
            };
            if device.problem.as_ref() != Some(&problem) {
                notices.push(problem.clone());
                device.problem = Some(problem);
            }
        }
        notices
    }
}

/// The ports that `device` designates: those with exactly this name, or else
/// those whose name contains it. Case is ignored.
fn matching<'a>(ports: &'a [Port], device: &str) -> Vec<&'a Port> {
    let device = device.to_lowercase();
    let exact: Vec<&Port> = ports
        .iter()
        .filter(|port| port.name.to_lowercase() == device)
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    ports
        .iter()
        .filter(|port| port.name.to_lowercase().contains(&device))
        .collect()
}

fn connect(
    backend: &mut impl Backend,
    device: &Device,
    port: &Port,
    events: &Sender<Event>,
) -> Result<Link, String> {
    if device.output {
        let sink = backend.open_output(port)?;
        let _ = events.send(Event::OutputConnected(device.id, sink));
        return Ok(Link::Connected {
            port: port.id.clone(),
            _input: None,
        });
    }
    let (input, events) = (device.id, events.clone());
    let handle = backend.open_input(
        port,
        Box::new(move |bytes| {
            if let Some(message) = Message::parse(bytes) {
                let _ = events.send(Event::Midi(input, message));
            }
        }),
    )?;
    Ok(Link::Connected {
        port: port.id.clone(),
        _input: Some(handle),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel, sync_channel};

    use super::*;
    use crate::engine::Engine;
    use crate::test_support::{FakeBackend, config};

    const KEYS: &str = "KeyStep:KeyStep MIDI 1";
    const SYNTH: &str = "USB MIDI:USB MIDI MIDI 1";

    /// The pass-through example on fake devices.
    fn rig() -> (FakeBackend, Devices<FakeBackend>, Engine, Receiver<Event>) {
        let config = config("00-passthrough");
        let router = Router::new(&config);
        let (events, received) = channel();
        let fake = FakeBackend::default();
        let devices = Devices::new(fake.clone(), &config, &router, events);
        let engine = Engine::new(router, 1, sync_channel(1).0, false);
        (fake, devices, engine, received)
    }

    fn pump(engine: &mut Engine, events: &Receiver<Event>) {
        for event in events.try_iter() {
            engine.handle(event);
        }
    }

    fn text(notices: &[Notice]) -> Vec<String> {
        notices.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn bytes_go_from_the_keyboard_to_the_synth() {
        let (fake, mut devices, mut engine, events) = rig();
        fake.plug_input("1", KEYS);
        let synth = fake.plug_output("2", SYNTH);
        assert_eq!(
            text(&devices.scan()),
            [
                "output synth: connected to `USB MIDI:USB MIDI MIDI 1`",
                "input keyboard: connected to `KeyStep:KeyStep MIDI 1`",
            ]
        );
        fake.receive("1", &[0x92, 60, 100]);
        fake.receive("1", &[0xFE]);
        fake.receive("1", &[0xF0, 1, 0xF7]);
        pump(&mut engine, &events);
        assert_eq!(synth.take(), [vec![0x92, 60, 100], vec![0xF0, 1, 0xF7]]);
    }

    #[test]
    fn missing_devices_are_connected_when_they_appear() {
        let (fake, mut devices, mut engine, events) = rig();
        assert_eq!(
            text(&devices.scan()),
            [
                "output synth: no port matches `USB MIDI`, waiting for it",
                "input keyboard: no port matches `KeyStep`, waiting for it",
            ]
        );
        // Reported once.
        assert!(devices.scan().is_empty());

        fake.plug_input("1", KEYS);
        let synth = fake.plug_output("2", SYNTH);
        assert_eq!(devices.scan().len(), 2);
        fake.receive("1", &[0xF8]);
        pump(&mut engine, &events);
        assert_eq!(synth.take(), [[0xF8]]);
    }

    #[test]
    fn unplugging_releases_the_notes_and_replugging_reconnects() {
        let (fake, mut devices, mut engine, events) = rig();
        fake.plug_input("1", KEYS);
        let synth = fake.plug_output("2", SYNTH);
        devices.scan();
        fake.receive("1", &[0x90, 60, 100]);
        pump(&mut engine, &events);

        fake.unplug("1");
        assert_eq!(
            text(&devices.scan()),
            [
                "input keyboard: disconnected",
                "input keyboard: no port matches `KeyStep`, waiting for it",
            ]
        );
        assert!(!fake.is_open("1"));
        pump(&mut engine, &events);
        assert_eq!(synth.take(), [[0x90, 60, 100], [0x80, 60, 0]]);

        fake.plug_input("3", KEYS);
        devices.scan();
        fake.receive("3", &[0x90, 61, 1]);
        pump(&mut engine, &events);
        assert_eq!(synth.take(), [[0x90, 61, 1]]);
    }

    #[test]
    fn an_unplugged_output_is_silent_until_it_returns() {
        let (fake, mut devices, mut engine, events) = rig();
        fake.plug_input("1", KEYS);
        let first = fake.plug_output("2", SYNTH);
        devices.scan();
        fake.unplug("2");
        devices.scan();
        fake.receive("1", &[0xF8]);
        pump(&mut engine, &events);
        assert!(first.take().is_empty());

        let second = fake.plug_output("4", SYNTH);
        devices.scan();
        fake.receive("1", &[0xFA]);
        pump(&mut engine, &events);
        assert_eq!(second.take(), [[0xFA]]);
    }

    #[test]
    fn several_matching_ports_are_an_error() {
        let (fake, mut devices, _, _events) = rig();
        fake.plug_output("2", SYNTH);
        fake.plug_input("1", "KeyStep:KeyStep MIDI 1");
        fake.plug_input("3", "KeyStep:KeyStep DIN");
        assert_eq!(
            devices.scan()[1],
            Notice::Ambiguous(
                "input keyboard".into(),
                vec![
                    "KeyStep:KeyStep MIDI 1".into(),
                    "KeyStep:KeyStep DIN".into()
                ]
            )
        );
        assert!(!fake.is_open("1") && !fake.is_open("3"));
    }

    #[test]
    fn an_exact_name_wins_and_case_is_ignored() {
        let ports = ["Synth", "Synth Pro"].map(|name| Port {
            id: name.into(),
            name: name.into(),
        });
        let names = |device| -> Vec<&str> {
            matching(&ports, device)
                .iter()
                .map(|port| port.name.as_str())
                .collect()
        };
        assert_eq!(names("synth"), ["Synth"]);
        assert_eq!(names("PRO"), ["Synth Pro"]);
        assert_eq!(names("syn"), ["Synth", "Synth Pro"]);
        assert!(names("piano").is_empty());
    }
}
