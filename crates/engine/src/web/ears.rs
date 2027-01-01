//! What is plugged in, and what comes from it while a page wants to find a
//! control.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use midiweaver_core::config::{self, Input, Pins};
use midiweaver_io::gpio::{self, Contacts};
use midiweaver_io::midi::{Alsa, Backend, Port};
use serde_json::{Value, json};

use crate::listen::{Heard, Listener, described};

/// The GPIOs where a contact is looked for. A sound card or a bus may use the
/// others without `hardware.toml` saying so, and would stop working.
const FREE: [u8; 12] = [4, 5, 6, 12, 13, 17, 22, 23, 24, 25, 26, 27];

/// Opens the MIDI ports, or says why it cannot.
pub type Open<B> = fn() -> Result<B, String>;

pub fn alsa() -> Result<Alsa, String> {
    Alsa::new().map_err(|error| error.to_string())
}

pub struct Ears<B> {
    /// With why it cannot be opened, not to try again and again.
    backend: Option<Result<B, String>>,
    open: Open<B>,
    listening: Option<Listening<B>>,
    /// With the problem, not to try again and again.
    pins: Option<Result<Finder, String>>,
}

struct Listening<B> {
    listener: Listener<B>,
    received: Receiver<Heard>,
}

impl<B: Backend> Ears<B> {
    pub const fn new(open: Open<B>) -> Self {
        Self {
            backend: None,
            open,
            listening: None,
            pins: None,
        }
    }

    /// The MIDI ports, each given once, and the serial ports. `problem` says why
    /// there is no MIDI.
    pub fn ports(&mut self) -> Value {
        let (ports, problem) = match self.backend.get_or_insert_with(self.open) {
            Ok(backend) => (ports(backend), None),
            Err(error) => (Vec::new(), Some(error.clone())),
        };
        let ports = ports.iter().map(|(port, sends, receives)| {
            let usb = port
                .usb
                .as_ref()
                .map(|usb| json!({ "id": usb.id, "serial": usb.serial, "path": usb.path }));
            json!({ "name": port.name, "usb": usb, "sends": sends, "receives": receives })
        });
        // Those that have just been plugged in are heard too.
        if let Some(listening) = &mut self.listening {
            listening.listener.scan();
        }
        json!({
            "midi": ports.collect::<Vec<_>>(),
            "serial": serial_ports(Path::new("/dev")),
            "problem": problem,
        })
    }

    /// Listens to every device, or to none any more.
    pub fn listen(&mut self, wanted: bool) {
        if !wanted {
            self.listening = None;
        } else if self.listening.is_none()
            && !matches!(self.backend, Some(Err(_)))
            && let Ok(backend) = (self.open)()
        {
            let (heard, received) = mpsc::channel();
            let mut listener = Listener::new(backend, heard);
            listener.scan();
            self.listening = Some(Listening { listener, received });
        }
    }

    /// Watches the free pins of the Pi for a contact that closes, or stops.
    /// Returns why it cannot.
    pub fn find_pins(&mut self, wanted: bool, dir: &Path) -> Option<&str> {
        if !wanted {
            self.pins = None;
            return None;
        }
        let open =
            |pins: &[u8]| gpio::open_contacts(pins).map(|pins| Box::new(pins) as Box<dyn Contacts>);
        let pins = self
            .pins
            .get_or_insert_with(|| Finder::new(&used(dir), open));
        pins.as_ref().err().map(String::as_str)
    }

    /// What has come since the last call. A pin only says that it closes.
    pub fn heard(&mut self) -> Vec<Value> {
        let messages = self.listening.iter().flat_map(|listening| {
            listening.received.try_iter().filter_map(|heard| {
                let mut said = described(&heard.message)?;
                said["port"] = json!(heard.port);
                Some(said)
            })
        });
        let mut said: Vec<Value> = messages.collect();
        let pins = self.pins.as_mut().and_then(|pins| pins.as_mut().ok());
        let pins = pins.map(Finder::closed).unwrap_or_default();
        said.extend(pins.iter().map(|pin| json!({ "type": "pin", "pin": pin })));
        said
    }
}

/// With whether each one sends and receives.
fn ports(backend: &mut impl Backend) -> Vec<(Port, bool, bool)> {
    let inputs = backend.inputs();
    let mut ports: Vec<_> = inputs.into_iter().map(|port| (port, true, false)).collect();
    for output in backend.outputs() {
        match ports.iter_mut().find(|(port, ..)| port.id == output.id) {
            Some((_, _, receives)) => *receives = true,
            None => ports.push((output, false, true)),
        }
    }
    ports
}

/// Those where a DIN socket can be wired.
fn serial_ports(dev: &Path) -> Vec<String> {
    let files = fs::read_dir(dev).into_iter().flatten().flatten();
    let names = files.filter_map(|file| file.file_name().into_string().ok());
    let mut names: Vec<_> = names
        .filter(|name| name.starts_with("ttyAMA") || name.starts_with("ttyS"))
        .collect();
    names.sort();
    names
}

/// The pins that the configuration in `dir` uses.
fn used(dir: &Path) -> BTreeSet<u8> {
    let Ok(config) = config::load_hardware(dir) else {
        // Nobody knows what they do.
        return FREE.into();
    };
    let mut used = BTreeSet::new();
    for input in config.hardware.inputs.values() {
        match input {
            Input::Switch { pins, .. } => add(pins, &mut used),
            Input::Encoder { pins, .. } => add(pins, &mut used),
            // The chip selects of the second bus.
            Input::Adc { bus, .. } if bus.bus == 1 => used.extend(16..=18),
            _ => {}
        }
    }
    used
}

fn add<const N: usize>(pins: &Pins<N>, used: &mut BTreeSet<u8>) {
    match pins {
        Pins::Pi(pins) => used.extend(pins),
        Pins::Expander(chip, _) => {
            used.insert(chip.interrupt);
        }
    }
}

/// Watches the pins that nothing uses.
struct Finder {
    contacts: Box<dyn Contacts>,
}

impl Finder {
    fn new(
        used: &BTreeSet<u8>,
        open: impl Fn(&[u8]) -> Result<Box<dyn Contacts>, String>,
    ) -> Result<Self, String> {
        let mut problem = "no pin is free".to_owned();
        let pins = FREE.into_iter().filter(|pin| !used.contains(pin));
        // Another program may use some of them.
        let pins: Vec<u8> = pins
            .filter(|pin| match open(&[*pin]) {
                Ok(_) => true,
                Err(error) => {
                    problem = error;
                    false
                }
            })
            .collect();
        if pins.is_empty() {
            return Err(problem);
        }
        let contacts = open(&pins)?;
        Ok(Self { contacts })
    }

    /// The pins that have closed since the last call, each given once.
    fn closed(&mut self) -> BTreeSet<u8> {
        let mut pins = BTreeSet::new();
        // A wire in the air could change without an end.
        for _ in 0..1000 {
            match self.contacts.next(Duration::ZERO) {
                Ok(Some((pin, true))) => {
                    pins.insert(pin);
                }
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => break,
            }
        }
        pins
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io;

    use super::*;
    use crate::test_support::FakeBackend;

    thread_local! {
        static PLUGGED: RefCell<Option<FakeBackend>> = const { RefCell::new(None) };
    }

    fn open() -> Result<FakeBackend, String> {
        PLUGGED.with_borrow(|plugged| plugged.clone().ok_or_else(|| "no sequencer".into()))
    }

    #[test]
    fn devices_are_shown_and_heard() {
        let mut ears = Ears::new(open);
        assert_eq!(ears.ports()["problem"], "no sequencer");
        ears.listen(true);
        assert_eq!(ears.heard(), [Value::Null; 0]);

        let fake = FakeBackend::default();
        PLUGGED.set(Some(fake.clone()));
        let mut ears = Ears::new(open);
        fake.plug_input("1", "MPK mini");
        fake.plug_output("1", "MPK mini");
        fake.plug_input("2", "Pads");
        fake.plug_output("3", "Synth");
        let ports = ears.ports();
        assert_eq!(ports["problem"], Value::Null);
        let port = |name: &str, sends: bool, receives: bool| json!({ "name": name, "usb": null, "sends": sends, "receives": receives });
        let expected = [
            port("MPK mini", true, true),
            port("Pads", true, false),
            port("Synth", false, true),
        ];
        assert_eq!(ports["midi"], json!(expected));
        // Looking is not listening.
        assert!(!fake.is_open("1"));

        ears.listen(true);
        fake.receive("1", &[0xF8]);
        fake.receive("1", &[0xB0, 16, 90]);
        fake.receive("2", &[0x99, 36, 0]);
        assert_eq!(
            ears.heard(),
            [
                json!({ "type": "cc", "channel": 1, "cc": 16, "value": 90, "control": { "type": "cc", "channel": 1, "cc": 16 }, "port": "MPK mini" }),
                json!({ "type": "note", "channel": 10, "note": 36, "value": 0, "port": "Pads" }),
            ]
        );
        ears.listen(false);
        assert!(!fake.is_open("1"));
    }

    /// The pins of the Pi, of which GPIO4 is taken by something else.
    struct Fake(Vec<(u8, bool)>);

    impl Contacts for Fake {
        fn next(&mut self, _: Duration) -> io::Result<Option<(u8, bool)>> {
            Ok(self.0.pop())
        }

        fn is_closed(&mut self, _: u8) -> io::Result<bool> {
            Ok(false)
        }
    }

    fn pins(pins: &[u8]) -> Result<Box<dyn Contacts>, String> {
        if pins.contains(&4) {
            return Err("GPIO4 is busy".into());
        }
        assert!(!pins.contains(&5));
        Ok(Box::new(Fake(vec![
            (17, false),
            (17, true),
            (17, false),
            (17, true),
        ])))
    }

    #[test]
    fn a_contact_is_found_among_the_free_pins() {
        let mut finder = Finder::new(&BTreeSet::from([5]), pins).unwrap();
        assert_eq!(finder.closed(), BTreeSet::from([17]));
        assert_eq!(finder.closed(), BTreeSet::new());
        let all_but_4 = FREE.into_iter().filter(|pin| *pin != 4).collect();
        let error = Finder::new(&all_but_4, pins).err().unwrap();
        assert_eq!(error, "GPIO4 is busy");
        assert!(Finder::new(&FREE.into(), pins).is_err());
    }

    #[test]
    fn the_pins_of_the_configuration_are_left_alone() {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let used = |example: &str| used(&examples.join(example));
        assert_eq!(used("14-wired-encoder"), BTreeSet::from([5, 6, 13]));
        assert!(!used("02-gpio").is_empty());
        assert_eq!(used("missing"), BTreeSet::from(FREE));
    }

    #[test]
    fn serial_ports_are_those_of_the_header() {
        let dev = std::env::temp_dir().join(format!("midiweaver-{}-dev", std::process::id()));
        fs::create_dir_all(&dev).unwrap();
        for name in ["ttyS0", "ttyAMA0", "tty1", "null"] {
            fs::write(dev.join(name), "").unwrap();
        }
        assert_eq!(serial_ports(&dev), ["ttyAMA0", "ttyS0"]);
        fs::remove_dir_all(dev).unwrap();
    }
}
