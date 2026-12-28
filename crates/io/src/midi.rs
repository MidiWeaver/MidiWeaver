//! MIDI ports, through the ALSA sequencer.

use std::fmt;

use midir::{MidiIO, MidiInput, MidiOutput};

const CLIENT: &str = "midiweaver";

/// The names of the ports present now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ports {
    /// Ports that send MIDI to the engine.
    pub inputs: Vec<String>,
    /// Ports the engine can send MIDI to.
    pub outputs: Vec<String>,
}

#[derive(Debug)]
pub struct Unavailable(midir::InitError);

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

/// Lists the MIDI ports.
///
/// # Errors
/// Fails if the ALSA sequencer cannot be opened.
pub fn ports() -> Result<Ports, Unavailable> {
    let input = MidiInput::new(CLIENT).map_err(Unavailable)?;
    let output = MidiOutput::new(CLIENT).map_err(Unavailable)?;
    Ok(Ports {
        inputs: names(&input),
        outputs: names(&output),
    })
}

/// A port unplugged while being listed has no name any more, and is skipped.
fn names<T: MidiIO>(midi: &T) -> Vec<String> {
    midi.ports()
        .iter()
        .filter_map(|port| midi.port_name(port).ok())
        .map(|name| stable_name(&name).to_owned())
        .collect()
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
    fn other_names_are_kept() {
        for name in ["KeyStep", "Clock 12:", "Time 1:x", "a :1", "Model 2:1b"] {
            assert_eq!(stable_name(name), name);
        }
    }
}
