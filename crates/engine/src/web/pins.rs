//! Finds the pins of a contact that someone closes, among those that nothing uses.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Input, Pins};
use midiweaver_io::gpio::{self, Contacts};

/// The GPIOs where a contact is looked for. A sound card or a bus may use the
/// others without `hardware.toml` saying so, and would stop working.
const FREE: [u8; 12] = [4, 5, 6, 12, 13, 17, 22, 23, 24, 25, 26, 27];

/// The pins that are watched, if they are.
#[derive(Default)]
pub struct Search {
    /// With the problem, not to try again and again.
    pins: Option<Result<Finder, String>>,
}

impl Search {
    /// Watches the free pins of the Pi for a contact that closes, or stops.
    /// Returns why it cannot.
    pub fn find(&mut self, wanted: bool, dir: &Path) -> Option<&str> {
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

    /// The pins that have closed since the last call.
    pub fn closed(&mut self) -> BTreeSet<u8> {
        let pins = self.pins.as_mut().and_then(|pins| pins.as_mut().ok());
        pins.map(Finder::closed).unwrap_or_default()
    }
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
    use std::io;

    use super::*;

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
}
