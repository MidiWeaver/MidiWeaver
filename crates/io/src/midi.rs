//! MIDI ports, through the ALSA sequencer, and serial ports.
//!
//! The engine only sees the [`Backend`] trait, so that tests can use fake
//! devices.

use std::any::Any;
use std::fmt;
use std::path::Path;

use alsa::seq::Seq;
use midir::{MidiIO, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};

use crate::serial;
use crate::usb::{self, Usb};

const CLIENT: &str = "midiweaver";

/// A port present now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    /// Unique among the ports, and may change when the device is replugged.
    pub id: String,
    /// What `device` is matched against.
    pub name: String,
    /// The USB device behind the port, if there is one.
    pub usb: Option<Usb>,
}

/// An open output port.
pub trait Sink: Send {
    /// Sends one complete message.
    ///
    /// # Errors
    /// Fails if the device does not take it.
    fn send(&mut self, bytes: &[u8]) -> Result<(), String>;
}

/// Called with each complete message that an input receives.
pub type Receiver = Box<dyn FnMut(&[u8]) + Send>;

pub trait Backend {
    fn inputs(&mut self) -> Vec<Port>;
    fn outputs(&mut self) -> Vec<Port>;

    /// The port stays open until the returned value is dropped.
    ///
    /// # Errors
    /// Fails if the port cannot be opened.
    fn open_input(&mut self, port: &Port, receive: Receiver) -> Result<Box<dyn Any>, String>;

    /// # Errors
    /// Fails if the port cannot be opened.
    fn open_output(&mut self, port: &Port) -> Result<Box<dyn Sink>, String>;

    /// The serial port with this name, such as `ttyAMA0`, if it exists.
    fn serial(&mut self, name: &str) -> Option<Port>;

    /// Opens a port given by [`Self::serial`], to send MIDI.
    ///
    /// # Errors
    /// Fails if the port cannot be opened.
    fn open_serial(&mut self, port: &Port) -> Result<Box<dyn Sink>, String>;
}

#[derive(Debug)]
pub struct Unavailable(String);

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot access MIDI through ALSA ({}): check that /dev/snd/seq exists \
             and that your user is in the `audio` group",
            self.0
        )
    }
}

impl std::error::Error for Unavailable {}

pub struct Alsa {
    /// Only asked which sound card each port belongs to.
    seq: Seq,
    input: MidiInput,
    output: MidiOutput,
}

impl Alsa {
    /// # Errors
    /// Fails if the ALSA sequencer cannot be opened.
    pub fn new() -> Result<Self, Unavailable> {
        let unavailable = |error: &dyn fmt::Display| Unavailable(error.to_string());
        Ok(Self {
            input: MidiInput::new(CLIENT).map_err(|error| unavailable(&error))?,
            output: MidiOutput::new(CLIENT).map_err(|error| unavailable(&error))?,
            seq: Seq::open(None, None, false).map_err(|error| unavailable(&error))?,
        })
    }
}

impl Backend for Alsa {
    fn inputs(&mut self) -> Vec<Port> {
        with_usb(&self.seq, list(&self.input))
    }

    fn outputs(&mut self) -> Vec<Port> {
        with_usb(&self.seq, list(&self.output))
    }

    fn open_input(&mut self, port: &Port, mut receive: Receiver) -> Result<Box<dyn Any>, String> {
        let input = MidiInput::new(CLIENT).map_err(|error| error.to_string())?;
        let found = find(&input, port)?;
        let connection: MidiInputConnection<()> = input
            .connect(&found, "in", move |_, bytes, ()| receive(bytes), ())
            .map_err(|error| error.to_string())?;
        Ok(Box::new(connection))
    }

    fn open_output(&mut self, port: &Port) -> Result<Box<dyn Sink>, String> {
        let output = MidiOutput::new(CLIENT).map_err(|error| error.to_string())?;
        let found = find(&output, port)?;
        let connection = output
            .connect(&found, "out")
            .map_err(|error| error.to_string())?;
        Ok(Box::new(AlsaSink(connection)))
    }

    fn serial(&mut self, name: &str) -> Option<Port> {
        let path = format!("/dev/{name}");
        Path::new(&path).exists().then(|| Port {
            id: path.clone(),
            name: path,
            usb: None,
        })
    }

    fn open_serial(&mut self, port: &Port) -> Result<Box<dyn Sink>, String> {
        Ok(Box::new(serial::open(Path::new(&port.id))?))
    }
}

struct AlsaSink(MidiOutputConnection);

impl Sink for AlsaSink {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.0.send(bytes).map_err(|error| error.to_string())
    }
}

/// A port unplugged while being listed has no name any more, and is skipped.
/// The engine's own ports are left out.
fn list<T: MidiIO>(midi: &T) -> Vec<Port> {
    midi.ports()
        .iter()
        .filter_map(|port| midi.port_name(port).ok())
        .filter(|id| !id.starts_with("midiweaver:"))
        .map(|id| Port {
            name: stable_name(&id).to_owned(),
            id,
            usb: None,
        })
        .collect()
}

/// Adds what is known of the USB device behind each port.
fn with_usb(seq: &Seq, mut ports: Vec<Port>) -> Vec<Port> {
    for port in &mut ports {
        port.usb = client_number(&port.id)
            .and_then(|client| seq.get_any_client_info(client).ok())
            .and_then(|info| info.get_card().ok())
            .and_then(|card| usb::of_card(Path::new("/sys"), card));
    }
    ports
}

fn client_number(id: &str) -> Option<i32> {
    let (_, address) = id.rsplit_once(' ')?;
    address.split_once(':')?.0.parse().ok()
}

fn find<T: MidiIO>(midi: &T, wanted: &Port) -> Result<T::Port, String> {
    midi.ports()
        .into_iter()
        .find(|port| midi.port_name(port).is_ok_and(|id| id == wanted.id))
        .ok_or_else(|| "the port disappeared".to_owned())
}

/// ALSA names end with `<client>:<port>` numbers that change from one boot or
/// connection to the next: they are removed.
fn stable_name(name: &str) -> &str {
    let number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    match name.rsplit_once(' ') {
        Some((stable, address))
            if address
                .split_once(':')
                .is_some_and(|(client, port)| number(client) && number(port)) =>
        {
            stable
        }
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_numbers_are_removed() {
        assert_eq!(
            stable_name("KeyStep:KeyStep MIDI 1 24:0"),
            "KeyStep:KeyStep MIDI 1"
        );
        assert_eq!(stable_name("Synth:Port 128:12"), "Synth:Port");
    }

    #[test]
    fn client_numbers_are_read() {
        assert_eq!(client_number("KeyStep:KeyStep MIDI 1 24:0"), Some(24));
        assert_eq!(client_number("KeyStep"), None);
    }

    #[test]
    fn other_names_are_kept() {
        for name in ["KeyStep", "Clock 12:", "Time 1:x", "a :1", "Model 2:1b"] {
            assert_eq!(stable_name(name), name);
        }
    }
}
