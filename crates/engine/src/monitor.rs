//! `midiweaver monitor`: shows what the inputs receive, without routing it.

use std::any::Any;
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use midiweaver_core::config::{Config, ControlMessage, Input};
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::{PortId, Router};
use midiweaver_io::midi::{Alsa, Backend, Received};
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::engine::Event;
use crate::rig;
use crate::run::SCAN;

const ADC_MAX: u16 = 1023;
/// A potentiometer is taken to be at rest this long before the end.
const REST: Duration = Duration::from_secs(5);
/// Changes of a switch that are closer than this are bounces: a finger is
/// slower.
const BOUNCE: Duration = Duration::from_millis(20);
/// A clock that stops for this long is shown again when it restarts.
const SILENCE: Duration = Duration::from_secs(1);

/// Tells the movements of a potentiometer from its noise.
#[derive(Debug)]
pub struct Movement {
    deadband: u16,
    last: Option<u16>,
}

impl Movement {
    /// `None` if the input is not a potentiometer.
    pub const fn of(input: &Input) -> Option<Self> {
        match input {
            Input::Adc { deadband, .. } => Some(Self {
                deadband: *deadband,
                last: None,
            }),
            _ => None,
        }
    }

    /// Whether this reading differs enough from the last one that did. Both
    /// ends always do.
    pub fn moved(&mut self, raw: u16) -> bool {
        let moved = self.last.is_none_or(|last| {
            let end = raw == 0 || raw >= ADC_MAX;
            raw != last && (end || raw.abs_diff(last) >= self.deadband)
        });
        if moved {
            self.last = Some(raw);
        }
        moved
    }
}

/// A reading of a potentiometer, for people.
pub fn reading(raw: u16) -> String {
    format!("raw {raw}, {:.2}", f64::from(raw) / f64::from(ADC_MAX))
}

/// The state of a switch, for people.
pub const fn state(closed: bool) -> &'static str {
    if closed { "on" } else { "off" }
}

/// The movement of an encoder, for people.
pub const fn direction(clicks: i16) -> &'static str {
    if clicks > 0 { "right" } else { "left" }
}

/// Watches the inputs of `hardware.toml` until Ctrl-C, or for `limit`.
pub fn folder(dir: &Path, limit: Option<Duration>) -> ExitCode {
    crate::recover(dir);
    let Some(mut config) = crate::report(midiweaver_core::config::load_hardware(dir)) else {
        return ExitCode::FAILURE;
    };
    // Nothing is sent.
    config.hardware.outputs.clear();
    let mut monitor = Monitor::new(&config);
    let router = Router::new(&config);
    let (events, received) = mpsc::channel();
    let consumer = thread::spawn(move || {
        // Printing can be slow, and the bounces must be timed.
        let (lines, printed) = mpsc::sync_channel::<String>(1024);
        let printer = thread::spawn(move || printed.iter().for_each(|line| println!("{line}")));
        let clock = Instant::now();
        for event in received {
            if matches!(event, Event::Stop) {
                break;
            }
            if let Some(line) = monitor.handle(&event, clock.elapsed()) {
                let _ = lines.try_send(line);
            }
        }
        drop(lines);
        let _ = printer.join();
        for line in monitor.summary(clock.elapsed()) {
            println!("{line}");
        }
    });
    let watch = || {
        let (stop, stopped) = mpsc::channel();
        let ask = move || {
            let _ = stop.send(());
        };
        rig::on_signals(ask, || {})?;
        let (mut rig, notices) = rig::open(&config, &router, &events)?;
        rig::report(&notices);
        let end = limit.map(|limit| Instant::now() + limit);
        while wait(&stopped, end) {
            rig::report(&rig.scan());
        }
        let _ = events.send(Event::Stop);
        consumer
            .join()
            .map_err(|_| "the monitor thread failed".to_owned())
    };
    crate::exit(watch())
}

/// Waits until the next scan. Returns `false` when it is time to stop.
fn wait(stopped: &Receiver<()>, end: Option<Instant>) -> bool {
    let left = end.map(|end| end.saturating_duration_since(Instant::now()));
    let pause = left.map_or(SCAN, |left| left.min(SCAN));
    stopped.recv_timeout(pause) == Err(RecvTimeoutError::Timeout)
        && end.is_none_or(|end| Instant::now() < end)
}

struct Monitor {
    /// In alphabetical order, like the port ids.
    inputs: Vec<(String, Watched)>,
    width: usize,
}

enum Watched {
    Midi {
        /// The controls already named, with their channel.
        named: Vec<(String, u8, ControlMessage)>,
        clock: Clock,
    },
    /// Shown with the MIDI input that it belongs to.
    Control,
    Pot(Movement, Noise),
    Switch(Contact),
    /// The clicks to the right and to the left.
    Encoder([usize; 2]),
}

impl Monitor {
    fn new(config: &Config) -> Self {
        let inputs = &config.hardware.inputs;
        let named = |device: &str| {
            let controls = inputs.iter().filter_map(|(name, input)| match input {
                Input::Control {
                    source,
                    channel,
                    message,
                    ..
                } if source == device => Some((name.clone(), *channel, plain(*message))),
                _ => None,
            });
            controls.collect()
        };
        let watched = inputs.iter().map(|(name, input)| {
            let watched = match input {
                Input::Midi { .. } | Input::Din { .. } => Watched::Midi {
                    named: named(name),
                    clock: Clock::default(),
                },
                Input::Control { .. } => Watched::Control,
                Input::Adc { deadband, .. } => Watched::Pot(
                    Movement {
                        deadband: *deadband,
                        last: None,
                    },
                    Noise::default(),
                ),
                Input::Switch { debounce_ms, .. } => Watched::Switch(Contact::new(*debounce_ms)),
                Input::Encoder { .. } => Watched::Encoder([0, 0]),
            };
            (name.clone(), watched)
        });
        let watched: Vec<_> = watched.collect();
        let shown = watched
            .iter()
            .filter(|(_, w)| !matches!(w, Watched::Control));
        Self {
            width: shown
                .map(|(name, _)| name.chars().count())
                .max()
                .unwrap_or(0),
            inputs: watched,
        }
    }

    fn at_startup(&self, input: PortId, closed: bool) -> String {
        let (name, width) = (&self.inputs[input.index()].0, self.width);
        format!("{name:width$}  {} at startup", state(closed))
    }

    /// The line to print, if this event is worth one.
    fn handle(&mut self, event: &Event, now: Duration) -> Option<String> {
        let (input, width) = match event {
            Event::Initial(input, closed) => return Some(self.at_startup(*input, *closed)),
            Event::Midi(input, _)
            | Event::Adc(input, _)
            | Event::Switch(input, _)
            | Event::Turn(input, _)
            | Event::Silent(input) => (input.index(), self.width),
            _ => return None,
        };
        let (name, watched) = &mut self.inputs[input];
        let text = match (watched, event) {
            (Watched::Midi { named, clock }, Event::Midi(_, message)) => {
                if !clock.shows(message, now) {
                    return None;
                }
                message_line(message, Some(name), named)
            }
            (Watched::Pot(movement, noise), Event::Adc(_, raw)) => {
                noise.read(*raw, now);
                if !movement.moved(*raw) {
                    return None;
                }
                reading(*raw)
            }
            (Watched::Switch(contact), Event::Switch(_, closed)) => {
                contact.change(now);
                state(*closed).into()
            }
            (Watched::Encoder(counts), Event::Turn(_, clicks)) => {
                counts[usize::from(*clicks < 0)] += 1;
                direction(*clicks).into()
            }
            (_, Event::Silent(_)) => "the device is off or unplugged".into(),
            _ => return None,
        };
        Some(format!("{name:width$}  {text}"))
    }

    /// What the potentiometers, the switches and the encoders showed about their settings.
    fn summary(&self, now: Duration) -> Vec<String> {
        let inputs = self.inputs.iter();
        inputs
            .filter_map(|(name, watched)| match watched {
                Watched::Pot(movement, noise) => {
                    Some(format!("{name}: {}", noise.advice(movement.deadband, now)))
                }
                Watched::Switch(contact) => Some(format!("{name}: {}", contact.advice())),
                Watched::Encoder([right, left]) => Some(format!(
                    "{name}: {right} to the right, {left} to the left; if this is not the number of clicks you made, change clicks_per_pulse"
                )),
                _ => None,
            })
            .collect()
    }
}

/// A message, and how to name it in `hardware.toml` or the names it has.
fn message_line(
    message: &Message,
    source: Option<&str>,
    named: &[(String, u8, ControlMessage)],
) -> String {
    let text = message.to_string();
    let Some((channel, control)) = control(message) else {
        return text;
    };
    let names: Vec<&str> = named
        .iter()
        .filter(|(_, c, message)| (*c, *message) == (channel, control))
        .map(|(name, ..)| name.as_str())
        .collect();
    let hint = if names.is_empty() {
        definition(source, channel, control)
    } else {
        format!("named {}", names.join(", "))
    };
    format!("{text:36}  {hint}")
}

/// The control that a message can be.
const fn control(message: &Message) -> Option<(u8, ControlMessage)> {
    Some(match message {
        Message::ControlChange {
            channel, number, ..
        } => (*channel, ControlMessage::Cc(*number)),
        // Velocity 0 is a release.
        Message::NoteOn {
            channel,
            note,
            velocity: 1..,
        } => (
            *channel,
            ControlMessage::Note {
                note: *note,
                release_to_zero: false,
            },
        ),
        Message::PitchBend { channel, .. } => (*channel, ControlMessage::PitchBend),
        Message::ChannelPressure { channel, .. } => (*channel, ControlMessage::Aftertouch),
        Message::ProgramChange { channel, .. } => (*channel, ControlMessage::Program),
        _ => return None,
    })
}

/// Leaves out how the control is read.
const fn plain(message: ControlMessage) -> ControlMessage {
    match message {
        ControlMessage::Note { note, .. } => ControlMessage::Note {
            note,
            release_to_zero: false,
        },
        other => other,
    }
}

/// An input to copy into `hardware.toml`.
fn definition(source: Option<&str>, channel: u8, control: ControlMessage) -> String {
    let source = source.map_or_else(String::new, |name| format!("source = {name:?}, "));
    let (kind, number) = match control {
        ControlMessage::Cc(number) => ("cc", format!(", cc = {number}")),
        ControlMessage::Note { note, .. } => ("note", format!(", note = {note}")),
        ControlMessage::PitchBend => ("pitchbend", String::new()),
        ControlMessage::Aftertouch => ("aftertouch", String::new()),
        ControlMessage::Program => ("program", String::new()),
    };
    format!("{{ type = \"{kind}\", {source}channel = {channel}{number} }}")
}

/// A MIDI clock would hide everything else: only its start is shown.
#[derive(Default)]
pub struct Clock {
    last: Option<Duration>,
}

impl Clock {
    pub fn shows(&mut self, message: &Message, now: Duration) -> bool {
        if *message != Message::RealTime(RealTime::Clock) {
            return true;
        }
        let starts = self
            .last
            .is_none_or(|last| now.saturating_sub(last) >= SILENCE);
        self.last = Some(now);
        starts
    }
}

/// The last readings of a potentiometer.
#[derive(Default)]
struct Noise {
    /// Only the changes. The first one may be older than [`REST`]: it was still
    /// the position then.
    readings: VecDeque<(Duration, u16)>,
}

impl Noise {
    fn read(&mut self, raw: u16, now: Duration) {
        self.readings.push_back((now, raw));
        while self.at_rest(now).start > 0 {
            self.readings.pop_front();
        }
    }

    /// The readings that were a position of the potentiometer since [`REST`].
    fn at_rest(&self, now: Duration) -> std::ops::Range<usize> {
        let old = now.saturating_sub(REST);
        let start = self.readings.partition_point(|(at, _)| *at <= old);
        start.saturating_sub(1)..self.readings.len()
    }

    fn advice(&self, deadband: u16, now: Duration) -> String {
        let readings = self.readings.range(self.at_rest(now)).map(|(_, raw)| *raw);
        let (Some(low), Some(high)) = (readings.clone().min(), readings.max()) else {
            return "never read".into();
        };
        let noise = high - low;
        let seconds = REST.as_secs();
        let found = format!("varied by {noise} in the last {seconds} s (raw {low} to {high})");
        // A movement is reported from `deadband` on.
        if noise < deadband {
            format!("{found}, deadband = {deadband} is enough")
        } else {
            let wanted = noise + 1;
            format!("{found}, if nobody turned it, set deadband to at least {wanted}")
        }
    }
}

/// How a switch bounces.
struct Contact {
    debounce: Duration,
    /// The first and the last change of a press or a release.
    burst: Option<(Duration, Duration)>,
    changes: usize,
    longest: Duration,
}

impl Contact {
    fn new(debounce_ms: u16) -> Self {
        Self {
            debounce: Duration::from_millis(debounce_ms.into()),
            burst: None,
            changes: 0,
            longest: Duration::ZERO,
        }
    }

    fn change(&mut self, now: Duration) {
        let first = match self.burst {
            Some((first, last)) if now.saturating_sub(last) < BOUNCE => first,
            _ => {
                self.changes += 1;
                now
            }
        };
        self.burst = Some((first, now));
        self.longest = self.longest.max(now.saturating_sub(first));
    }

    fn advice(&self) -> String {
        let changes = match self.changes {
            0 => return "never changed".into(),
            1 => "1 change".into(),
            several => format!("{several} changes"),
        };
        if self.longest.is_zero() {
            return format!("{changes}, no bounce seen");
        }
        let longest = self.longest.as_secs_f64() * 1000.0;
        let debounce = self.debounce.as_millis();
        let found = format!("{changes}, bounces of up to {longest:.1} ms");
        if self.longest < self.debounce {
            format!("{found}, debounce_ms = {debounce} is enough")
        } else {
            let wanted = self.longest.as_millis() + 1;
            format!("{found}, set debounce_ms to at least {wanted}")
        }
    }
}

/// Listens to every MIDI device until Ctrl-C, or for `limit`.
pub fn everything(limit: Option<Duration>) -> ExitCode {
    crate::exit(listen(limit))
}

fn listen(limit: Option<Duration>) -> Result<(), String> {
    let alsa = Alsa::new().map_err(|error| error.to_string())?;
    let mut signals = Signals::new([SIGINT, SIGTERM])
        .map_err(|error| format!("cannot handle signals: {error}"))?;
    let (stop, stopped) = mpsc::channel();
    thread::spawn(move || {
        for _ in signals.forever() {
            let _ = stop.send(());
        }
    });
    let (heard, received) = mpsc::channel();
    let printer = thread::spawn(move || print(&received));
    let mut listener = Listener::new(alsa, heard);
    let notices = listener.scan();
    if notices.is_empty() {
        eprintln!("no MIDI device sends anything here: waiting for one");
    }
    notices.iter().for_each(|notice| eprintln!("{notice}"));
    let end = limit.map(|limit| Instant::now() + limit);
    while wait(&stopped, end) {
        for notice in listener.scan() {
            eprintln!("{notice}");
        }
    }
    drop(listener);
    let _ = printer.join();
    Ok(())
}

/// Ends once every port is closed.
fn print(heard: &Receiver<Heard>) {
    let start = Instant::now();
    let mut clocks: BTreeMap<String, Clock> = BTreeMap::new();
    for Heard { port, message } in heard {
        let clock = clocks.entry(port.clone()).or_default();
        if clock.shows(&message, start.elapsed()) {
            println!("{port}  {}", message_line(&message, None, &[]));
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Heard {
    /// The name of the port.
    port: String,
    message: Message,
}

/// Keeps every MIDI input open, as devices come and go.
struct Listener<B> {
    backend: B,
    /// By port id. `None` for a port that could not be opened, not to try
    /// again at each scan.
    ports: BTreeMap<String, Option<Box<dyn Any>>>,
    heard: Sender<Heard>,
}

impl<B: Backend> Listener<B> {
    const fn new(backend: B, heard: Sender<Heard>) -> Self {
        Self {
            backend,
            ports: BTreeMap::new(),
            heard,
        }
    }

    /// Returns what is new.
    fn scan(&mut self) -> Vec<String> {
        let present = self.backend.inputs();
        self.ports
            .retain(|id, _| present.iter().any(|port| port.id == *id));
        let mut notices = Vec::new();
        for port in present {
            if self.ports.contains_key(&port.id) {
                continue;
            }
            let (heard, name) = (self.heard.clone(), port.name.clone());
            let opened = self.backend.open_input(
                &port,
                Box::new(move |received| {
                    if let Received::Message(bytes) = received
                        && let Some(message) = Message::parse(bytes)
                    {
                        let _ = heard.send(Heard {
                            port: name.clone(),
                            message,
                        });
                    }
                }),
            );
            notices.push(match &opened {
                Ok(_) => format!("listening to `{}`", port.name),
                Err(error) => format!("cannot listen to `{}`: {error}", port.name),
            });
            self.ports.insert(port.id, opened.ok());
        }
        notices
    }
}

#[cfg(test)]
mod tests {
    use midiweaver_core::router::Router;

    use super::*;
    use crate::test_support::{FakeBackend, config};

    const fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn message(bytes: &[u8]) -> Message {
        Message::parse(bytes).unwrap()
    }

    #[test]
    fn a_message_comes_with_its_definition() {
        let line = |bytes: &[u8]| message_line(&message(bytes), None, &[]);
        assert_eq!(
            line(&[0xB0, 16, 90]),
            "cc 16 = 90, channel 1                 { type = \"cc\", channel = 1, cc = 16 }"
        );
        assert_eq!(
            line(&[0x99, 36, 101]),
            "note 36 on, velocity 101, channel 10  { type = \"note\", channel = 10, note = 36 }"
        );
        assert!(line(&[0xE1, 0, 64]).ends_with("  { type = \"pitchbend\", channel = 2 }"));
        assert!(line(&[0xD0, 9]).ends_with("  { type = \"aftertouch\", channel = 1 }"));
        assert!(line(&[0xC0, 9]).ends_with("  { type = \"program\", channel = 1 }"));
        // Releasing a pad does not name it again.
        assert_eq!(line(&[0x90, 36, 0]), "note 36 on, velocity 0, channel 1");
        assert_eq!(line(&[0x80, 36, 0]), "note 36 off, velocity 0, channel 1");
    }

    /// What is printed can really be copied.
    #[test]
    fn definitions_are_valid() {
        let messages: [&[u8]; 5] = [
            &[0xB0, 16, 90],
            &[0x99, 36, 101],
            &[0xE1, 0, 64],
            &[0xD0, 9],
            &[0xC0, 9],
        ];
        let mut text = String::from("[inputs]\npads = { type = \"midi\", device = \"MPK\" }\n");
        for (i, bytes) in messages.iter().enumerate() {
            let (channel, control) = control(&message(bytes)).unwrap();
            let definition = definition(Some("pads"), channel, control);
            text.push_str(&format!("control_{i} = {definition}\n"));
        }
        let dir = std::env::temp_dir().join(format!("midiweaver-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("hardware.toml"), text).unwrap();
        let config = midiweaver_core::config::load_hardware(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        let mut monitor = Monitor::new(&config.unwrap());

        // Once named, they are shown by their name.
        for (i, bytes) in messages.iter().enumerate() {
            let router = monitor.inputs.iter().position(|(n, _)| n == "pads");
            assert_eq!(router, Some(5));
            let Watched::Midi { named, .. } = &mut monitor.inputs[5].1 else {
                panic!("not a MIDI input");
            };
            let line = message_line(&message(bytes), Some("pads"), named);
            assert!(line.ends_with(&format!("  named control_{i}")), "{line}");
        }
    }

    #[test]
    fn inputs_are_shown_by_name() {
        let config = config("04-controls");
        let controller = Router::new(&config).input("controller").unwrap();
        let mut monitor = Monitor::new(&config);
        let mut line =
            |bytes: &[u8]| monitor.handle(&Event::Midi(controller, message(bytes)), ms(0));
        assert_eq!(
            line(&[0xB0, 16, 90]).unwrap(),
            "controller  cc 16 = 90, channel 1                 named reverb"
        );
        assert_eq!(
            line(&[0xB0, 99, 1]).unwrap(),
            "controller  cc 99 = 1, channel 1                  \
             { type = \"cc\", source = \"controller\", channel = 1, cc = 99 }"
        );
    }

    #[test]
    fn only_the_start_of_a_clock_is_shown() {
        let mut clock = Clock::default();
        let tick = message(&[0xF8]);
        assert!(clock.shows(&tick, ms(0)));
        assert!(!clock.shows(&tick, ms(20)));
        assert!(clock.shows(&message(&[0xFA]), ms(21)));
        assert!(!clock.shows(&tick, ms(40)));
        assert!(clock.shows(&tick, ms(2000)));
    }

    #[test]
    fn a_device_that_goes_silent_is_reported() {
        let config = config("15-midi-din");
        let keyboard = Router::new(&config).input("keyboard").unwrap();
        assert_eq!(
            Monitor::new(&config)
                .handle(&Event::Silent(keyboard), ms(0))
                .unwrap(),
            "keyboard  the device is off or unplugged"
        );
    }

    #[test]
    fn the_clicks_of_an_encoder_are_counted() {
        let config = config("14-wired-encoder");
        let encoder = Router::new(&config).input("encoder").unwrap();
        let mut monitor = Monitor::new(&config);
        let mut line = |clicks| monitor.handle(&Event::Turn(encoder, clicks), ms(0));
        assert_eq!(line(1).unwrap(), "encoder  right");
        assert_eq!(line(1).unwrap(), "encoder  right");
        assert_eq!(line(-1).unwrap(), "encoder  left");
        let summary = monitor.summary(ms(0));
        assert!(summary[0].starts_with("encoder: 2 to the right, 1 to the left;"));
    }

    #[test]
    fn pots_and_switches_are_shown_and_summed_up() {
        let config = config("02-gpio");
        let router = Router::new(&config);
        let pot = router.input("pot").unwrap();
        let button = router.input("button").unwrap();
        let mut monitor = Monitor::new(&config);
        assert_eq!(
            monitor.summary(ms(0)),
            ["button: never changed", "pot: never read"]
        );
        assert_eq!(monitor.at_startup(button, false), "button  off at startup");

        let mut line = |event, at| monitor.handle(&event, ms(at));
        assert_eq!(
            line(Event::Adc(pot, 100), 0).unwrap(),
            "pot     raw 100, 0.10"
        );
        assert_eq!(
            line(Event::Adc(pot, 512), 1000).unwrap(),
            "pot     raw 512, 0.50"
        );
        assert_eq!(line(Event::Adc(pot, 514), 3000), None);
        assert_eq!(line(Event::Adc(pot, 511), 4000), None);
        assert_eq!(
            line(Event::Switch(button, true), 5000).unwrap(),
            "button  on"
        );
        assert_eq!(
            line(Event::Switch(button, false), 5001).unwrap(),
            "button  off"
        );
        assert_eq!(
            line(Event::Switch(button, true), 5003).unwrap(),
            "button  on"
        );
        assert_eq!(
            line(Event::Switch(button, false), 5500).unwrap(),
            "button  off"
        );
        assert_eq!(
            monitor.summary(ms(7000)),
            [
                "button: 2 changes, bounces of up to 3.0 ms, debounce_ms = 10 is enough",
                "pot: varied by 3 in the last 5 s (raw 511 to 514), deadband = 4 is enough",
            ]
        );
    }

    #[test]
    fn the_noise_is_that_of_the_last_seconds() {
        let mut noise = Noise::default();
        noise.read(0, ms(0));
        noise.read(500, ms(1000));
        assert!(
            noise
                .advice(4, ms(5000))
                .ends_with("set deadband to at least 501")
        );
        // It has not moved since: 500 is its position.
        assert_eq!(
            noise.advice(4, ms(9000)),
            "varied by 0 in the last 5 s (raw 500 to 500), deadband = 4 is enough"
        );
        noise.read(504, ms(9000));
        assert!(
            noise
                .advice(4, ms(9000))
                .ends_with("set deadband to at least 5")
        );
        assert_eq!(noise.readings.len(), 2);
    }

    #[test]
    fn long_bounces_ask_for_a_longer_debounce() {
        let mut contact = Contact::new(5);
        contact.change(ms(100));
        assert_eq!(contact.advice(), "1 change, no bounce seen");
        contact.change(ms(108));
        assert_eq!(
            contact.advice(),
            "1 change, bounces of up to 8.0 ms, set debounce_ms to at least 9"
        );
    }

    #[test]
    fn every_device_is_heard_as_it_comes_and_goes() {
        let fake = FakeBackend::default();
        let (heard, received) = mpsc::channel();
        let mut listener = Listener::new(fake.clone(), heard);
        assert!(listener.scan().is_empty());
        fake.plug_input("1", "MPK mini");
        assert_eq!(listener.scan(), ["listening to `MPK mini`"]);
        assert!(listener.scan().is_empty());
        fake.receive("1", &[0xF8]);
        fake.receive("1", &[0xFE]);
        let clock = Heard {
            port: "MPK mini".into(),
            message: message(&[0xF8]),
        };
        assert_eq!(received.try_iter().collect::<Vec<_>>(), [clock]);

        fake.unplug("1");
        listener.scan();
        assert!(!fake.is_open("1"));
        fake.plug_input("1", "MPK mini");
        assert_eq!(listener.scan().len(), 1);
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
