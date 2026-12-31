//! `midiweaver run`: the threads around the engine.

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use midiweaver_core::config::Config;
use midiweaver_core::router::{PortId, Router, Waiting};
use midiweaver_io::midi::Alsa;
use midiweaver_io::{expander, gpio, spi};
use signal_hook::consts::{SIGINT, SIGTERM, SIGUSR1};
use signal_hook::iterator::Signals;

use crate::contacts::{self, Watch};
use crate::control::{self, Control, Links};
use crate::devices::{Devices, Notice};
use crate::engine::{Engine, Event, Log};
use crate::monitor::{Clock, Movement, direction, reading, state};
use crate::pots::Pots;
use crate::state::State;

/// How often plugged and unplugged devices are looked for, and the active scene
/// is saved.
const SCAN: Duration = Duration::from_millis(500);
/// How often potentiometers are read.
const SAMPLE: Duration = Duration::from_millis(2);

/// For a configuration with errors, `EX_CONFIG` of `sysexits.h`. The system
/// service does not start again after it.
const WRONG_CONFIGURATION: u8 = 78;

pub fn run(dir: &Path, log_events: bool, limit: Option<Duration>) -> ExitCode {
    let Some(mut config) = crate::load(dir) else {
        return ExitCode::from(WRONG_CONFIGURATION);
    };
    // A test with a time limit always starts in the same way.
    let resumed = match limit {
        None => State::resume(dir, &mut config.setup),
        Some(_) => None,
    };
    let (mut state, problem) = resumed.unzip();
    if let Some(problem) = problem.flatten() {
        eprintln!("{problem}");
    }
    let start = config.setup.start.unwrap_or(0);
    let active = state
        .as_ref()
        .map_or_else(|| Arc::new(AtomicUsize::new(start)), State::active);
    let outputs = config.hardware.outputs.len();
    let names = Names::new(&config);
    let links = Links::new(&config);
    let shared = Arc::clone(&active);
    let consume = move |router, switches, events: Receiver<Event>| {
        let (log, logged) = mpsc::sync_channel(1024);
        let printer = print(names, logged);
        let mut engine = Engine::new(router, outputs, log, log_events);
        engine.share_scene(shared);
        for (input, closed) in switches {
            engine.init_switch(input, closed);
        }
        route(&mut engine, &events);
        drop(engine);
        let _ = printer.join();
    };
    // The music does not depend on it.
    let started = |events: &Sender<Event>| {
        let socket = control::open(Control {
            folder: std::path::absolute(dir).unwrap_or_else(|_| dir.into()),
            scenes: config.setup.scenes.clone(),
            active,
            links: links.clone(),
            events: events.clone(),
        });
        socket.map_err(|problem| {
            eprintln!("`status`, `scene` and `panic` will not reach this MidiWeaver: {problem}");
        })
    };
    crate::exit(drive(&config, limit, consume, started, |notices| {
        links.update(notices);
        if let Some(Err(problem)) = state.as_mut().map(State::save) {
            eprintln!("{problem}");
        }
    }))
}

/// Connects the devices of a configuration and passes on what they do, until a
/// signal asks to stop or for `limit`.
///
/// `consume` has a thread of its own. It receives the state of the switches at
/// startup, for which there is no event, and must return at [`Event::Stop`].
/// `started` is called once `consume` runs, and what it returns is dropped before
/// the engine stops. `housekeeping` is called regularly, away from the real-time thread,
/// with what has changed for the devices, and once at the end.
pub fn drive<Kept>(
    config: &Config,
    limit: Option<Duration>,
    consume: impl FnOnce(Router, Vec<(PortId, bool)>, Receiver<Event>) + Send + 'static,
    started: impl FnOnce(&Sender<Event>) -> Kept,
    mut housekeeping: impl FnMut(&[Notice]),
) -> Result<(), String> {
    let alsa = Alsa::new().map_err(|error| error.to_string())?;
    let mut signals = Signals::new([SIGINT, SIGTERM, SIGUSR1])
        .map_err(|error| format!("cannot handle signals: {error}"))?;

    let router = Router::new(config);
    let (events, received) = mpsc::channel();
    let mut pots = Pots::new(config, &router, spi::open)?;
    let mut watched: Vec<Box<dyn Watch>> = Vec::new();
    if let Some(direct) = contacts::open_direct(config, &router, gpio::open_contacts)? {
        watched.push(Box::new(direct));
    }
    for chip in contacts::open_chips(config, &router, expander::open, gpio::open_interrupt)? {
        watched.push(Box::new(chip));
    }

    let mut devices = Devices::new(alsa, config, &router, events.clone());
    let notices = devices.scan();
    report(&notices);
    if notices.iter().any(|n| matches!(n, Notice::Ambiguous(..))) {
        return Err("several ports match a device: nothing was started".into());
    }

    // Switches that are closed at startup send nothing.
    let mut closed = Vec::new();
    for contacts in &mut watched {
        closed.extend(contacts.start()?);
    }
    let consumer = thread::spawn(move || consume(router, closed, received));
    housekeeping(&notices);
    let kept = started(&events);
    // These threads mostly sleep until a change, and end with the process.
    for mut contacts in watched {
        let changes = events.clone();
        thread::spawn(move || {
            loop {
                if let Some(problem) = contacts.watch(&changes) {
                    eprintln!("{problem}");
                }
            }
        });
    }

    let (stop, stopped) = mpsc::channel();
    let panic = events.clone();
    thread::spawn(move || {
        for signal in signals.forever() {
            if signal == SIGUSR1 {
                let _ = panic.send(Event::Panic);
            } else {
                let _ = stop.send(());
            }
        }
    });

    // Started once the outputs are connected, to receive the first positions.
    let (stop_sampling, sampling_stopped) = mpsc::channel::<()>();
    let readings = events.clone();
    let sampler = thread::spawn(move || {
        loop {
            for problem in pots.sample(&readings) {
                eprintln!("{problem}");
            }
            if sampling_stopped.recv_timeout(SAMPLE) != Err(RecvTimeoutError::Timeout) {
                break;
            }
        }
    });

    let end = limit.map(|limit| Instant::now() + limit);
    while wait(&stopped, end) {
        let notices = devices.scan();
        report(&notices);
        housekeeping(&notices);
    }

    drop(stop_sampling);
    sampler
        .join()
        .map_err(|_| "the potentiometer thread failed")?;
    drop(kept);
    // The engine releases everything before the ports are closed.
    let _ = events.send(Event::Stop);
    consumer.join().map_err(|_| "the engine thread failed")?;
    housekeeping(&[]);
    drop(devices);
    Ok(())
}

/// Waits until the next scan. Returns `false` when it is time to stop.
pub fn wait(stopped: &Receiver<()>, end: Option<Instant>) -> bool {
    let left = end.map(|end| end.saturating_duration_since(Instant::now()));
    let pause = left.map_or(SCAN, |left| left.min(SCAN));
    stopped.recv_timeout(pause) == Err(RecvTimeoutError::Timeout)
        && end.is_none_or(|end| Instant::now() < end)
}

/// The real-time loop: it sleeps until an event, the end of a debounce or of a
/// `delay`.
fn route(engine: &mut Engine, events: &Receiver<Event>) {
    let clock = Instant::now();
    loop {
        let event = match engine.next_deadline() {
            Some(deadline) => events.recv_timeout(deadline.saturating_sub(clock.elapsed())),
            None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match event {
            Ok(event) => {
                if !engine.handle(event, clock.elapsed()) {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => engine.poll(clock.elapsed()),
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn report(notices: &[Notice]) {
    for notice in notices {
        eprintln!("{notice}");
    }
}

/// What the printer needs from the configuration.
struct Names {
    /// Port ids follow the alphabetical order of the names, as these do. With
    /// what tells which readings and ticks are worth a line.
    inputs: Vec<(String, Option<Movement>, Clock)>,
    outputs: Vec<(String, Clock)>,
    scenes: Vec<String>,
    start: Option<usize>,
}

impl Names {
    fn new(config: &Config) -> Self {
        let inputs = config.hardware.inputs.iter();
        let outputs = config.hardware.outputs.keys();
        Self {
            inputs: inputs
                .map(|(name, input)| (name.clone(), Movement::of(input), Clock::default()))
                .collect(),
            outputs: outputs
                .map(|name| (name.clone(), Clock::default()))
                .collect(),
            scenes: config.setup.scenes.clone(),
            start: config.setup.start,
        }
    }

    /// A line to print, or an error.
    fn describe(&mut self, entry: Log, now: Duration) -> Option<Result<String, String>> {
        Some(Ok(match entry {
            Log::Received(id, message) => {
                let (name, _, clock) = &mut self.inputs[id.index()];
                if !clock.shows(&message, now) {
                    return None;
                }
                format!("in  {name}: {message}")
            }
            Log::Read(id, raw) => {
                let (name, movement, _) = &mut self.inputs[id.index()];
                if !movement.as_mut()?.moved(raw) {
                    return None;
                }
                format!("in  {name}: {}", reading(raw))
            }
            Log::Switched(id, closed) => {
                format!("in  {}: {}", self.inputs[id.index()].0, state(closed))
            }
            Log::Turned(id, clicks) => {
                format!("in  {}: {}", self.inputs[id.index()].0, direction(clicks))
            }
            Log::Sent(id, message) => {
                let (name, clock) = &mut self.outputs[id.index()];
                if !clock.shows(&message, now) {
                    return None;
                }
                format!("out {name}: {message}")
            }
            Log::Waiting(Waiting {
                input,
                target,
                value,
            }) => {
                let name = &self.inputs[input.index()].0;
                format!("    {name}: waiting for {target} (now {value})")
            }
            Log::Scene(scene) => format!("scene {}", self.scenes[scene]),
            Log::Tempo(tempo) => format!("    clock: {tempo:.0} bpm"),
            Log::Full => {
                let reason = "too many notes wait in `delay` nodes: new ones are ignored";
                return Some(Err(reason.into()));
            }
            Log::Silent(id) => {
                let name = &self.inputs[id.index()].0;
                format!("input {name}: the device is off or unplugged")
            }
            Log::SendFailed(id, error) => {
                let name = &self.outputs[id.index()].0;
                return Some(Err(format!("output {name}: cannot send: {error}")));
            }
        }))
    }
}

/// Prints away from the real-time thread. Ends with the engine.
fn print(mut names: Names, logged: Receiver<Log>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        if let Some(scene) = names.start {
            println!("scene {}", names.scenes[scene]);
        }
        let start = Instant::now();
        for entry in logged {
            match names.describe(entry, start.elapsed()) {
                Some(Ok(line)) => println!("{line}"),
                Some(Err(error)) => eprintln!("{error}"),
                None => {}
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use midiweaver_core::midi::Message;

    use super::*;
    use crate::test_support::config;

    #[test]
    fn log_entries_are_printed_with_the_names_of_the_ports() {
        let config = config("02-gpio");
        let router = Router::new(&config);
        let mut names = Names::new(&config);
        let pot = router.input("pot").unwrap();
        let button = router.input("button").unwrap();
        let synth = router.output("synth").unwrap();
        let mut line = |entry| names.describe(entry, Duration::ZERO);
        let ok = |text: &str| Some(Ok(text.to_owned()));

        assert_eq!(line(Log::Read(pot, 512)), ok("in  pot: raw 512, 0.50"));
        // Noise, below the deadband.
        assert_eq!(line(Log::Read(pot, 514)), None);
        assert_eq!(line(Log::Switched(button, true)), ok("in  button: on"));
        assert_eq!(line(Log::Turned(button, 1)), ok("in  button: right"));
        assert_eq!(
            line(Log::Silent(button)),
            ok("input button: the device is off or unplugged")
        );
        let cc = Message::parse(&[0xB0, 91, 64]).unwrap();
        assert_eq!(
            line(Log::Sent(synth, cc)),
            ok("out synth: cc 91 = 64, channel 1")
        );
        assert_eq!(
            line(Log::SendFailed(synth, "broken".into())),
            Some(Err("output synth: cannot send: broken".into()))
        );
        let target = Message::parse(&[0xB0, 74, 38]).unwrap();
        assert_eq!(
            line(Log::Waiting(Waiting {
                input: pot,
                target,
                value: 114
            })),
            ok("    pot: waiting for cc 74 = 38, channel 1 (now 114)")
        );
        assert_eq!(line(Log::Tempo(119.7)), ok("    clock: 120 bpm"));
        assert_eq!(
            line(Log::Full),
            Some(Err(
                "too many notes wait in `delay` nodes: new ones are ignored".into()
            ))
        );
        // A clock would hide everything else.
        let tick = Message::parse(&[0xF8]).unwrap();
        assert_eq!(line(Log::Sent(synth, tick.clone())), ok("out synth: clock"));
        assert_eq!(line(Log::Sent(synth, tick)), None);
    }

    #[test]
    fn waiting_ends_with_a_signal_or_at_the_limit() {
        let (stop, stopped) = mpsc::channel();
        let end = Instant::now() + Duration::from_millis(5);
        assert!(!wait(&stopped, Some(end)));
        assert!(Instant::now() >= end);
        stop.send(()).unwrap();
        assert!(!wait(&stopped, None));
    }
}
