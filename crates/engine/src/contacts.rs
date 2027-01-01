//! Watches the switches and the encoders wired to the Pi, away from the
//! real-time thread: one [`Chip`] per MCP23017 and one [`Direct`] for the pins
//! of the Pi, each with its own thread.

use std::collections::BTreeMap;
use std::io;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use midiweaver_core::config::{Bank, Config, ExpanderPin, Input, Pins};
use midiweaver_core::quadrature::Decoder;
use midiweaver_core::router::{PortId, Router};
use midiweaver_io::expander::{Registers, configure, read_ports};
use midiweaver_io::gpio::{self, Interrupt};

use crate::engine::Event;

/// The pins are also read this often, should a change be lost.
const FALLBACK: Duration = Duration::from_millis(500);
/// Reads in a row while INTA stays low, not to loop forever on a wiring fault.
const REREADS: u8 = 4;

/// What is wired to pins of type `P`.
enum Part<P> {
    Switch {
        id: PortId,
        pin: P,
        closed: bool,
    },
    Encoder {
        id: PortId,
        pins: [P; 2],
        decoder: Decoder,
    },
}

impl<P: Copy> Part<P> {
    /// `None` for what is not wired to such pins. `one` and `two` choose them.
    fn new(
        id: PortId,
        input: &Input,
        one: impl Fn(&Pins<1>) -> Option<[P; 1]>,
        two: impl Fn(&Pins<2>) -> Option<[P; 2]>,
    ) -> Option<Self> {
        Some(match input {
            Input::Switch { pins, .. } => {
                let [pin] = one(pins)?;
                Self::Switch {
                    id,
                    pin,
                    closed: false,
                }
            }
            Input::Encoder {
                pins,
                clicks_per_pulse,
                ..
            } => Self::Encoder {
                id,
                pins: two(pins)?,
                decoder: Decoder::new(*clicks_per_pulse),
            },
            _ => return None,
        })
    }

    /// Takes the state at startup, and returns that of a switch.
    fn start(&mut self, is_closed: impl Fn(P) -> bool) -> Option<(PortId, bool)> {
        match self {
            Self::Switch { id, pin, closed } => {
                *closed = is_closed(*pin);
                Some((*id, *closed))
            }
            Self::Encoder { pins, decoder, .. } => {
                decoder.reset(pins.map(is_closed));
                None
            }
        }
    }

    fn read(&mut self, is_closed: impl Fn(P) -> bool) -> Option<Event> {
        match self {
            Self::Switch { id, pin, closed } => {
                let new = is_closed(*pin);
                (std::mem::replace(closed, new) != new).then_some(Event::Switch(*id, new))
            }
            Self::Encoder { id, pins, decoder } => {
                let clicks = decoder.read(pins.map(is_closed));
                (clicks != 0).then_some(Event::Turn(*id, clicks))
            }
        }
    }
}

/// Something with a thread of its own.
pub trait Watch: Send {
    /// Returns the state of the switches.
    fn start(&mut self) -> Result<Vec<(PortId, bool)>, String>;

    /// Waits for a change and passes it on. Returns a new problem.
    fn watch(&mut self, events: &Sender<Event>) -> Option<String>;
}

/// Reports a failure once, until a reading goes through again.
fn once(result: io::Result<()>, failed: &mut bool, name: &str) -> Option<String> {
    let Err(error) = result else {
        *failed = false;
        return None;
    };
    let problem = (!*failed).then(|| format!("{name}: {error}"));
    *failed = true;
    // A broken GPIO would not wait.
    thread::sleep(FALLBACK);
    problem
}

/// The pins of the Pi itself.
pub struct Direct<C> {
    contacts: C,
    /// By GPIO number.
    closed: [bool; 28],
    used: Vec<u8>,
    parts: Vec<Part<u8>>,
    failed: bool,
}

/// Opens the pins of the Pi that the configured inputs use, if any.
pub fn open_direct<C: gpio::Contacts>(
    config: &Config,
    router: &Router,
    open: impl FnOnce(&[u8]) -> Result<C, String>,
) -> Result<Option<Direct<C>>, String> {
    let mut used = Vec::new();
    let mut parts = Vec::new();
    for (name, input) in &config.hardware.inputs {
        let id = known(router, name);
        if let Some(part) = Part::new(id, input, on_the_pi, on_the_pi) {
            match &part {
                Part::Switch { pin, .. } => used.push(*pin),
                Part::Encoder { pins, .. } => used.extend(pins),
            }
            parts.push(part);
        }
    }
    if parts.is_empty() {
        return Ok(None);
    }
    Ok(Some(Direct {
        contacts: open(&used)?,
        closed: [false; 28],
        used,
        parts,
        failed: false,
    }))
}

const fn on_the_pi<const N: usize>(pins: &Pins<N>) -> Option<[u8; N]> {
    match pins {
        Pins::Pi(numbers) => Some(*numbers),
        Pins::Expander(..) => None,
    }
}

fn known(router: &Router, name: &str) -> PortId {
    router
        .input(name)
        .expect("the router knows every configured port")
}

impl<C: gpio::Contacts> Direct<C> {
    fn read_all(&mut self) -> io::Result<()> {
        for number in &self.used {
            self.closed[usize::from(*number)] = self.contacts.is_closed(*number)?;
        }
        Ok(())
    }

    fn wait_and_read(&mut self, events: &Sender<Event>) -> io::Result<()> {
        // One change at a time: their order gives the direction of an encoder.
        match self.contacts.next(FALLBACK)? {
            Some((number, closed)) => self.closed[usize::from(number)] = closed,
            None => self.read_all()?,
        }
        for part in &mut self.parts {
            if let Some(event) = part.read(|number| self.closed[usize::from(number)]) {
                let _ = events.send(event);
            }
        }
        Ok(())
    }
}

impl<C: gpio::Contacts> Watch for Direct<C> {
    fn start(&mut self) -> Result<Vec<(PortId, bool)>, String> {
        self.read_all()
            .map_err(|error| format!("GPIO of the Pi: {error}"))?;
        let parts = self.parts.iter_mut();
        Ok(parts
            .filter_map(|part| part.start(|number| self.closed[usize::from(number)]))
            .collect())
    }

    fn watch(&mut self, events: &Sender<Event>) -> Option<String> {
        let result = self.wait_and_read(events);
        once(result, &mut self.failed, "GPIO of the Pi")
    }
}

/// Index of the port of an MCP23017, and bit of the pin in it.
type Bit = (usize, u8);

pub struct Chip<R, I> {
    name: String,
    registers: R,
    interrupt: I,
    parts: Vec<Part<Bit>>,
    failed: bool,
}

/// Opens the chips that the configured inputs use, and their interrupts.
pub fn open_chips<R: Registers, I: Interrupt>(
    config: &Config,
    router: &Router,
    mut registers: impl FnMut(u8, u8) -> Result<R, String>,
    mut interrupt: impl FnMut(u8) -> Result<I, String>,
) -> Result<Vec<Chip<R, I>>, String> {
    // Bus, address and interrupt.
    let mut chips: BTreeMap<(u8, u8, u8), Vec<Part<Bit>>> = BTreeMap::new();
    for (name, input) in &config.hardware.inputs {
        let (Input::Switch {
            pins: Pins::Expander(chip, _),
            ..
        }
        | Input::Encoder {
            pins: Pins::Expander(chip, _),
            ..
        }) = input
        else {
            continue;
        };
        let key = (chip.i2c_bus, chip.address, chip.interrupt);
        let part = Part::new(known(router, name), input, on_a_chip, on_a_chip);
        chips.entry(key).or_default().extend(part);
    }
    chips
        .into_iter()
        .map(|((bus, address, gpio), parts)| {
            Ok(Chip {
                name: format!("MCP23017 at {address:#04x} on i2c-{bus}"),
                registers: registers(bus, address)?,
                interrupt: interrupt(gpio)?,
                parts,
                failed: false,
            })
        })
        .collect()
}

fn on_a_chip<const N: usize>(pins: &Pins<N>) -> Option<[Bit; N]> {
    let bit = |pin: ExpanderPin| {
        let port = match pin.bank {
            Bank::A => 0,
            Bank::B => 1,
        };
        (port, 1 << pin.number)
    };
    match pins {
        Pins::Pi(_) => None,
        Pins::Expander(_, pins) => Some(pins.map(bit)),
    }
}

/// Active low.
const fn is_closed(ports: [u8; 2], (port, mask): Bit) -> bool {
    ports[port] & mask == 0
}

impl<R: Registers, I: Interrupt> Chip<R, I> {
    fn wait_and_read(&mut self, events: &Sender<Event>) -> io::Result<()> {
        self.interrupt.wait(FALLBACK)?;
        for _ in 0..REREADS {
            let ports = read_ports(&mut self.registers)?;
            for part in &mut self.parts {
                if let Some(event) = part.read(|bit| is_closed(ports, bit)) {
                    let _ = events.send(event);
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

impl<R: Registers, I: Interrupt> Watch for Chip<R, I> {
    /// Also configures the chip.
    fn start(&mut self) -> Result<Vec<(PortId, bool)>, String> {
        let ports = configure(&mut self.registers)
            .and_then(|()| read_ports(&mut self.registers))
            .map_err(|error| format!("{}: {error}: check its wiring", self.name))?;
        let parts = self.parts.iter_mut();
        Ok(parts
            .filter_map(|part| part.start(|bit| is_closed(ports, bit)))
            .collect())
    }

    fn watch(&mut self, events: &Sender<Event>) -> Option<String> {
        let result = self.wait_and_read(events);
        once(result, &mut self.failed, &self.name)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel, sync_channel};
    use std::sync::{Arc, Mutex};

    use midiweaver_core::config::Reads;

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
        let mut chips = open_chips(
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
            engine.handle(Event::Initial(input, closed), Duration::ZERO);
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

    /// The changes to come, and the state of the pins.
    #[derive(Default)]
    struct Header {
        changes: Vec<(u8, bool)>,
        closed: Vec<u8>,
        broken: bool,
    }

    #[derive(Clone, Default)]
    struct FakeHeader(Arc<Mutex<Header>>);

    impl gpio::Contacts for FakeHeader {
        fn next(&mut self, _: Duration) -> io::Result<Option<(u8, bool)>> {
            let mut header = self.0.lock().unwrap();
            if header.broken {
                return Err(io::Error::other("broken"));
            }
            Ok((!header.changes.is_empty()).then(|| header.changes.remove(0)))
        }

        fn is_closed(&mut self, number: u8) -> io::Result<bool> {
            Ok(self.0.lock().unwrap().closed.contains(&number))
        }
    }

    #[test]
    fn the_pins_of_the_pi_give_notes_and_clicks() {
        let config = config("14-wired-encoder");
        let router = Router::new(&config);
        let [encoder, push] = ["encoder", "push"].map(|name| router.input(name).unwrap());
        let header = FakeHeader::default();
        let mut direct = open_direct(&config, &router, |used| {
            assert_eq!(used, [5, 6, 13]);
            Ok(header.clone())
        })
        .unwrap()
        .unwrap();
        assert_eq!(direct.start().unwrap(), [(push, false)]);

        let (events, received) = channel();
        let mut watch = |changes: &[(u8, bool)]| {
            header.0.lock().unwrap().changes = changes.to_vec();
            for _ in changes {
                assert_eq!(direct.watch(&events), None);
            }
            let found: Vec<_> = received
                .try_iter()
                .map(|event| match event {
                    Event::Turn(id, clicks) => (id, clicks),
                    Event::Switch(id, closed) => (id, i16::from(closed)),
                    _ => panic!("unexpected event"),
                })
                .collect();
            found
        };
        // The first pin closes first to the right.
        let right = [(5, true), (6, true), (5, false), (6, false)];
        assert_eq!(watch(&right), [(encoder, 1)]);
        let left = [(6, true), (5, true), (6, false), (5, false)];
        assert_eq!(watch(&left), [(encoder, -1)]);
        assert_eq!(watch(&[(13, true), (13, false)]), [(push, 1), (push, 0)]);

        // A change that was lost is found later.
        header.0.lock().unwrap().closed.push(13);
        assert_eq!(direct.watch(&events), None);
        assert!(matches!(received.try_recv(), Ok(Event::Switch(id, true)) if id == push));

        header.0.lock().unwrap().broken = true;
        let problem = Some("GPIO of the Pi: broken".into());
        assert_eq!(direct.watch(&events), problem);
        assert_eq!(direct.watch(&events), None);
    }

    #[test]
    fn a_pedal_closed_at_rest_is_heard_from_its_first_press() {
        let config = config("29-pedals");
        let router = Router::new(&config);
        let header = FakeHeader::default();
        header.0.lock().unwrap().closed = vec![22, 23];
        let mut direct = open_direct(&config, &router, |_| Ok(header.clone()))
            .unwrap()
            .unwrap();
        let output = router.output("synth").unwrap();
        let mut engine = Engine::new(router, 1, sync_channel(1).0, false);
        let sink = FakeSink::default();
        let connected = Event::OutputConnected(output, Box::new(sink.clone()));
        engine.handle(connected, Duration::ZERO);
        for (input, closed) in direct.start().unwrap() {
            engine.handle(Event::Initial(input, closed), Duration::ZERO);
        }
        assert!(sink.take().is_empty());

        // Pressed, then pulled out: the socket closes the contact.
        let (events, received) = channel();
        for (at, closed, value) in [(100, false, 127), (200, true, 0)] {
            header.0.lock().unwrap().changes = vec![(22, closed)];
            assert_eq!(direct.watch(&events), None);
            pump(&mut engine, &received, at);
            assert_eq!(sink.take(), [[0xB0, 66, value]]);
        }
    }

    #[test]
    fn nothing_is_opened_without_a_pin_of_the_pi() {
        let config = config("02-gpio");
        let router = Router::new(&config);
        let direct = open_direct::<FakeHeader>(&config, &router, |_| panic!("opened"));
        assert!(direct.unwrap().is_none());
    }

    #[test]
    fn a_chip_can_have_encoders() {
        let mut config = config("02-gpio");
        let Some(Input::Switch {
            pins: Pins::Expander(chip, _),
            ..
        }) = config.hardware.inputs.get("button")
        else {
            panic!("not on a chip");
        };
        let pin = |number| ExpanderPin {
            bank: Bank::A,
            number,
        };
        let encoder = Input::Encoder {
            pins: Pins::Expander(*chip, [pin(1), pin(2)]),
            clicks_per_pulse: 2,
            reads: Reads::Unipolar,
            steps: 64,
        };
        config.hardware.inputs.insert("encoder".into(), encoder);
        let router = Router::new(&config);
        let id = router.input("encoder").unwrap();
        let fake = Fake::default();
        let registers = |_, _| Ok(fake.clone());
        let mut chips = open_chips(&config, &router, registers, |_| Ok(fake.clone())).unwrap();
        // The switch and the encoder share it.
        assert_eq!(chips.len(), 1);
        assert_eq!(chips[0].start().unwrap().len(), 1);

        let (events, received) = channel();
        let mut clicks = Vec::new();
        for closed in [0b010, 0b110, 0b100, 0b000, 0b100, 0b110] {
            fake.set(closed);
            chips[0].watch(&events);
            clicks.extend(received.try_iter().map(|event| match event {
                Event::Turn(encoder, clicks) if encoder == id => clicks,
                _ => panic!("unexpected event"),
            }));
        }
        assert_eq!(clicks, [1, 1, -1]);
    }
}
