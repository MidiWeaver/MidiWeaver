//! `midiweaver run`: the engine, with what goes on around it.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use midiweaver_core::config::{self, Config, ConfigError};
use midiweaver_core::router::{Router, Waiting};
use serde_json::json;

use crate::control::{self, Control, Links, Order, View};
use crate::devices::Notice;
use crate::engine::{Engine, Event, Load, Log, Output};
use crate::explorer::{self, Explorer};
use crate::monitor::{Clock, Movement, direction, reading, state};
use crate::pins;
use crate::rig::{self, Opened, Rig};
use crate::state::{SharedScene, State};

/// How often plugged and unplugged devices are looked for, and the active scene
/// is saved.
pub const SCAN: Duration = Duration::from_millis(500);

/// For a configuration with errors, `EX_CONFIG` of `sysexits.h`. A system
/// service must not start again after it.
const WRONG_CONFIGURATION: u8 = 78;

/// What can follow the folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub log_events: bool,
    /// When to stop without waiting for Ctrl-C.
    pub limit: Option<Duration>,
    /// With errors in the configuration, waits for a reload instead of stopping.
    pub wait: bool,
}

pub fn run(dir: &Path, options: Options) -> ExitCode {
    let folder = std::path::absolute(dir).unwrap_or_else(|_| dir.into());
    crate::recover(dir);
    let config = match config::load(if options.wait { &folder } else { dir }) {
        Ok(config) => {
            warn(&config);
            Ok(config)
        }
        Err(errors) => {
            let errors = lines(&errors);
            eprintln!("{errors}");
            if !options.wait {
                return ExitCode::from(WRONG_CONFIGURATION);
            }
            eprintln!("waiting for `midiweaver reload`");
            Err(errors)
        }
    };
    crate::exit(Session::new(folder, options, rig::open).run(config))
}

fn lines(errors: &[ConfigError]) -> String {
    let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
    errors.join("\n")
}

/// Prints the warnings.
fn warn(config: &Config) -> Vec<String> {
    let warnings = config.warnings.iter().map(ToString::to_string);
    let warnings: Vec<String> = warnings.collect();
    for warning in &warnings {
        eprintln!("warning: {warning}");
    }
    warnings
}

/// Why something was not done.
#[derive(Debug, PartialEq, Eq)]
enum Failure {
    /// Everything goes on as before.
    Refused(String),
    /// Nothing can go on.
    Fatal(String),
}

/// The thread that everything else depends on, except the music: it reads the
/// files, opens the devices, and does what the clients of the socket ask that
/// takes time.
struct Session<Open> {
    folder: PathBuf,
    options: Options,
    open: Open,
    events: Sender<Event>,
    /// Until the engine starts.
    received: Option<Receiver<Event>>,
    active: SharedScene,
    links: Links,
    view: Arc<Mutex<View>>,
    explorer: Explorer,
    /// `None` while there is no valid configuration.
    running: Option<Running>,
}

struct Running {
    config: Config,
    /// Only `None` while it is opened again.
    rig: Option<Box<dyn Rig>>,
    /// The names of the inputs when the rig was opened: its events count on it.
    opened: Vec<String>,
    state: Option<State>,
    engine: JoinHandle<()>,
    printer: JoinHandle<()>,
}

impl<Open> Session<Open>
where
    Open: FnMut(&Config, &Router, &Sender<Event>) -> Result<Opened, String>,
{
    fn new(folder: PathBuf, options: Options, open: Open) -> Self {
        let (events, received) = mpsc::channel();
        Self {
            folder,
            options,
            open,
            events,
            received: Some(received),
            active: SharedScene::default(),
            links: Links::default(),
            view: Arc::default(),
            explorer: Explorer::start(explorer::alsa, pins::header),
            running: None,
        }
    }

    /// Runs until a signal asks to stop, or for the time of the options.
    fn run(mut self, config: Result<Config, String>) -> Result<(), String> {
        let (orders, received) = mpsc::channel();
        let (stop, panic) = (orders.clone(), self.events.clone());
        rig::on_signals(
            move || drop(stop.send(Order::Stop)),
            move || drop(panic.send(Event::Panic)),
        )?;
        match config {
            Ok(config) => self.start(config)?,
            Err(problem) => self.look(|view| view.problem = Some(problem)),
        }
        // The music does not depend on it.
        let socket = control::open(Control {
            folder: self.folder.clone(),
            view: Arc::clone(&self.view),
            active: Arc::clone(&self.active),
            links: self.links.clone(),
            events: self.events.clone(),
            orders,
            explorer: self.explorer.clone(),
        });
        if let Err(problem) = &socket {
            eprintln!(
                "`status`, `scene`, `panic` and `reload` will not reach this MidiWeaver: {problem}"
            );
        }
        let result = self.serve(&received);
        drop(socket);
        self.stop()?;
        result
    }

    /// Does what it is asked to until it is time to stop.
    fn serve(&mut self, orders: &Receiver<Order>) -> Result<(), String> {
        let end = self.options.limit.map(|limit| Instant::now() + limit);
        let mut next = Instant::now() + SCAN;
        loop {
            let until = end.map_or(next, |end| end.min(next));
            match orders.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Order::Stop) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Ok(Order::Reload(answer)) => {
                    let result = self.reload();
                    let answered = match &result {
                        Ok(warnings) => Ok(json!({ "warnings": warnings })),
                        Err(Failure::Refused(problem) | Failure::Fatal(problem)) => {
                            eprintln!("{problem}");
                            Err(problem.clone())
                        }
                    };
                    let _ = answer.send(answered);
                    if let Err(Failure::Fatal(_)) = result {
                        return Err("nothing can go on".into());
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            let now = Instant::now();
            if end.is_some_and(|end| now >= end) {
                return Ok(());
            }
            if now >= next {
                next = now + SCAN;
                self.scan();
            }
        }
    }

    fn scan(&mut self) {
        if let Some(running) = &mut self.running {
            if let Some(rig) = &mut running.rig {
                let notices = rig.scan();
                rig::report(&notices);
                self.links.update(&notices);
            }
            save(&mut running.state);
        }
    }

    /// The engine releases everything before the inputs are closed.
    fn stop(mut self) -> Result<(), String> {
        let Some(mut running) = self.running.take() else {
            return Ok(());
        };
        let _ = self.events.send(Event::Stop);
        let failed = "the engine thread failed";
        running.engine.join().map_err(|_| failed.to_owned())?;
        let _ = running.printer.join();
        save(&mut running.state);
        Ok(())
    }

    fn look(&self, change: impl FnOnce(&mut View)) {
        change(&mut self.view.lock().unwrap_or_else(PoisonError::into_inner));
    }

    /// Starts the engine with the first configuration.
    fn start(&mut self, mut config: Config) -> Result<(), String> {
        let Some(received) = self.received.take() else {
            return Err("the engine has already started".into());
        };
        // Nothing has been heard before.
        received.try_iter().for_each(drop);
        // A test with a time limit always starts in the same way.
        let resumed = match self.options.limit {
            None => State::resume(&self.folder, &mut config.setup, &self.active),
            Some(_) => None,
        };
        let (state, problem) = resumed.unzip();
        if let Some(problem) = problem.flatten() {
            eprintln!("{problem}");
        }
        let start = config.setup.start.unwrap_or(0);
        self.active.store(start, Ordering::Relaxed);
        let router = Router::new(&config);
        self.explorer.reserve(&config.hardware);
        let (rig, notices) = match (self.open)(&config, &router, &self.events) {
            Ok(opened) => opened,
            Err(problem) => {
                self.received = Some(received);
                return Err(problem);
            }
        };
        rig::report(&notices);
        let opened = names(&config);
        let (log, printer) = print(Names::new(&config));
        let outputs = config.hardware.outputs.len();
        let mut engine = Engine::new(router, outputs, log, self.options.log_events);
        engine.share_scene(Arc::clone(&self.active));
        let engine = thread::spawn(move || route(&mut engine, &received));
        self.show(&config, &notices);
        self.running = Some(Running {
            config,
            rig: Some(rig),
            opened,
            state,
            engine,
            printer,
        });
        Ok(())
    }

    /// Tells the clients what runs now, once its devices have been opened.
    fn show(&self, config: &Config, notices: &[Notice]) {
        self.links.reset(config);
        self.links.update(notices);
        self.look(|view| {
            view.show(config);
            view.problem = None;
        });
    }

    /// Reads the files again and goes on with them. Returns the warnings.
    fn reload(&mut self) -> Result<Vec<String>, Failure> {
        crate::recover(&self.folder);
        let config = config::load(&self.folder).map_err(|errors| lines(&errors));
        let result = match (config, &self.running) {
            (Err(problem), _) => Err(Failure::Refused(problem)),
            (Ok(config), None) => {
                let warnings = warn(&config);
                let started = self.start(config).map_err(Failure::Refused);
                started.map(|()| warnings)
            }
            (Ok(config), Some(running)) => {
                let warnings = warn(&config);
                let same = rig::is_same(&running.config.hardware, &config.hardware);
                let replaced = if same {
                    self.replace(config, false).map_err(Failure::Fatal)
                } else {
                    self.open_again(config)
                };
                replaced.map(|()| warnings)
            }
        };
        if let (Err(Failure::Refused(problem)), None) = (&result, &self.running) {
            self.look(|view| view.problem = Some(problem.clone()));
        }
        if result.is_ok() {
            eprintln!("configuration reloaded");
        }
        result
    }

    /// Makes the engine go on with this configuration. When the rig is closed,
    /// `closed`, its outputs also end.
    fn replace(&mut self, config: Config, closed: bool) -> Result<(), String> {
        let failed = || "the engine thread failed".to_owned();
        let running = self.running.as_mut().ok_or_else(failed)?;
        let router = Router::new(&config);
        // The engine tells the scene.
        let mut names = Names::new(&config);
        names.start = None;
        let (log, printer) = print(names);
        let outputs = config.hardware.outputs.keys().map(|_| Output::default());
        let inputs = running.opened.iter().map(|name| router.input(name));
        let (done, finished) = mpsc::channel();
        let load = Load {
            inputs: if closed { Vec::new() } else { inputs.collect() },
            outputs: closed.then(|| outputs.collect()),
            heard: vec![0; router.inputs()],
            router,
            log,
            done,
        };
        {
            // Nobody must take the scenes of one for those of the other.
            let mut view = self.view.lock().unwrap_or_else(PoisonError::into_inner);
            let sent = self.events.send(Event::Load(Box::new(load)));
            sent.map_err(|_| failed())?;
            // What the engine no longer uses is dropped here.
            drop(finished.recv().map_err(|_| failed())?);
            view.show(&config);
        }
        running.printer = printer;
        running.state = match self.options.limit {
            None => State::follow(&self.folder, &config.setup, &self.active),
            Some(_) => None,
        };
        running.config = config;
        Ok(())
    }

    /// Changes the devices too. If they cannot be opened, goes back to those of
    /// before.
    fn open_again(&mut self, config: Config) -> Result<(), Failure> {
        let last = match &mut self.running {
            Some(running) => {
                if let Some(rig) = running.rig.take() {
                    rig.close();
                }
                running.config.clone()
            }
            None => return Ok(()),
        };
        let Err(problem) = self.open_with(config)? else {
            return Ok(());
        };
        match self.open_with(last)? {
            Ok(()) => Err(Failure::Refused(format!(
                "{problem}\nthe previous configuration goes on"
            ))),
            Err(second) => Err(Failure::Fatal(format!("{problem}\n{second}"))),
        }
    }

    /// The engine first, since the devices that connect send it their settings.
    fn open_with(&mut self, config: Config) -> Result<Result<(), String>, Failure> {
        // The engine has its own: this one only gives the places of the names.
        let router = Router::new(&config);
        let opened = names(&config);
        self.replace(config, true).map_err(Failure::Fatal)?;
        let Some(running) = &mut self.running else {
            return Ok(Ok(()));
        };
        self.explorer.reserve(&running.config.hardware);
        let (rig, notices) = match (self.open)(&running.config, &router, &self.events) {
            Ok(opened) => opened,
            Err(problem) => return Ok(Err(problem)),
        };
        rig::report(&notices);
        running.rig = Some(rig);
        running.opened = opened;
        let config = running.config.clone();
        self.show(&config, &notices);
        Ok(Ok(()))
    }
}

fn names(config: &Config) -> Vec<String> {
    config.hardware.inputs.keys().cloned().collect()
}

fn save(state: &mut Option<State>) {
    if let Some(Err(problem)) = state.as_mut().map(State::save) {
        eprintln!("{problem}");
    }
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

/// Prints away from the real-time thread. Ends when the engine no longer uses
/// it.
fn print(mut names: Names) -> (SyncSender<Log>, JoinHandle<()>) {
    let (log, logged) = mpsc::sync_channel(1024);
    let printer = thread::spawn(move || {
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
    });
    (log, printer)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::fs;
    use std::rc::Rc;

    use midiweaver_core::midi::Message;

    use super::*;
    use crate::devices::Devices;
    use crate::explorer::tests::one_keyboard;
    use crate::pins::tests::pins;
    use crate::test_support::{FakeBackend, FakeSink, config, copy};

    struct FakeRig(Devices<FakeBackend>);

    impl Rig for FakeRig {
        fn scan(&mut self) -> Vec<Notice> {
            self.0.scan()
        }

        fn close(self: Box<Self>) {}
    }

    /// Fake devices that several rigs can open, one after the other.
    #[derive(Clone, Default)]
    struct Studio {
        backend: FakeBackend,
        /// How many rigs have been opened.
        opened: Rc<Cell<usize>>,
        /// The first and the last rigs that cannot be opened, counted from 1.
        broken: Rc<Cell<(usize, usize)>>,
        /// Looks for GPIO17 each time a rig is opened, and notes if it finds it.
        explorer: Rc<OnceCell<Explorer>>,
        found: Rc<RefCell<Vec<bool>>>,
    }

    impl Studio {
        fn open(
            &self,
            config: &Config,
            router: &Router,
            events: &Sender<Event>,
        ) -> Result<Opened, String> {
            self.opened.set(self.opened.get() + 1);
            if let Some(explorer) = self.explorer.get() {
                // The first time only begins.
                let found = [(); 2].map(|()| explorer.pins().unwrap() != json!([]));
                self.found.borrow_mut().push(found[1]);
            }
            let mut rig = Devices::new(self.backend.clone(), config, router, events.clone());
            let notices = rig.scan();
            let (first, last) = self.broken.get();
            if (first..=last).contains(&self.opened.get()) {
                return Err("no SPI".into());
            }
            Ok((Box::new(FakeRig(rig)), notices))
        }
    }

    type Test = Session<Box<dyn FnMut(&Config, &Router, &Sender<Event>) -> Result<Opened, String>>>;

    /// An example that nothing runs yet, in a folder of its own.
    fn session(example: &str, name: &str) -> (Test, Studio) {
        let studio = Studio::default();
        let other = studio.clone();
        let open =
            Box::new(move |config: &_, router: &_, events: &_| other.open(config, router, events));
        let session = Session::new(copy(example, name), Options::default(), open as Box<_>);
        (session, studio)
    }

    impl Test {
        fn begin(&mut self) {
            let config = config::load(&self.folder).unwrap();
            self.start(config).unwrap();
        }

        fn edit(&self, file: &str, change: impl FnOnce(String) -> String) {
            let file = self.folder.join(file);
            let text = fs::read_to_string(&file).unwrap();
            fs::write(&file, change(text)).unwrap();
        }

        fn end(self) {
            let folder = self.folder.clone();
            self.stop().unwrap();
            fs::remove_dir_all(folder).unwrap();
        }
    }

    /// The next messages, once the engine has sent as many.
    fn heard(sink: &FakeSink, count: usize) -> Vec<Vec<u8>> {
        let start = Instant::now();
        let mut messages = Vec::new();
        while messages.len() < count && start.elapsed() < Duration::from_secs(5) {
            messages.extend(sink.take());
            thread::sleep(Duration::from_millis(1));
        }
        messages
    }

    /// What releases everything on channel 1.
    const SILENCE: [[u8; 3]; 2] = [[0xB0, 64, 0], [0xB0, 123, 0]];

    #[test]
    fn a_reload_changes_the_patches_and_keeps_the_devices() {
        let (mut session, studio) = session("03-chord", "reload");
        studio.backend.plug_input("1", "KeyStep");
        let synth = studio.backend.plug_output("2", "USB MIDI");
        session.begin();
        studio.backend.receive("1", &[0x90, 60, 100]);
        assert_eq!(heard(&synth, 3).len(), 3);

        session.edit("patches/chord.toml", |text| {
            text.replace("[0, 4, 7]", "[0, 3]")
        });
        assert_eq!(session.reload(), Ok(Vec::new()));
        let released = heard(&synth, 5);
        assert_eq!(released[..3], [[0x80, 60, 0], [0x80, 64, 0], [0x80, 67, 0]]);
        assert_eq!(released[3..], SILENCE);
        studio.backend.receive("1", &[0x90, 60, 100]);
        assert_eq!(heard(&synth, 2), [[0x90, 60, 100], [0x90, 63, 100]]);
        assert_eq!(studio.opened.get(), 1);
        session.end();
    }

    #[test]
    fn a_new_control_does_not_open_the_devices_again() {
        let (mut session, studio) = session("03-chord", "control");
        studio.backend.plug_input("1", "KeyStep");
        let synth = studio.backend.plug_output("2", "USB MIDI");
        session.begin();
        // Before the others in alphabetical order: it takes their places.
        session.edit("hardware.toml", |text| {
            text + "\n[inputs.a]\ntype = \"cc\"\nsource = \"keyboard\"\nchannel = 1\ncc = 1\nexclusive = true\n"
        });
        session.edit("setup.toml", |text| {
            text + "\n[[routes]]\nfrom = \"a\"\nuse = \"to_cc\"\nparams = { cc = 20, channel = 1 }\nto = \"synth\"\n"
        });
        assert_eq!(session.reload(), Ok(Vec::new()));
        for _ in 0..2 {
            studio.backend.receive("1", &[0x90, 60, 100]);
            assert_eq!(heard(&synth, 3).len(), 3);
            studio.backend.receive("1", &[0x90, 60, 0]);
            assert_eq!(heard(&synth, 3).len(), 3);
            studio.backend.receive("1", &[0xB0, 1, 127]);
            assert_eq!(heard(&synth, 1), [[0xB0, 20, 127]]);
            studio.backend.receive("1", &[0xB0, 1, 0]);
            assert_eq!(heard(&synth, 1), [[0xB0, 20, 0]]);
            session.reload().unwrap();
            assert_eq!(heard(&synth, 2), SILENCE);
        }
        assert_eq!(studio.opened.get(), 1);
        session.end();
    }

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
    fn another_device_is_opened_and_the_scene_stays() {
        let (mut session, studio) = session("06-scenes", "device");
        studio.backend.plug_input("1", "KeyStep");
        let synth = studio.backend.plug_output("2", "USB MIDI");
        let other = studio.backend.plug_output("3", "Other");
        session.begin();
        session.events.send(Event::Scene(1)).unwrap();
        session.edit("hardware.toml", |text| text.replace("USB MIDI", "Other"));
        // One more scene before the others.
        session.edit("setup.toml", |text| {
            text + "\n[[scenes.bridge.routes]]\nfrom = \"keyboard\"\nto = \"synth\"\n"
        });
        // No control selects the new scene.
        assert_eq!(session.reload().unwrap().len(), 1);
        assert_eq!(studio.opened.get(), 2);
        let scenes = &session.running.as_ref().unwrap().config.setup.scenes;
        assert_eq!(scenes[session.active.load(Ordering::Relaxed)], "chorus");
        assert_eq!(session.view.lock().unwrap().scenes, *scenes);
        studio.backend.receive("1", &[0x90, 60, 100]);
        assert!(!heard(&other, 1).is_empty());
        assert!(synth.take().is_empty());
        session.end();
    }

    #[test]
    fn devices_that_cannot_be_opened_leave_those_of_before() {
        let (mut session, studio) = session("00-passthrough", "broken");
        studio.backend.plug_input("1", "KeyStep");
        let synth = studio.backend.plug_output("2", "USB MIDI");
        let other = studio.backend.plug_output("3", "Other");
        session.begin();
        session.edit("hardware.toml", |text| text.replace("USB MIDI", "Other"));
        studio.broken.set((2, 2));
        let problem = "no SPI\nthe previous configuration goes on".to_owned();
        assert_eq!(session.reload(), Err(Failure::Refused(problem)));
        studio.backend.receive("1", &[0x90, 60, 100]);
        assert_eq!(heard(&synth, 1), [[0x90, 60, 100]]);
        assert!(other.take().is_empty());
        // Once it is repaired.
        assert_eq!(session.reload(), Ok(Vec::new()));
        studio.backend.receive("1", &[0x90, 62, 100]);
        assert_eq!(heard(&other, 1), [[0x90, 62, 100]]);
        session.end();
    }

    #[test]
    fn a_search_gives_its_pins_back_before_they_are_opened() {
        let (mut session, studio) = session("00-passthrough", "pins");
        session.explorer = Explorer::start(one_keyboard, pins);
        assert!(studio.explorer.set(session.explorer.clone()).is_ok());
        session.begin();
        session.edit("hardware.toml", |text| {
            text + "\n[inputs.button]\ntype = \"switch\"\npin = \"GPIO17\"\n"
        });
        // The devices of before come back, without the button, then it is there.
        studio.broken.set((2, 2));
        assert!(session.reload().is_err());
        assert!(session.reload().is_ok());
        assert_eq!(*studio.found.borrow(), [true, false, true, false]);
        session.end();
    }

    #[test]
    fn it_ends_without_any_device_to_go_back_to() {
        let (mut session, studio) = session("00-passthrough", "fatal");
        studio.backend.plug_input("1", "KeyStep");
        let synth = studio.backend.plug_output("2", "USB MIDI");
        session.begin();
        studio.backend.receive("1", &[0x90, 60, 100]);
        session.edit("hardware.toml", |text| text.replace("USB MIDI", "Other"));
        studio.broken.set((2, 3));
        let (orders, received) = mpsc::channel();
        let (answer, answered) = mpsc::channel();
        orders.send(Order::Reload(answer)).unwrap();
        assert!(session.serve(&received).is_err());
        assert_eq!(answered.recv().unwrap().unwrap_err(), "no SPI\nno SPI");
        // Nothing keeps sounding.
        assert!(heard(&synth, 4).contains(&vec![0x80, 60, 0]));
        session.end();
    }

    #[test]
    fn errors_leave_what_runs_as_it_is() {
        let (mut session, studio) = session("00-passthrough", "errors");
        studio.backend.plug_input("1", "KeyStep");
        let synth = studio.backend.plug_output("2", "USB MIDI");
        session.begin();
        studio.backend.receive("1", &[0x90, 60, 100]);
        assert_eq!(heard(&synth, 1), [[0x90, 60, 100]]);
        session.edit("setup.toml", |text| text + "\nwrong = 1\n");
        let Err(Failure::Refused(problem)) = session.reload() else {
            panic!("it must be refused");
        };
        assert!(problem.contains("setup.toml:"), "{problem}");
        studio.backend.receive("1", &[0x80, 60, 0]);
        // Not released before.
        assert_eq!(heard(&synth, 1), [[0x80, 60, 0]]);
        assert_eq!(session.view.lock().unwrap().problem, None);
        session.end();
    }

    #[test]
    fn it_can_start_with_a_reload() {
        let (mut session, studio) = session("06-scenes", "wait");
        session.edit("setup.toml", |text| text + "\nwrong = 1\n");
        assert!(matches!(session.reload(), Err(Failure::Refused(_))));
        let problem = session.view.lock().unwrap().problem.clone();
        assert!(problem.unwrap().contains("setup.toml:"));
        // A panic that nobody could hear.
        session.events.send(Event::Panic).unwrap();
        session.edit("setup.toml", |text| text.replace("\nwrong = 1\n", ""));
        // The devices are not ready either.
        studio.broken.set((1, 1));
        assert_eq!(session.reload(), Err(Failure::Refused("no SPI".into())));
        assert_eq!(session.reload(), Ok(Vec::new()));
        {
            let view = session.view.lock().unwrap();
            assert_eq!((view.scenes.len(), &view.problem), (2, &None));
        }
        assert_eq!(session.active.load(Ordering::Relaxed), 0);
        session.end();
    }

    #[test]
    fn the_scene_is_saved_with_the_new_names() {
        let (mut session, _) = session("06-scenes", "new-names");
        session.edit("setup.toml", |text| format!("resume = true\n{text}"));
        session.begin();
        session.events.send(Event::Scene(1)).unwrap();
        session.edit("setup.toml", |text| text.replace("chorus", "refrain"));
        session.reload().unwrap();
        // The scene that was active has another name: the first one starts.
        session.scan();
        let saved = fs::read_to_string(session.folder.join("state.toml")).unwrap();
        assert!(saved.contains("scene = \"verse\""), "{saved}");
        session.end();
    }
}
