//! Watches the switches, away from the real-time thread: one [`Chip`] per
//! MCP23017, each with its own thread.

use std::collections::BTreeMap;
use std::io;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use midiweaver_core::config::{Bank, Config, Input};
use midiweaver_core::router::{PortId, Router};
use midiweaver_io::expander::{Interrupt, Registers, configure, read_ports};

use crate::engine::Event;

/// The chip is also read this often, should an interrupt be lost.
const FALLBACK: Duration = Duration::from_millis(500);
/// Reads in a row while INTA stays low, not to loop forever on a wiring fault.
const REREADS: u8 = 4;

struct Switch {
    id: PortId,
    /// Index of the port, and bit of the pin in it.
    port: usize,
    mask: u8,
    closed: bool,
}

pub struct Chip<R, I> {
    name: String,
    registers: R,
    interrupt: I,
    switches: Vec<Switch>,
    /// A failure is reported once, until a reading goes through again.
    failed: bool,
}

/// Opens the chips that the configured switches use, and their interrupts.
pub fn open<R: Registers, I: Interrupt>(
    config: &Config,
    router: &Router,
    mut registers: impl FnMut(u8, u8) -> Result<R, String>,
    mut interrupt: impl FnMut(u8) -> Result<I, String>,
) -> Result<Vec<Chip<R, I>>, String> {
    // Bus, address and interrupt.
    let mut chips: BTreeMap<(u8, u8, u8), Vec<Switch>> = BTreeMap::new();
    for (name, input) in &config.hardware.inputs {
        let Input::Switch { chip, pin, .. } = input else {
            continue;
        };
        let key = (chip.i2c_bus, chip.address, chip.interrupt);
        chips.entry(key).or_default().push(Switch {
            id: router
                .input(name)
                .expect("the router knows every configured port"),
            port: match pin.bank {
                Bank::A => 0,
                Bank::B => 1,
            },
            mask: 1 << pin.number,
            closed: false,
        });
    }
    chips
        .into_iter()
        .map(|((bus, address, gpio), switches)| {
            Ok(Chip {
                name: format!("MCP23017 at {address:#04x} on i2c-{bus}"),
                registers: registers(bus, address)?,
                interrupt: interrupt(gpio)?,
                switches,
                failed: false,
            })
        })
        .collect()
}

impl<R: Registers, I: Interrupt> Chip<R, I> {
    /// Configures the chip and returns the state of its switches.
    pub fn start(&mut self) -> Result<Vec<(PortId, bool)>, String> {
        let ports = configure(&mut self.registers)
            .and_then(|()| read_ports(&mut self.registers))
            .map_err(|error| format!("{}: {error}: check its wiring", self.name))?;
        Ok(self
            .switches
            .iter_mut()
            .map(|switch| {
                switch.closed = ports[switch.port] & switch.mask == 0;
                (switch.id, switch.closed)
            })
            .collect())
    }

    /// Waits for a change and passes it on. Returns a new problem.
    pub fn watch(&mut self, events: &Sender<Event>) -> Option<String> {
        match self.wait_and_read(events) {
            Ok(()) => {
                self.failed = false;
                None
            }
            Err(error) => {
                let problem = (!self.failed).then(|| format!("{}: {error}", self.name));
                self.failed = true;
                // A broken GPIO would not wait.
                thread::sleep(FALLBACK);
                problem
            }
        }
    }

    fn wait_and_read(&mut self, events: &Sender<Event>) -> io::Result<()> {
        self.interrupt.wait(FALLBACK)?;
        for _ in 0..REREADS {
            let ports = read_ports(&mut self.registers)?;
            for switch in &mut self.switches {
                // Active low.
                let closed = ports[switch.port] & switch.mask == 0;
                if closed != switch.closed {
                    switch.closed = closed;
                    let _ = events.send(Event::Switch(switch.id, closed));
                }
            }
            // A pin that changed during the reading keeps INTA low, without a
            // new edge.
            if !self.interrupt.pending()? {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel, sync_channel};
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::engine::Engine;
    use crate::test_support::{FakeSink, config};

    #[derive(Default)]
    struct State {
        /// Pins of port A and B that are connected to ground.
        closed: [u8; 2],
        broken: bool,
        pending: u8,
        reads: u32,
    }

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<State>>);

    impl Fake {
        fn set(&self, closed_a: u8) {
            self.0.lock().unwrap().closed = [closed_a, 0];
        }
    }

    impl Registers for Fake {
        fn read(&mut self, register: u8) -> io::Result<u8> {
            let mut state = self.0.lock().unwrap();
            if state.broken {
                return Err(io::Error::other("broken"));
            }
            state.reads += 1;
            Ok(!state.closed[usize::from(register & 1)])
        }

        fn write(&mut self, _: u8, _: u8) -> io::Result<()> {
            Ok(())
        }
    }

    impl Interrupt for Fake {
        fn wait(&mut self, _: Duration) -> io::Result<()> {
            Ok(())
        }

        fn pending(&mut self) -> io::Result<bool> {
            let mut state = self.0.lock().unwrap();
            let pending = state.pending > 0;
            state.pending = state.pending.saturating_sub(1);
            Ok(pending)
        }
    }

    /// The GPIO example, with the switch in the given state at startup.
    fn rig(closed: bool) -> (Fake, Chip<Fake, Fake>, Engine, FakeSink) {
        let config = config("02-gpio");
        let router = Router::new(&config);
        let fake = Fake::default();
        fake.set(u8::from(closed));
        let mut chips = open(
            &config,
            &router,
            |bus, address| {
                assert_eq!((bus, address), (1, 0x20));
                Ok(fake.clone())
            },
            |gpio| {
                assert_eq!(gpio, 17);
                Ok(fake.clone())
            },
        )
        .unwrap();
        let mut chip = chips.pop().unwrap();
        let output = router.output("synth").unwrap();
        let mut engine = Engine::new(router, 1, sync_channel(1).0, false);
        let sink = FakeSink::default();
        engine.handle(
            Event::OutputConnected(output, Box::new(sink.clone())),
            Duration::ZERO,
        );
        for (input, closed) in chip.start().unwrap() {
            engine.init_switch(input, closed);
        }
        (fake, chip, engine, sink)
    }

    fn pump(engine: &mut Engine, events: &Receiver<Event>, at_ms: u64) {
        let now = Duration::from_millis(at_ms);
        for event in events.try_iter() {
            engine.handle(event, now);
        }
        engine.poll(now);
    }

    #[test]
    fn pressing_and_releasing_sends_a_note() {
        let (fake, mut chip, mut engine, sink) = rig(false);
        let (events, received) = channel();

        fake.set(1);
        assert_eq!(chip.watch(&events), None);
        pump(&mut engine, &received, 100);
        assert_eq!(sink.take(), [[0x99, 36, 100]]);

        // Released during the debounce: sent when it ends.
        fake.set(0);
        chip.watch(&events);
        pump(&mut engine, &received, 102);
        assert!(sink.take().is_empty());
        assert_eq!(engine.next_deadline(), Some(Duration::from_millis(110)));
        pump(&mut engine, &received, 110);
        assert_eq!(sink.take(), [[0x89, 36, 0]]);
    }

    #[test]
    fn a_switch_closed_at_startup_sends_nothing_until_it_opens() {
        let (fake, mut chip, mut engine, sink) = rig(true);
        let (events, received) = channel();

        chip.watch(&events);
        assert!(received.try_recv().is_err());
        fake.set(0);
        chip.watch(&events);
        pump(&mut engine, &received, 100);
        assert_eq!(sink.take(), [[0x89, 36, 0]]);
    }

    #[test]
    fn the_chip_is_read_again_while_the_interrupt_stays_low() {
        let (fake, mut chip, ..) = rig(false);
        let (events, _received) = channel();
        let reads = |pending| {
            let mut state = fake.0.lock().unwrap();
            state.pending = pending;
            state.reads = 0;
            drop(state);
        };

        reads(1);
        chip.watch(&events);
        assert_eq!(fake.0.lock().unwrap().reads, 4);
        reads(100);
        chip.watch(&events);
        assert_eq!(fake.0.lock().unwrap().reads, 8);
    }

    #[test]
    fn a_broken_chip_is_reported_once() {
        let (fake, mut chip, ..) = rig(false);
        let (events, _received) = channel();

        fake.0.lock().unwrap().broken = true;
        assert_eq!(
            chip.watch(&events),
            Some("MCP23017 at 0x20 on i2c-1: broken".into())
        );
        assert_eq!(chip.watch(&events), None);
        assert!(chip.start().is_err());
    }
}
