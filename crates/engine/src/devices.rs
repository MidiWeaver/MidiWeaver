//! Keeps the configured devices connected: ports are listed again and again,
//! away from the real-time thread.

use std::any::Any;
use std::borrow::Borrow;
use std::fmt;
use std::sync::mpsc::Sender;

use midiweaver_core::config::{Config, Input, Output, UsbKeys};
use midiweaver_core::midi::Message;
use midiweaver_core::router::{PortId, Router};
use midiweaver_io::midi::{Backend, Port, Received};

use crate::engine::Event;

/// What changed for a configured device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Connected(String, String),
    Disconnected(String),
    Missing(String, String),
    /// A serial port that does not exist.
    NoSerial(String, String),
    Ambiguous(String, Vec<String>),
    Failed(String, String),
}

impl fmt::Display for Notice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connected(name, port) => write!(f, "{name}: connected to `{port}`"),
            Self::Disconnected(name) => write!(f, "{name}: disconnected"),
            Self::Missing(name, device) => {
                write!(f, "{name}: no port matches {device}, waiting for it")
            }
            Self::NoSerial(name, port) => write!(
                f,
                "{name}: /dev/{port} does not exist, waiting for it: check that the serial port is enabled"
            ),
            Self::Ambiguous(name, ports) => write!(
                f,
                "{name}: several ports match, make `device` more precise or add a `usb_` key: `{}`",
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

/// How `hardware.toml` designates a device.
enum Wanted {
    Midi {
        device: String,
        usb: UsbKeys,
    },
    /// The name of a serial port.
    Din(String),
}

struct Device {
    /// `input x` or `output x`, as in `hardware.toml`.
    name: String,
    id: PortId,
    output: bool,
    wanted: Wanted,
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
        let device = |name: String, id: Option<PortId>, output, wanted| Device {
            name,
            id: id.expect("the router knows every configured port"),
            output,
            wanted,
            link: Link::Disconnected,
            problem: None,
        };
        let midi = |device: &String, usb: &UsbKeys| Wanted::Midi {
            device: device.clone(),
            usb: usb.clone(),
        };
        // Outputs first, so that they are ready when the inputs start.
        let outputs = config.hardware.outputs.iter().map(|(name, output)| {
            let wanted = match output {
                Output::Midi { device, usb } => midi(device, usb),
                Output::Din { port } => Wanted::Din(port.clone()),
            };
            device(format!("output {name}"), router.output(name), true, wanted)
        });
        let inputs = config
            .hardware
            .inputs
            .iter()
            .filter_map(|(name, input)| match input {
                Input::Midi {
                    device: wanted,
                    usb,
                } => Some(device(
                    format!("input {name}"),
                    router.input(name),
                    false,
                    midi(wanted, usb),
                )),
                Input::Din { port } => Some(device(
                    format!("input {name}"),
                    router.input(name),
                    false,
                    Wanted::Din(port.clone()),
                )),
                Input::Control { .. }
                | Input::Adc { .. }
                | Input::Switch { .. }
                | Input::Encoder { .. } => None,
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
            let serial;
            let ports = match &device.wanted {
                Wanted::Din(port) => {
                    serial = Vec::from_iter(self.backend.serial(port));
                    &serial
                }
                Wanted::Midi { .. } if device.output => &outputs,
                Wanted::Midi { .. } => &inputs,
            };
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

            let found = match &device.wanted {
                Wanted::Midi { device, usb } => matching(ports.iter(), device, usb),
                Wanted::Din(_) => ports.iter().collect(),
            };
            let problem = match found.as_slice() {
                [port] => match connect(&mut self.backend, device, port, &self.events) {
                    Ok(link) => {
                        device.link = link;
                        device.problem = None;
                        notices.push(Notice::Connected(device.name.clone(), port.name.clone()));
                        continue;
                    }
                    Err(error) => Notice::Failed(device.name.clone(), error),
                },
                [] => missing(device),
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

/// Gives the keys of the device, as written in `hardware.toml`.
fn missing(device: &Device) -> Notice {
    let (wanted, usb) = match &device.wanted {
        Wanted::Midi { device, usb } => (device, usb),
        Wanted::Din(port) => return Notice::NoSerial(device.name.clone(), port.clone()),
    };
    let keys = [
        ("device", Some(wanted)),
        ("usb_id", usb.id.as_ref()),
        ("usb_serial", usb.serial.as_ref()),
        ("usb_path", usb.path.as_ref()),
    ];
    let keys: Vec<String> = keys
        .into_iter()
        .filter_map(|(key, value)| Some(format!("{key} = {:?}", value?)))
        .collect();
    Notice::Missing(device.name.clone(), keys.join(", "))
}

fn has_keys(port: &Port, keys: &UsbKeys) -> bool {
    let usb = port.usb.as_ref();
    let same = |wanted: &Option<String>, found: Option<&String>| {
        wanted.is_none() || wanted.as_ref() == found
    };
    same(&keys.id, usb.map(|usb| &usb.id))
        && same(&keys.serial, usb.and_then(|usb| usb.serial.as_ref()))
        && same(&keys.path, usb.map(|usb| &usb.path))
}

/// The ports that a device designates, among those with its USB keys: those
/// with exactly its name, or else those whose name contains it. Case is ignored
/// in names.
pub fn matching<'a, P: Borrow<Port>>(
    ports: impl Iterator<Item = &'a P>,
    device: &str,
    usb: &UsbKeys,
) -> Vec<&'a P> {
    let device = device.to_lowercase();
    let name = |port: &P| port.borrow().name.to_lowercase();
    let ports = ports.filter(|port| has_keys((*port).borrow(), usb));
    let part: Vec<&P> = ports.filter(|port| name(port).contains(&device)).collect();
    let exact: Vec<&P> = part
        .iter()
        .copied()
        .filter(|port| name(port) == device)
        .collect();
    if exact.is_empty() { part } else { exact }
}

/// The serial port `name`, such as `ttyAMA0`, or else the only one of `ports`
/// that it designates.
pub fn find(backend: &mut impl Backend, ports: &[Port], name: &str) -> Result<Port, String> {
    if name.starts_with("tty") {
        return backend.serial(name).ok_or_else(|| {
            format!("/dev/{name} does not exist: check that the serial port is enabled")
        });
    }
    match matching(ports.iter(), name, &UsbKeys::default()).as_slice() {
        [port] => Ok((*port).clone()),
        [] => Err(format!("no port matches `{name}`: see `midiweaver ports`")),
        _ => Err(format!("several ports match `{name}`")),
    }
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
        Box::new(move |received| {
            let event = match received {
                Received::Message(bytes) => Message::parse(bytes).map(|m| Event::Midi(input, m)),
                Received::Silence => Some(Event::Silent(input)),
            };
            if let Some(event) = event {
                let _ = events.send(event);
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
    use std::time::Duration;

    use midiweaver_io::usb::Usb;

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
            engine.handle(event, Duration::ZERO);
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
                "output synth: no port matches device = \"USB MIDI\", waiting for it",
                "input keyboard: no port matches device = \"KeyStep\", waiting for it",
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
                "input keyboard: no port matches device = \"KeyStep\", waiting for it",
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
    fn a_din_output_receives_what_is_routed_to_it() {
        let mut config = config("00-passthrough");
        let din = Output::Din {
            port: "ttyAMA0".into(),
        };
        config.hardware.outputs.insert("synth".into(), din);
        let router = Router::new(&config);
        let (sender, events) = channel();
        let fake = FakeBackend::default();
        let mut devices = Devices::new(fake.clone(), &config, &router, sender);
        let mut engine = Engine::new(router, 1, sync_channel(1).0, false);

        fake.plug_input("1", KEYS);
        // Not a serial port, although its name matches.
        fake.plug_output("2", "ttyAMA0");
        assert_eq!(
            text(&devices.scan()),
            [
                "output synth: /dev/ttyAMA0 does not exist, waiting for it: check that the serial port is enabled",
                "input keyboard: connected to `KeyStep:KeyStep MIDI 1`",
            ]
        );
        let socket = fake.plug_serial("ttyAMA0");
        assert_eq!(
            text(&devices.scan()),
            ["output synth: connected to `ttyAMA0`"]
        );
        assert!(devices.scan().is_empty());
        fake.receive("1", &[0x90, 60, 100]);
        pump(&mut engine, &events);
        assert_eq!(socket.take(), [[0x90, 60, 100]]);

        fake.unplug("ttyAMA0");
        assert_eq!(text(&devices.scan())[0], "output synth: disconnected");
    }

    #[test]
    fn a_din_input_and_output_share_a_port() {
        let config = config("15-midi-din");
        let router = Router::new(&config);
        let (sender, events) = channel();
        let fake = FakeBackend::default();
        let mut devices = Devices::new(fake.clone(), &config, &router, sender);
        let mut engine = Engine::new(router, 1, sync_channel(1).0, false);
        let socket = fake.plug_serial("ttyAMA0");
        assert_eq!(
            text(&devices.scan()),
            [
                "output synth: connected to `ttyAMA0`",
                "input keyboard: connected to `ttyAMA0`",
            ]
        );
        fake.receive("ttyAMA0", &[0x90, 60, 100]);
        pump(&mut engine, &events);
        assert_eq!(socket.take(), [[0x90, 60, 100]]);

        // The keyboard is unplugged, then plugged again.
        fake.silence("ttyAMA0");
        pump(&mut engine, &events);
        assert_eq!(socket.take(), [[0x80, 60, 0]]);
        fake.receive("ttyAMA0", &[0x90, 62, 100]);
        pump(&mut engine, &events);
        assert_eq!(socket.take(), [[0x90, 62, 100]]);
        assert!(devices.scan().is_empty());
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
    fn usb_keys_tell_identical_devices_apart() {
        let port = |serial: Option<&str>, path: &str| Port {
            id: path.into(),
            name: "Pad:Pad MIDI 1".into(),
            usb: Some(Usb {
                id: "0944:0117".into(),
                serial: serial.map(Into::into),
                path: path.into(),
            }),
        };
        let mut ports = vec![port(Some("A"), "1-1.1"), port(None, "1-1.2")];
        ports.push(Port {
            id: "virtual".into(),
            name: "Pad:Pad MIDI 1".into(),
            usb: None,
        });

        let found = |id: Option<&str>, serial: Option<&str>, path: Option<&str>| -> Vec<&str> {
            let [id, serial, path] = [id, serial, path].map(|key| key.map(Into::into));
            let keys = UsbKeys::new(id, serial, path);
            matching(ports.iter(), "pad", &keys)
                .iter()
                .map(|port| port.id.as_str())
                .collect()
        };
        assert_eq!(found(None, None, None), ["1-1.1", "1-1.2", "virtual"]);
        assert_eq!(found(Some("0944:0117"), None, None), ["1-1.1", "1-1.2"]);
        assert_eq!(found(None, Some("A"), None), ["1-1.1"]);
        assert_eq!(found(None, None, Some("1-1.2")), ["1-1.2"]);
        assert!(found(None, Some("A"), Some("1-1.2")).is_empty());
    }

    #[test]
    fn an_exact_name_wins_and_case_is_ignored() {
        let ports = ["Synth", "Synth Pro"].map(|name| Port {
            id: name.into(),
            name: name.into(),
            usb: None,
        });
        let names = |device| -> Vec<&str> {
            matching(ports.iter(), device, &UsbKeys::default())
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
