//! Reads the potentiometers, away from the real-time thread.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::sync::mpsc::Sender;

use midiweaver_core::config::{Config, Input};
use midiweaver_core::router::{PortId, Router};
use midiweaver_io::spi::{Spi, read_mcp3008};

use crate::engine::Event;

struct Pot {
    name: String,
    id: PortId,
    /// Bus and chip select.
    chip: (u8, u8),
    channel: u8,
    /// The last reading passed on.
    last: Option<u16>,
    /// A failure is reported once, until a reading goes through again.
    failed: bool,
}

pub struct Pots<S> {
    chips: BTreeMap<(u8, u8), S>,
    pots: Vec<Pot>,
}

impl<S: Spi> Pots<S> {
    /// Opens the chips that the configured potentiometers use.
    pub fn new(
        config: &Config,
        router: &Router,
        mut open: impl FnMut(u8, u8) -> Result<S, String>,
    ) -> Result<Self, String> {
        let mut chips = BTreeMap::new();
        let mut pots = Vec::new();
        for (name, input) in &config.hardware.inputs {
            let Input::Adc { bus, channel, .. } = input else {
                continue;
            };
            let chip = (bus.bus, bus.chip_select);
            if let Entry::Vacant(entry) = chips.entry(chip) {
                entry.insert(open(chip.0, chip.1)?);
            }
            pots.push(Pot {
                name: name.clone(),
                id: router
                    .input(name)
                    .expect("the router knows every configured port"),
                chip,
                channel: *channel,
                last: None,
                failed: false,
            });
        }
        Ok(Self { chips, pots })
    }

    /// Reads every potentiometer and passes on those that changed. Returns the
    /// new problems.
    pub fn sample(&mut self, events: &Sender<Event>) -> Vec<String> {
        let mut problems = Vec::new();
        for pot in &mut self.pots {
            let Some(chip) = self.chips.get_mut(&pot.chip) else {
                continue;
            };
            match read_mcp3008(chip, pot.channel) {
                Ok(raw) => {
                    pot.failed = false;
                    if pot.last != Some(raw) {
                        pot.last = Some(raw);
                        let _ = events.send(Event::Adc(pot.id, raw));
                    }
                }
                Err(error) => {
                    if !pot.failed {
                        problems.push(format!("input {}: cannot read: {error}", pot.name));
                    }
                    pot.failed = true;
                }
            }
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::mpsc::{Receiver, channel, sync_channel};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::*;
    use crate::engine::Engine;
    use crate::test_support::{FakeSink, config};

    /// The readings of the eight channels, or a broken bus.
    #[derive(Clone, Default)]
    struct FakeChip(Arc<Mutex<([u16; 8], bool)>>);

    impl FakeChip {
        fn turn(&self, raw: u16) {
            self.0.lock().unwrap().0[0] = raw;
        }

        fn fail(&self, fail: bool) {
            self.0.lock().unwrap().1 = fail;
        }
    }

    impl Spi for FakeChip {
        fn transfer(&mut self, out: &[u8], back: &mut [u8]) -> io::Result<()> {
            let state = self.0.lock().unwrap();
            if state.1 {
                return Err(io::Error::other("broken"));
            }
            let [high, low] = state.0[usize::from((out[1] >> 4) & 7)].to_be_bytes();
            back.copy_from_slice(&[0, high, low]);
            Ok(())
        }
    }

    fn pump(engine: &mut Engine, events: &Receiver<Event>) {
        for event in events.try_iter() {
            engine.handle(event, Duration::ZERO);
        }
    }

    #[test]
    fn turning_a_pot_sends_control_changes() {
        let config = config("02-gpio");
        let router = Router::new(&config);
        let chip = FakeChip::default();
        let mut pots = Pots::new(&config, &router, |bus, chip_select| {
            assert_eq!((bus, chip_select), (0, 0));
            Ok(chip.clone())
        })
        .unwrap();
        let output = router.output("synth").unwrap();
        let mut engine = Engine::new(router, 1, sync_channel(1).0, false);
        let sink = FakeSink::default();
        engine.handle(
            Event::OutputConnected(output, Box::new(sink.clone())),
            Duration::ZERO,
        );
        let (events, received) = channel();

        // The position at startup.
        chip.turn(1023);
        assert!(pots.sample(&events).is_empty());
        pump(&mut engine, &received);
        assert_eq!(sink.take(), [[0xB0, 91, 127]]);

        // Nothing moved: not even an event.
        pots.sample(&events);
        assert!(received.try_recv().is_err());

        chip.turn(0);
        pots.sample(&events);
        pump(&mut engine, &received);
        assert_eq!(sink.take(), [[0xB0, 91, 0]]);
    }

    #[test]
    fn a_broken_bus_is_reported_once() {
        let config = config("02-gpio");
        let router = Router::new(&config);
        let chip = FakeChip::default();
        let mut pots = Pots::new(&config, &router, |_, _| Ok(chip.clone())).unwrap();
        let (events, received) = channel();

        chip.fail(true);
        assert_eq!(pots.sample(&events), ["input pot: cannot read: broken"]);
        assert!(pots.sample(&events).is_empty());
        assert!(received.try_recv().is_err());
        chip.fail(false);
        pots.sample(&events);
        assert!(received.try_recv().is_ok());
        chip.fail(true);
        assert_eq!(pots.sample(&events).len(), 1);
    }

    #[test]
    fn a_chip_that_cannot_be_opened_stops_the_start() {
        let config = config("02-gpio");
        let router = Router::new(&config);
        let pots = Pots::<FakeChip>::new(&config, &router, |_, _| Err("no SPI".into()));
        assert_eq!(pots.err(), Some("no SPI".into()));
    }
}
