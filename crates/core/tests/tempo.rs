//! `[clock]`, and the durations that follow the tempo.

use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::Router;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
drums = { type = "midi", device = "b" }
knob = { type = "cc", source = "keys", channel = 1, cc = 1 }
enc = { type = "cc", source = "keys", channel = 1, cc = 20, right = 1, left = 127 }
[outputs]
synth = { type = "midi", device = "c" }
"#;
const ROUTE: &str = "[[routes]]\nuse = \"test\"\ninputs = { in = \"keys\" }\nto = \"synth\"\n";
const TICK: Message = Message::RealTime(RealTime::Clock);

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("tempo_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

/// A patch that holds everything back for `time`.
fn patch(time: &str) -> String {
    format!(
        r#"
[inputs]
in = "midi"
turn = {{ type = "unipolar", optional = true }}
[outputs]
out = "midi"
[params]
time = {{ type = "duration", default = "1/8" }}
[[flows]]
from = "turn"
through = [{{ node = "to_duration", out = ["10ms", "1s"] }}]
to = "$time"
[[flows]]
from = "in"
through = [{{ node = "delay", time = "{time}" }}]
to = "out"
"#
    )
}

fn clock(keys: &str) -> String {
    format!("[clock]\n{keys}\n{ROUTE}")
}

struct Rig {
    router: Router,
    /// In microseconds.
    now: u64,
}

impl Rig {
    fn new(name: &str, setup: &str, patch: &str) -> Self {
        let router = Router::new(&load(name, setup, patch).unwrap());
        Self { router, now: 0 }
    }

    fn send(&mut self, from: &str, message: &Message) {
        let input = self.router.input(from).unwrap();
        self.router.poll(Duration::from_micros(self.now), |_, _| {});
        self.router.handle(input, message, |_, _| {});
    }

    /// Ticks at these intervals, in microseconds, the first one at once.
    fn ticks(&mut self, from: &str, intervals: impl IntoIterator<Item = u64>) {
        self.send(from, &TICK);
        for interval in intervals {
            self.now += interval;
            self.send(from, &TICK);
        }
    }

    /// How long a note is held back, in microseconds.
    fn delay(&mut self) -> u64 {
        let on = Message::NoteOn {
            channel: 1,
            note: 60,
            velocity: 100,
        };
        self.send("keys", &on);
        let due = self.router.next_deadline().unwrap();
        self.router.panic(|_, _| {});
        u64::try_from(due.as_micros()).unwrap() - self.now
    }
}

#[test]
fn a_note_value_is_a_part_of_a_whole_note() {
    for (i, (written, expected)) in [
        ("1/4", 500_000),
        ("1/8", 250_000),
        ("1/8.", 375_000),
        ("1/8t", 166_666),
        ("1/4t", 333_333),
        ("3/16", 375_000),
        ("1/64", 31_250),
        ("1/1", 2_000_000),
        ("4/1", 8_000_000),
        // Not those of the tempo.
        ("250ms", 250_000),
        ("120bpm", 500_000),
        ("90bpm", 666_666),
    ]
    .into_iter()
    .enumerate()
    {
        let setup = clock("tempo = \"120bpm\"");
        let mut rig = Rig::new(&format!("value_{i}"), &setup, &patch(written));
        assert_eq!(rig.delay(), expected, "{written}");
    }
}

/// A tempo is the duration of a beat.
#[test]
fn a_tempo_can_be_written_like_any_duration() {
    for (i, (tempo, expected)) in [
        ("20bpm", 3_000_000),
        ("300bpm", 200_000),
        ("2Hz", 500_000),
        ("600ms", 600_000),
        ("87.5bpm", 685_714),
    ]
    .into_iter()
    .enumerate()
    {
        let setup = clock(&format!("tempo = \"{tempo}\""));
        let mut rig = Rig::new(&format!("tempo_{i}"), &setup, &patch("1/4"));
        assert_eq!(rig.delay(), expected, "{tempo}");
    }
}

fn followed(name: &str) -> Rig {
    let setup = clock("from = \"drums\"\ntempo = \"120bpm\"");
    Rig::new(name, &setup, &patch("1/4"))
}

#[test]
fn the_tempo_is_that_of_the_clock() {
    let mut rig = followed("clock");
    rig.ticks("drums", [25_000; 5]);
    assert_eq!(rig.delay(), 500_000, "too early to know");
    rig.now += 25_000;
    rig.ticks("drums", []);
    assert_eq!(rig.delay(), 600_000);
    // Another tempo is reached after one beat, since the average is over it.
    rig.now += 20_000;
    rig.ticks("drums", [20_000; 11]);
    assert!((480_000..600_000).contains(&rig.delay()));
    rig.now += 20_000;
    rig.ticks("drums", [20_000; 13]);
    assert_eq!(rig.delay(), 480_000);
}

#[test]
fn irregular_ticks_give_a_steady_tempo() {
    let mut rig = followed("jitter");
    // Early and late by 3 ms.
    let intervals = [28_000, 25_000, 19_000, 28_000];
    rig.ticks("drums", intervals.into_iter().cycle().take(24));
    for interval in intervals.into_iter().cycle().take(48) {
        rig.now += interval;
        rig.ticks("drums", []);
        let error = rig.delay().abs_diff(600_000);
        assert!(error <= 6_000, "{error}");
    }
}

#[test]
fn a_pause_does_not_change_the_tempo() {
    let mut rig = followed("pause");
    rig.ticks("drums", [25_000; 24]);
    for pause in [100_000, 10_000_000] {
        rig.now += pause;
        assert_eq!(rig.delay(), 600_000);
        rig.ticks("drums", [25_000; 3]);
        assert_eq!(rig.delay(), 600_000);
        rig.now += 25_000;
        rig.ticks("drums", [25_000; 24]);
        assert_eq!(rig.delay(), 600_000);
    }
}

#[test]
fn the_tempo_stays_when_the_clock_is_unplugged() {
    let mut rig = followed("unplug");
    rig.ticks("drums", [25_000; 24]);
    let drums = rig.router.input("drums").unwrap();
    rig.router.unplug(drums, |_, _| {});
    assert_eq!(rig.delay(), 600_000);
    // Back at once with another tempo: the gap is not measured.
    rig.now += 60_000;
    rig.ticks("drums", [20_000; 6]);
    assert_eq!(rig.delay(), 480_000);
}

#[test]
fn slow_and_fast_clocks_have_limits() {
    let mut rig = followed("limits");
    // 20 bpm, then 12.
    rig.ticks("drums", [125_000; 24]);
    assert_eq!(rig.delay(), 3_000_000);
    rig.now += 200_000;
    rig.ticks("drums", [200_000; 24]);
    assert_eq!(rig.delay(), 3_000_000);
    // All at once.
    rig.ticks("drums", [0; 30]);
    assert_eq!(rig.delay(), 200_000);
}

#[test]
fn the_clock_of_another_device_does_not_count() {
    let mut rig = followed("other");
    rig.ticks("keys", [25_000; 24]);
    assert_eq!(rig.delay(), 500_000);

    let mut rig = Rig::new("internal", &clock("tempo = \"120bpm\""), &patch("1/4"));
    rig.ticks("drums", [25_000; 24]);
    assert_eq!(rig.delay(), 500_000);
    assert_eq!(rig.router.take_tempo(), None);
}

#[test]
fn the_tempo_is_reported_when_it_changes() {
    let mut rig = followed("report");
    rig.ticks("drums", [25_000; 23]);
    assert_eq!(rig.router.take_tempo(), None);
    rig.now += 25_000;
    rig.ticks("drums", []);
    let near = |found: Option<f64>, wanted: f64| found.is_some_and(|f| (f - wanted).abs() < 0.01);
    assert!(near(rig.router.take_tempo(), 100.0));
    assert_eq!(rig.router.take_tempo(), None);
    rig.now += 24_950;
    rig.ticks("drums", [24_950; 30]);
    assert_eq!(rig.router.take_tempo(), None);
    rig.now += 20_000;
    rig.ticks("drums", [20_000; 30]);
    assert!(near(rig.router.take_tempo(), 125.0));
}

/// A note that waits keeps its delay, and so does its release.
#[test]
fn a_new_tempo_is_for_the_next_notes() {
    let mut rig = followed("next");
    let on = Message::NoteOn {
        channel: 1,
        note: 60,
        velocity: 100,
    };
    rig.send("keys", &on);
    rig.ticks("drums", [25_000; 6]);
    assert_eq!(rig.router.next_deadline(), Some(Duration::from_millis(500)));
    let off = Message::NoteOff {
        channel: 1,
        note: 60,
        velocity: 0,
    };
    rig.send("keys", &off);
    let mut sent = Vec::new();
    while let Some(now) = rig.router.next_deadline() {
        rig.router.poll(now, |_, message| {
            sent.push((now.as_millis(), message.clone()))
        });
    }
    assert_eq!(sent, [(500, on), (650, off)]);
}

/// From an eighth note at this tempo, 250 ms, whatever the flow gives next.
#[test]
fn an_encoder_starts_from_a_note_value() {
    let setup = clock("tempo = \"120bpm\"")
        .replace("{ in = \"keys\" }", "{ in = \"keys\", turn = \"enc\" }");
    let mut rig = Rig::new("encoder", &setup, &patch("$time"));
    assert_eq!(rig.delay(), 250_000);
    let turn = Message::ControlChange {
        channel: 1,
        number: 20,
        value: 1,
    };
    rig.send("keys", &turn);
    rig.router.panic(|_, _| {});
    let delay = rig.delay();
    assert!((255_000..285_000).contains(&delay), "{delay}");
}

#[test]
fn mistakes() {
    let duration = "a duration from 0 to 60 s, such as \"250ms\", \"1.5s\", \"2Hz\" or \"1/8\"";
    let tempo = "`[clock]`: `tempo` must be from 20 to 300 bpm, such as \"120bpm\"";
    let quarter = patch("1/4");
    let mut cases = vec![
        (
            ROUTE.to_owned(),
            quarter.clone(),
            "setup.toml:1: this route uses note values, such as \"1/8\": they need a tempo, in `[clock]`".to_owned(),
        ),
        (
            clock(""),
            quarter.clone(),
            "setup.toml:1: `[clock]`: missing key `tempo`".into(),
        ),
        (
            clock("tempo = \"120bpm\"\nrate = 1"),
            quarter.clone(),
            "setup.toml:3: `[clock]`: unknown key `rate`".into(),
        ),
        (
            clock("tempo = \"120bpm\"\nfrom = \"drum\""),
            quarter.clone(),
            "setup.toml:3: unknown input `drum`".into(),
        ),
        (
            clock("tempo = \"120bpm\"\nfrom = \"knob\""),
            quarter.clone(),
            "setup.toml:3: `[clock]` expects midi, but `knob` is unipolar".into(),
        ),
        (
            clock("tempo = \"120bpm\""),
            quarter.replace("\"10ms\"", "\"1/16\""),
            "test.toml:11: node `to_duration`: `out` cannot contain a note value, such as \"1/8\": most durations between two of them do not follow the tempo. Use a `selector` parameter to choose among them".into(),
        ),
    ];
    for wrong in ["19bpm", "301bpm", "120", "0bpm", "1/4", "fast", "4s"] {
        let setup = clock(&format!("tempo = \"{wrong}\""));
        cases.push((setup, quarter.clone(), format!("setup.toml:2: {tempo}")));
    }
    cases.push((
        clock("tempo = 120"),
        quarter,
        format!("setup.toml:2: {tempo}"),
    ));
    for wrong in [
        "1/3", "0/4", "1/0", "1/128", "5/1", "4/1.", "1/8tt", "1/8 .", "/8", "1/", "+1/8", "1/8/2",
        "1.5/8", "1/8ms", "300/64",
    ] {
        cases.push((
            clock("tempo = \"120bpm\""),
            patch(wrong),
            format!("test.toml:15: node `delay`: `time` must be {duration}"),
        ));
    }
    for (i, (setup, patch, expected)) in cases.into_iter().enumerate() {
        let errors = load(&format!("error_{i}"), &setup, &patch).unwrap_err();
        assert!(
            errors.len() == 1 && errors[0].ends_with(&expected),
            "{errors:?}, not {expected}"
        );
    }
}

/// Wherever the note value is.
#[test]
fn a_note_value_needs_a_clock() {
    let selector = patch("$time").replace(
        "{ type = \"duration\", default = \"1/8\" }",
        "{ type = \"selector\", options = [\"1/8\", \"100ms\"], default = 1 }",
    );
    let selector = selector
        .replace(
            "turn = { type = \"unipolar\"",
            "turn = { type = \"selector\", positions = 2",
        )
        .replace("{ node = \"to_duration\", out = [\"10ms\", \"1s\"] }", "");
    let connected = ROUTE.replace("{ in = \"keys\" }", "{ in = \"keys\", turn = \"sel\" }");
    let hardware = HARDWARE.replace(
        "[outputs]",
        "sel = { type = \"cc\", source = \"keys\", channel = 1, cc = 2, as = \"selector\" }\n[outputs]",
    );
    // The control may choose it.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("tempo_selector");
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    fs::write(dir.join("patches/test.toml"), &selector).unwrap();
    for (setup, valid) in [
        (connected.clone(), false),
        (format!("[clock]\ntempo = \"90bpm\"\n{connected}"), true),
    ] {
        fs::write(dir.join("setup.toml"), setup).unwrap();
        assert_eq!(config::load(&dir).is_ok(), valid);
    }
    // Nothing can choose it.
    assert!(load("fixed", ROUTE, &selector).is_ok());

    // The start of a parameter that a flow sets.
    let turned = ROUTE.replace("{ in = \"keys\" }", "{ in = \"keys\", turn = \"knob\" }");
    assert!(load("start", &turned, &patch("$time")).is_err());
}

#[test]
fn a_useless_clock_gives_a_warning() {
    let warnings = |name: &str, time: &str| {
        let config = load(name, &clock("tempo = \"120bpm\""), &patch(time)).unwrap();
        config
            .warnings
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    };
    let warning = "setup.toml:1: `[clock]` has no effect: it has no `to`, and no duration is a note value, such as \"1/8\"";
    let found = warnings("useless", "100ms");
    assert!(found.iter().any(|w| w.ends_with(warning)), "{found:?}");
    let found = warnings("useful", "1/4");
    assert!(!found.iter().any(|w| w.contains("clock")), "{found:?}");
}
