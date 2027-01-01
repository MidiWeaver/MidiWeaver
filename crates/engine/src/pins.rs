//! Finds the pins of a contact that someone closes, among those that nothing uses.

use std::collections::BTreeSet;
use std::time::Duration;

use midiweaver_core::config::{Hardware, Input, Pins};
use midiweaver_io::gpio::{self, Contacts};

/// The GPIOs where a contact is looked for. A sound card or a bus may use the
/// others without `hardware.toml` saying so, and would stop working.
const FREE: [u8; 12] = [4, 5, 6, 12, 13, 17, 22, 23, 24, 25, 26, 27];

/// Opens these pins, or says why it cannot.
pub type Open = fn(&[u8]) -> Result<Box<dyn Contacts>, String>;

pub fn header(pins: &[u8]) -> Result<Box<dyn Contacts>, String> {
    Ok(Box::new(gpio::open_contacts(pins)?))
}

/// The pins that are watched, if they are.
pub struct Search {
    open: Open,
    /// Those of the configuration. `None` while nobody knows what they do.
    used: Option<BTreeSet<u8>>,
    /// With the problem, not to try again and again.
    pins: Option<Result<Finder, String>>,
}

impl Search {
    pub const fn new(open: Open) -> Self {
        Self {
            open,
            used: None,
            pins: None,
        }
    }

    /// Lets go of every pin, and of those of `hardware` until the next call: they
    /// are about to be opened.
    pub fn reserve(&mut self, hardware: &Hardware) {
        self.pins = None;
        self.used = Some(used(hardware));
    }

    /// The pins that have closed since the last call. The first one only begins
    /// to watch them.
    pub fn closed(&mut self) -> Result<BTreeSet<u8>, String> {
        let Some(used) = &self.used else {
            return Err("the configuration has errors: nobody knows which pins are free".into());
        };
        let pins = self
            .pins
            .get_or_insert_with(|| Finder::new(used, self.open));
        match pins {
            Ok(finder) => Ok(finder.closed()),
            Err(problem) => Err(problem.clone()),
        }
    }

    pub const fn is_resting(&self) -> bool {
        self.pins.is_none()
    }

    pub fn close(&mut self) {
        self.pins = None;
    }
}

fn used(hardware: &Hardware) -> BTreeSet<u8> {
    let mut used = BTreeSet::new();
    for input in hardware.inputs.values() {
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
    fn new(used: &BTreeSet<u8>, open: Open) -> Result<Self, String> {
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
pub mod tests {
    use std::io;

    use super::*;
    use crate::test_support::config;

    /// The pins of the Pi, of which GPIO4 is taken by something else.
    struct Fake(Vec<Option<(u8, bool)>>);

    impl Contacts for Fake {
        fn next(&mut self, _: Duration) -> io::Result<Option<(u8, bool)>> {
            Ok(self.0.pop().flatten())
        }

        fn is_closed(&mut self, _: u8) -> io::Result<bool> {
            Ok(false)
        }
    }

    /// Someone presses twice what is wired to GPIO17, after the first look.
    pub fn pins(pins: &[u8]) -> Result<Box<dyn Contacts>, String> {
        if pins.contains(&4) {
            return Err("GPIO4 is busy".into());
        }
        let edges = [(17, false), (17, true), (17, false), (17, true)];
        let edges = edges.into_iter().filter(|(pin, _)| pins.contains(pin));
        Ok(Box::new(Fake(edges.map(Some).chain([None]).collect())))
    }

    #[test]
    fn a_contact_is_found_among_the_free_pins() {
        let mut finder = Finder::new(&BTreeSet::from([5]), pins).unwrap();
        assert_eq!(finder.closed(), BTreeSet::new());
        assert_eq!(finder.closed(), BTreeSet::from([17]));
        assert_eq!(finder.closed(), BTreeSet::new());
        let finds = |used: BTreeSet<u8>| Finder::new(&used, pins).map(drop);
        let all_but_4 = FREE.into_iter().filter(|pin| *pin != 4).collect();
        assert_eq!(finds(all_but_4), Err("GPIO4 is busy".into()));
        assert_eq!(finds(FREE.into()), Err("no pin is free".into()));
    }

    #[test]
    fn the_pins_of_the_configuration_are_left_alone() {
        let used = |example: &str| used(&config(example).hardware);
        assert_eq!(used("14-wired-encoder"), BTreeSet::from([5, 6, 13]));
        assert!(!used("02-gpio").is_empty());
    }

    #[test]
    fn the_engine_takes_its_pins_back() {
        let mut search = Search::new(pins);
        let error = search.closed().unwrap_err();
        assert!(error.contains("nobody knows"), "{error}");
        assert!(search.is_resting());
        search.reserve(&config("03-chord").hardware);
        assert_eq!(search.closed(), Ok([].into()));
        assert_eq!(search.closed(), Ok([17].into()));
        assert!(!search.is_resting());
        // GPIO17 is for the interrupt of the MCP23017.
        search.reserve(&config("02-gpio").hardware);
        assert!(search.is_resting());
        for _ in 0..2 {
            assert_eq!(search.closed(), Ok([].into()));
        }
        search.close();
        assert!(search.is_resting());
    }
}
