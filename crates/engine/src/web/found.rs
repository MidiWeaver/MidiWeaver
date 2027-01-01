//! Which port each device of a draft is, with the same rule as the engine. The
//! engine does not know the drafts: each page sends the devices of its own.

use std::borrow::Borrow;
use std::collections::BTreeMap;

use midiweaver_core::config::{SERIAL_PORT, UsbKeys};
use midiweaver_io::midi::Port;
use serde_json::{Map, Value, json};

use crate::devices::matching;

/// A port of ALSA itself, and not of a device.
const THROUGH: &str = "Midi Through";

/// A MIDI port, with what it can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plug {
    pub port: Port,
    pub sends: bool,
    pub receives: bool,
}

impl Borrow<Port> for Plug {
    fn borrow(&self) -> &Port {
        &self.port
    }
}

/// What is plugged in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plugged {
    pub midi: Vec<Plug>,
    /// Where a DIN socket can be wired.
    pub serial: Vec<String>,
    /// Why there is no MIDI.
    pub problem: Option<String>,
}

/// How a draft designates a device.
#[derive(Debug, PartialEq, Eq)]
enum Wanted {
    Midi { device: String, usb: UsbKeys },
    Din(String),
}

/// The devices of a draft, by name.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Devices {
    inputs: BTreeMap<String, Wanted>,
    outputs: BTreeMap<String, Wanted>,
}

impl Wanted {
    /// `None` if it is not a device. A draft can have mistakes: they are found
    /// when it is checked.
    fn read(item: &Value) -> Option<Self> {
        let text = |key: &str| item[key].as_str().map(str::to_owned);
        match item["type"].as_str()? {
            "midi" => Some(Self::Midi {
                device: text("device")?,
                usb: UsbKeys::new(text("usb_id"), text("usb_serial"), text("usb_path")),
            }),
            "midi_din" => Some(Self::Din(
                text("port").unwrap_or_else(|| SERIAL_PORT.into()),
            )),
            _ => None,
        }
    }

    fn among<'a>(&self, plugs: impl Iterator<Item = &'a Plug> + Clone) -> Vec<&'a Plug> {
        match self {
            Self::Midi { device, usb } => matching(plugs, device, usb),
            // Nobody knows what is plugged into the socket.
            Self::Din(_) => Vec::new(),
        }
    }

    /// `null` when nothing can tell.
    fn state(&self, plugged: &Plugged, ports: usize) -> Option<&'static str> {
        match self {
            Self::Din(port) => (!plugged.serial.contains(port)).then_some("away"),
            Self::Midi { .. } if plugged.problem.is_some() => None,
            Self::Midi { .. } => Some(match ports {
                0 => "away",
                1 => "here",
                _ => "several",
            }),
        }
    }
}

impl Devices {
    /// From the tables `inputs` and `outputs` of `hardware.toml`.
    pub fn read(hardware: &Value) -> Self {
        let side = |side: &str| {
            let all = hardware[side].as_object().into_iter().flatten();
            all.filter_map(|(name, item)| Some((name.clone(), Wanted::read(item)?)))
                .collect()
        };
        Self {
            inputs: side("inputs"),
            outputs: side("outputs"),
        }
    }

    /// The inputs that are this port.
    pub fn of_port(&self, plugged: &Plugged, port: &str) -> Vec<&str> {
        let plugs = plugged.midi.iter().filter(|plug| plug.sends);
        let inputs = self.inputs.iter().filter(|(_, wanted)| {
            let found = wanted.among(plugs.clone());
            found.iter().any(|plug| plug.port.name == port)
        });
        inputs.map(|(name, _)| name.as_str()).collect()
    }

    /// What a page shows: the ports of each device, and those of none.
    pub fn shown(&self, plugged: &Plugged) -> Value {
        let midi = &plugged.midi;
        let side = |devices: &BTreeMap<String, Wanted>, is_right: fn(&&Plug) -> bool| {
            let found = devices.iter().map(|(name, wanted)| {
                let ports = wanted.among(midi.iter().filter(is_right));
                let state = wanted.state(plugged, ports.len());
                let ports: Vec<_> = ports.iter().map(|plug| plug.shown(midi)).collect();
                (name.clone(), json!({ "state": state, "ports": ports }))
            });
            found.collect::<Map<_, _>>()
        };
        let all = self.inputs.values().chain(self.outputs.values());
        let known: Vec<&Plug> = all.flat_map(|wanted| wanted.among(midi.iter())).collect();
        let fresh = midi
            .iter()
            .filter(|plug| !known.contains(plug) && !plug.port.name.starts_with(THROUGH));
        json!({
            "serial": plugged.serial,
            "problem": plugged.problem,
            "inputs": side(&self.inputs, |plug| plug.sends),
            "outputs": side(&self.outputs, |plug| plug.receives),
            "fresh": fresh.map(|plug| plug.shown(midi)).collect::<Vec<_>>(),
        })
    }
}

impl Plug {
    fn shown(&self, all: &[Self]) -> Value {
        let usb = self.port.usb.as_ref();
        let usb = usb.map(|usb| json!({ "id": usb.id, "serial": usb.serial, "path": usb.path }));
        json!({
            "name": self.port.name,
            "device": self.device(all),
            "usb": usb,
            "sends": self.sends,
            "receives": self.receives,
        })
    }

    /// What designates it: the part of its name that is that of the device, if it
    /// is enough.
    fn device(&self, all: &[Self]) -> &str {
        let name = self.port.name.as_str();
        match name.split_once(':') {
            Some((device, _))
                if !device.is_empty()
                    && matching(all.iter(), device, &UsbKeys::default()).len() == 1 =>
            {
                device
            }
            _ => name,
        }
    }
}

#[cfg(test)]
mod tests {
    use midiweaver_io::usb::Usb;

    use super::*;

    fn plug(name: &str, path: &str) -> Plug {
        Plug {
            port: Port {
                id: format!("{name} {path}"),
                name: name.into(),
                usb: Some(Usb {
                    id: "1c75:0001".into(),
                    serial: None,
                    path: path.into(),
                }),
            },
            sends: true,
            receives: true,
        }
    }

    fn plugged() -> Plugged {
        let mut through = plug("Midi Through:Midi Through Port-0", "");
        through.port.usb = None;
        Plugged {
            midi: vec![
                plug("nanoKONTROL:nanoKONTROL MIDI 1", "1-1.1"),
                plug("Launchpad Mini:Launchpad Mini MIDI 1", "1-1.4"),
                through,
            ],
            serial: vec!["ttyAMA0".into()],
            problem: None,
        }
    }

    /// The state of one device, as an input.
    fn state(plugged: &Plugged, device: Value) -> Value {
        let devices = Devices::read(&json!({ "inputs": { "x": device } }));
        devices.shown(plugged)["inputs"]["x"]["state"].take()
    }

    #[test]
    fn a_device_is_here_away_or_several() {
        let mut plugged = plugged();
        let midi = |device: &str| json!({ "type": "midi", "device": device });
        assert_eq!(state(&plugged, midi("nanokontrol")), "here");
        assert_eq!(state(&plugged, midi("KeyStep")), "away");
        // As in the file, the id can be in capitals.
        let id = |id: &str| json!({ "type": "midi", "device": "nano", "usb_id": id });
        assert_eq!(state(&plugged, id("1C75:0001")), "here");
        assert_eq!(state(&plugged, id("1C75:0002")), "away");

        let din = json!({ "type": "midi_din" });
        assert_eq!(state(&plugged, din.clone()), Value::Null);
        let other = json!({ "type": "midi_din", "port": "ttyAMA3" });
        assert_eq!(state(&plugged, other.clone()), "away");

        plugged.midi.push(plug("nanoKONTROL:x", "1-1.2"));
        assert_eq!(state(&plugged, midi("nanoKONTROL")), "several");
        // One that only receives is not an input.
        plugged.midi[0].sends = false;
        assert_eq!(state(&plugged, midi("nanoKONTROL")), "here");

        plugged.midi.clear();
        plugged.problem = Some("no sequencer".into());
        assert_eq!(state(&plugged, midi("nanoKONTROL")), Value::Null);
        assert_eq!(state(&plugged, other), "away");
    }

    #[test]
    fn what_no_device_designates_is_new() {
        let mut plugged = plugged();
        let fresh = |plugged: &Plugged| {
            let devices = json!({ "outputs": { "lights": { "type": "midi", "device": "nano" } } });
            Devices::read(&devices).shown(plugged)["fresh"].take()
        };
        let mini = json!({
            "name": "Launchpad Mini:Launchpad Mini MIDI 1",
            "device": "Launchpad Mini",
            "usb": { "id": "1c75:0001", "serial": null, "path": "1-1.4" },
            "sends": true,
            "receives": true,
        });
        assert_eq!(fresh(&plugged), json!([mini]));
        // The name of the device is no longer enough.
        let second = plug("Launchpad Mini:Launchpad Mini MIDI 2", "1-1.4");
        plugged.midi.push(second);
        let fresh = fresh(&plugged);
        assert_eq!(fresh[0]["device"], fresh[0]["name"]);
        assert_eq!(fresh[1]["device"], "Launchpad Mini:Launchpad Mini MIDI 2");
    }

    #[test]
    fn a_port_is_that_of_an_input() {
        let devices = Devices::read(&json!({
            "inputs": {
                "controller": { "type": "midi", "device": "nanoKONTROL" },
                "knob": { "type": "cc", "source": "controller", "cc": 1 },
                "pads": { "type": "midi", "device": "Launchpad" },
            },
            "outputs": { "lights": { "type": "midi", "device": "nanoKONTROL" } },
        }));
        let of = |port: &str| devices.of_port(&plugged(), port).join(" ");
        assert_eq!(of("nanoKONTROL:nanoKONTROL MIDI 1"), "controller");
        assert_eq!(of("KeyStep:KeyStep MIDI 1"), "");
    }

    #[test]
    fn a_wrong_draft_has_no_device() {
        for wrong in [
            json!(null),
            json!({ "inputs": 1 }),
            json!({ "inputs": { "x": 1, "y": { "type": "midi" }, "z": { "type": 2 } } }),
        ] {
            assert_eq!(Devices::read(&wrong), Devices::default());
        }
    }
}
