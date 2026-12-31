//! `midiweaver bench`: the time that the engine takes to compute, without any
//! device.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use midiweaver_core::config::{Config, ConfigError};
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::play::{Action, Player, Sample, Sources, large, nodes};
use midiweaver_core::router::Router;

/// How long each configuration is played, unless there are enough events.
const LENGTH: Duration = Duration::from_secs(3);
const EVENTS: usize = 200_000;
/// The same for each node.
const NODE_LENGTH: Duration = Duration::from_millis(100);
/// Events that are measured together: one alone is too short.
const BATCH: usize = 200;
/// The largest configuration that must play well: a scene for each song.
const SCENES: usize = 10;
const ROUTES: usize = 50;

/// What the engine reacts to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Notes,
    Controls,
    Scene,
    Clock,
    /// Arpeggios, envelopes and all that goes on by itself.
    Time,
}

impl Kind {
    const fn name(self) -> &'static str {
        match self {
            Self::Notes => "notes",
            Self::Controls => "controls",
            Self::Scene => "scene changes",
            Self::Clock => "clock",
            Self::Time => "time passing",
        }
    }
}

/// Measures the configurations of these folders, or else the nodes and large
/// configurations.
pub fn bench(folders: &[&Path]) -> ExitCode {
    println!("{}", machine());
    if cfg!(debug_assertions) {
        println!("this is a debug build: it is much slower");
    }
    if folders.is_empty() {
        return match built_in() {
            Ok(()) => ExitCode::SUCCESS,
            Err(errors) => {
                for error in errors {
                    eprintln!("{error}");
                }
                ExitCode::FAILURE
            }
        };
    }
    let mut result = ExitCode::SUCCESS;
    for folder in folders {
        println!("\n{}", folder.display());
        match crate::load(folder) {
            Some(config) => println!("{}", Report(&measure(&config, LENGTH))),
            None => result = ExitCode::FAILURE,
        }
    }
    result
}

fn built_in() -> Result<(), Vec<ConfigError>> {
    for (sources, title) in [
        (Sources::Mixed, "10 for the keyboard, 40 with a knob each"),
        (Sources::Keyboard, "all for the same keyboard"),
    ] {
        let config = large(SCENES, ROUTES, sources)?;
        println!("\n{SCENES} scenes of {ROUTES} routes, {title}");
        println!("{}", Report(&measure(&config, LENGTH)));
    }
    println!("\nOne event through a route with each node, on average");
    for node in nodes()? {
        let time = measure_node(&node, NODE_LENGTH);
        println!("{:<15}{:>9}", node.name, micros(time));
    }
    Ok(())
}

/// The model of the Pi, which must go with the results.
fn machine() -> String {
    let model = fs::read_to_string("/proc/device-tree/model");
    let model = model.unwrap_or_else(|_| "unknown computer".into());
    let version = env!("CARGO_PKG_VERSION");
    // The text ends with a 0.
    let model = model.trim_end_matches('\0');
    format!("{model}, MidiWeaver {version}")
}

type Times = BTreeMap<Kind, Vec<Duration>>;

/// Plays everything that `config` listens to, and times each reaction.
fn measure(config: &Config, length: Duration) -> Times {
    let mut times = Times::new();
    let mut router = Router::new(config);
    let mut player = Player::new(config, &router);
    let start = Instant::now();
    let send = |_, message: &Message| {
        black_box(message);
    };
    for _ in 0..EVENTS {
        let Some((now, action)) = player.play().filter(|_| start.elapsed() < length) else {
            break;
        };
        while let Some(deadline) = router.next_deadline().filter(|time| *time <= now) {
            let start = Instant::now();
            router.poll(deadline, send);
            times.entry(Kind::Time).or_default().push(start.elapsed());
        }
        let scene = router.scene();
        let start = Instant::now();
        action.play(&mut router, now, send);
        let time = start.elapsed();
        let kind = match action {
            _ if router.scene() != scene => Kind::Scene,
            Action::Midi(_, Message::NoteOn { .. } | Message::NoteOff { .. }) => Kind::Notes,
            Action::Midi(_, Message::RealTime(RealTime::Clock | RealTime::Start)) => Kind::Clock,
            _ => Kind::Controls,
        };
        times.entry(kind).or_default().push(time);
    }
    times
}

/// The median of the averages of each batch, with what time does meanwhile.
fn measure_node(node: &Sample, length: Duration) -> Duration {
    let mut router = Router::new(&node.config);
    let mut player = Player::new(&node.config, &router);
    let mut averages = Vec::new();
    let mut batch = Vec::with_capacity(BATCH);
    let begin = Instant::now();
    while begin.elapsed() < length || averages.is_empty() {
        batch.clear();
        while batch.len() < BATCH {
            let Some((now, action)) = player.play() else {
                return Duration::ZERO;
            };
            let is_note = matches!(
                action,
                Action::Midi(_, Message::NoteOn { .. } | Message::NoteOff { .. })
            );
            if is_note == node.reads_notes {
                batch.push((now, action));
            }
        }
        let start = Instant::now();
        for (now, action) in &batch {
            while let Some(deadline) = router.next_deadline().filter(|time| time <= now) {
                router.poll(deadline, |_, message| {
                    black_box(message);
                });
            }
            action.play(&mut router, *now, |_, message| {
                black_box(message);
            });
        }
        averages.push(start.elapsed() / BATCH as u32);
    }
    averages.sort_unstable();
    averages[averages.len() / 2]
}

/// One line for each kind of event.
struct Report<'a>(&'a Times);

impl fmt::Display for Report<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return write!(f, "nothing to play");
        }
        write!(
            f,
            "{:<15}{:>9}{:>11}{:>11}{:>11}",
            "", "count", "median", "p99", "max"
        )?;
        for (kind, times) in self.0 {
            let mut times = times.clone();
            times.sort_unstable();
            let last = times.len() - 1;
            let at = |percent: usize| micros(times[last * percent / 100]);
            write!(
                f,
                "\n{:<15}{:>9}{:>11}{:>11}{:>11}",
                kind.name(),
                times.len(),
                at(50),
                at(99),
                at(100)
            )?;
        }
        Ok(())
    }
}

fn micros(time: Duration) -> String {
    format!("{:.2} µs", time.as_secs_f64() * 1e6)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::config;

    #[test]
    fn each_kind_of_event_is_timed() {
        let short = Duration::from_millis(200);
        let kinds = |example| {
            let times = measure(&config(example), short);
            times.into_keys().collect::<Vec<_>>()
        };
        assert_eq!(
            kinds("06-scenes"),
            [Kind::Notes, Kind::Controls, Kind::Scene]
        );
        assert_eq!(
            kinds("21-rhythms"),
            [Kind::Notes, Kind::Controls, Kind::Clock, Kind::Time]
        );
        assert_eq!(kinds("02-gpio"), [Kind::Controls, Kind::Time]);
        for node in nodes().unwrap() {
            assert!(measure_node(&node, Duration::ZERO) > Duration::ZERO);
        }
    }

    #[test]
    fn the_report_gives_percentiles() {
        let times = (1..=200).map(Duration::from_micros).collect();
        let report = Times::from([(Kind::Time, times)]);
        assert_eq!(
            Report(&report).to_string(),
            "                   count     median        p99        max\n\
             time passing         200  100.00 µs  198.00 µs  200.00 µs"
        );
        assert_eq!(Report(&Times::new()).to_string(), "nothing to play");
    }
}
