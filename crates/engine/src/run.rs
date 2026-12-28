//! `midiweaver run`: the threads around the engine.

use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use midiweaver_core::config::Config;
use midiweaver_core::router::Router;
use midiweaver_io::midi::Alsa;
use midiweaver_io::{expander, spi};
use signal_hook::consts::{SIGINT, SIGTERM, SIGUSR1};
use signal_hook::iterator::Signals;

use crate::devices::{Devices, Notice};
use crate::engine::{Engine, Event, Log};
use crate::pots::Pots;
use crate::switches;

/// How often plugged and unplugged devices are looked for.
const SCAN: Duration = Duration::from_millis(500);
/// How often potentiometers are read.
const SAMPLE: Duration = Duration::from_millis(2);

pub fn run(dir: &Path, log_events: bool) -> ExitCode {
    let Some(config) = crate::load(dir) else {
        return ExitCode::FAILURE;
    };
    match start(&config, log_events) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn start(config: &Config, log_events: bool) -> Result<(), String> {
    let alsa = Alsa::new().map_err(|error| error.to_string())?;
    let mut signals = Signals::new([SIGINT, SIGTERM, SIGUSR1])
        .map_err(|error| format!("cannot handle signals: {error}"))?;

    let router = Router::new(config);
    let (events, received) = mpsc::channel();
    let (log, logged) = mpsc::sync_channel(1024);
    let mut pots = Pots::new(config, &router, spi::open)?;
    let mut chips = switches::open(config, &router, expander::open, expander::open_interrupt)?;
    let printer = print(config, logged);

    let mut devices = Devices::new(alsa, config, &router, events.clone());
    let mut engine = Engine::new(router, config.hardware.outputs.len(), log, log_events);
    let notices = devices.scan();
    report(&notices);
    if notices.iter().any(|n| matches!(n, Notice::Ambiguous(..))) {
        return Err("several ports match a device: nothing was started".into());
    }

    // Switches that are closed at startup send nothing.
    for chip in &mut chips {
        for (input, closed) in chip.start()? {
            engine.init_switch(input, closed);
        }
    }
    let engine = thread::spawn(move || route(&mut engine, &received));
    // These threads mostly sleep on their interrupt, and end with the process.
    for mut chip in chips {
        let changes = events.clone();
        thread::spawn(move || {
            loop {
                if let Some(problem) = chip.watch(&changes) {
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

    while stopped.recv_timeout(SCAN) == Err(RecvTimeoutError::Timeout) {
        report(&devices.scan());
    }

    drop(stop_sampling);
    sampler
        .join()
        .map_err(|_| "the potentiometer thread failed")?;
    // The engine releases everything before the ports are closed.
    let _ = events.send(Event::Stop);
    engine.join().map_err(|_| "the engine thread failed")?;
    drop(devices);
    let _ = printer.join();
    Ok(())
}

/// The real-time loop: it sleeps until an event or the end of a debounce.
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
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        engine.poll(clock.elapsed());
    }
}

fn report(notices: &[Notice]) {
    for notice in notices {
        eprintln!("{notice}");
    }
}

/// Prints away from the real-time thread. Ends with the engine.
fn print(config: &Config, logged: Receiver<Log>) -> thread::JoinHandle<()> {
    // Port ids follow the alphabetical order of the names, as these maps do.
    let inputs: Vec<String> = config.hardware.inputs.keys().cloned().collect();
    let outputs: Vec<String> = config.hardware.outputs.keys().cloned().collect();
    let scenes = config.setup.scenes.clone();
    let start = config.setup.start;
    thread::spawn(move || {
        if let Some(scene) = start {
            println!("scene {}", scenes[scene]);
        }
        for entry in logged {
            match entry {
                Log::Received(id, message) => println!("in  {}: {message:?}", inputs[id.index()]),
                Log::Sent(id, message) => println!("out {}: {message:?}", outputs[id.index()]),
                Log::Scene(scene) => println!("scene {}", scenes[scene]),
                Log::SendFailed(id, error) => {
                    eprintln!("output {}: cannot send: {error}", outputs[id.index()]);
                }
            }
        }
    })
}
