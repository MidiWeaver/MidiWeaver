//! What feeds the engine: the devices, the potentiometers and the contacts of a
//! configuration, each away from the real-time thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use midiweaver_core::config::{Config, Hardware, Input};
use midiweaver_core::router::Router;
use midiweaver_io::midi::Alsa;
use midiweaver_io::{expander, gpio, spi};
use signal_hook::consts::{SIGINT, SIGTERM, SIGUSR1};
use signal_hook::iterator::Signals;

use crate::contacts::{self, Watch};
use crate::devices::{Devices, Notice};
use crate::engine::Event;
use crate::pots::Pots;

/// How often potentiometers are read.
const SAMPLE: Duration = Duration::from_millis(2);

/// The hardware of a configuration, once it is open. Its inputs end with it.
pub trait Rig {
    /// Connects the devices that appeared and drops those that are gone.
    fn scan(&mut self) -> Vec<Notice>;

    /// Ends the inputs and waits until all of them can be opened again.
    fn close(self: Box<Self>);
}

/// With what the first scan has found.
pub type Opened = (Box<dyn Rig>, Vec<Notice>);

/// The devices, and the threads that read what is wired to the Pi.
struct Wired {
    devices: Devices<Alsa>,
    readers: Vec<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
}

impl Rig for Wired {
    fn scan(&mut self) -> Vec<Notice> {
        self.devices.scan()
    }

    fn close(mut self: Box<Self>) {
        self.stop.store(true, Ordering::Relaxed);
        for reader in self.readers.drain(..) {
            let _ = reader.join();
        }
    }
}

impl Drop for Wired {
    /// Does not wait: most readers sleep until a change.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Opens what the configuration uses. The events that come from it name the
/// inputs and the outputs as `router` does.
pub fn open(config: &Config, router: &Router, events: &Sender<Event>) -> Result<Opened, String> {
    let alsa = Alsa::new().map_err(|error| error.to_string())?;
    let mut pots = Pots::new(config, router, spi::open)?;
    let mut watched: Vec<Box<dyn Watch>> = Vec::new();
    if let Some(direct) = contacts::open_direct(config, router, gpio::open_contacts)? {
        watched.push(Box::new(direct));
    }
    for chip in contacts::open_chips(config, router, expander::open, gpio::open_interrupt)? {
        watched.push(Box::new(chip));
    }
    // Switches that are closed at startup send nothing.
    for contacts in &mut watched {
        for (input, closed) in contacts.start()? {
            let _ = events.send(Event::Initial(input, closed));
        }
    }

    let mut devices = Devices::new(alsa, config, router, events.clone());
    let notices = devices.scan();
    let ambiguous = notices
        .iter()
        .filter(|n| matches!(n, Notice::Ambiguous(..)));
    let ambiguous: Vec<String> = ambiguous.map(ToString::to_string).collect();
    if !ambiguous.is_empty() {
        return Err(ambiguous.join("\n"));
    }

    let stop = Arc::new(AtomicBool::new(false));
    let mut readers = Vec::new();
    // These threads mostly sleep until a change.
    for mut contacts in watched {
        let (changes, stop) = (events.clone(), Arc::clone(&stop));
        readers.push(thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                if let Some(problem) = contacts.watch(&changes) {
                    eprintln!("{problem}");
                }
            }
        }));
    }
    // Started once the outputs are connected, to receive the first positions.
    let (readings, stopped) = (events.clone(), Arc::clone(&stop));
    readers.push(thread::spawn(move || {
        while !stopped.load(Ordering::Relaxed) {
            for problem in pots.sample(&readings) {
                eprintln!("{problem}");
            }
            thread::sleep(SAMPLE);
        }
    }));
    let rig = Wired {
        devices,
        readers,
        stop,
    };
    Ok((Box::new(rig), notices))
}

/// Whether what is open for one configuration also suits the other: the same
/// names for the same devices and the same pins.
pub fn is_same(one: &Hardware, other: &Hardware) -> bool {
    /// What a control of a device reads does not depend on what is open.
    fn wired(hardware: &Hardware) -> impl Iterator<Item = (&String, &Input)> {
        let inputs = hardware.inputs.iter();
        inputs.filter(|(_, input)| !matches!(input, Input::Control { .. }))
    }
    one.outputs == other.outputs
        && wired(one).count() == wired(other).count()
        && wired(one)
            .zip(wired(other))
            .all(|((name, input), (other_name, other))| {
                name == other_name && is_wired_like(input, other)
            })
}

fn is_wired_like(input: &Input, other: &Input) -> bool {
    match (input, other) {
        (
            Input::Adc { bus, channel, .. },
            Input::Adc {
                bus: other_bus,
                channel: other_channel,
                ..
            },
        ) => (bus, channel) == (other_bus, other_channel),
        (Input::Switch { pins, .. }, Input::Switch { pins: other, .. }) => pins == other,
        (
            Input::Encoder {
                pins,
                clicks_per_pulse,
                ..
            },
            Input::Encoder {
                pins: other_pins,
                clicks_per_pulse: other_clicks,
                ..
            },
        ) => (pins, clicks_per_pulse) == (other_pins, other_clicks),
        _ => input == other,
    }
}

/// Calls `stop` at Ctrl-C or when the system asks to stop, and `panic` at
/// SIGUSR1.
pub fn on_signals(
    stop: impl Fn() + Send + 'static,
    panic: impl Fn() + Send + 'static,
) -> Result<(), String> {
    let mut signals = Signals::new([SIGINT, SIGTERM, SIGUSR1])
        .map_err(|error| format!("cannot handle signals: {error}"))?;
    thread::spawn(move || {
        for signal in signals.forever() {
            if signal == SIGUSR1 {
                panic();
            } else {
                stop();
            }
        }
    });
    Ok(())
}

pub fn report(notices: &[Notice]) {
    for notice in notices {
        eprintln!("{notice}");
    }
}
