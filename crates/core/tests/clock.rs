//! The clock that is sent to the outputs, and what sets its tempo.

use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::Router;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
master = { type = "midi", device = "b" }
knob = { type = "cc", source = "keys", channel = 1, cc = 1 }
button = { type = "cc", source = "keys", channel = 1, cc = 2, as = "on_off" }
enc = { type = "cc", source = "keys", channel = 1, cc = 20, right = 1, left = 127 }
pan = { type = "cc", source = "keys", channel = 1, cc = 10 }
switch = { type = "switch", pin = "GPIO5", debounce_ms = 5 }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0, deadband = 4 }
[outputs]
a = { type = "midi", device = "c" }
b = { type = "midi", device = "d" }
"#;
/// Everything from the keyboard to `a` and `b`.
const ROUTE: &str = "[[routes]]\nfrom = \"keys\"\nto = [\"a\", \"b\"]\n";

const CLOCK: Message = Message::RealTime(RealTime::Clock);
const START: Message = Message::RealTime(RealTime::Start);
const CONTINUE: Message = Message::RealTime(RealTime::Continue);
const STOP: Message = Message::RealTime(RealTime::Stop);

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("clock_{name}"));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    config::load(&dir).map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

fn setup(clock: &str) -> String {
    format!("[clock]\n{clock}\n{ROUTE}")
}

/// What was sent: the time in microseconds, the output and the message.
type Sent = Vec<(u128, String, Message)>;

struct Rig {
    router: Router,
    now: Duration,
    sent: Sent,
}

impl Rig {
    fn new(name: &str, clock: &str) -> Self {
        Self {
            router: Router::new(&load(name, &setup(clock)).unwrap()),
            now: Duration::ZERO,
            sent: Vec::new(),
        }
    }

    /// Lets the time go by, with nothing late.
    fn at(&mut self, ms: u64) -> &mut Self {
        let end = Duration::from_millis(ms);
        while let Some(now) = self.router.next_deadline().filter(|now| *now <= end) {
            self.poll(now);
        }
        self.now = end;
        self
    }

    fn poll(&mut self, now: Duration) {
        self.now = now;
        let mut sent = Vec::new();
        self.router
            .poll(now, |to, message| sent.push((to, message.clone())));
        self.keep(sent);
    }

    fn keep(&mut self, sent: Vec<(midiweaver_core::router::PortId, Message)>) {
        let now = self.now.as_micros();
        for (to, message) in sent {
            self.sent
                .push((now, self.router.output_name(to).to_owned(), message));
        }
    }

    fn receive(&mut self, from: &str, message: &Message) -> &mut Self {
        self.poll(self.now);
        let input = self.router.input(from).unwrap();
        let mut sent = Vec::new();
        self.router.handle(input, message, |to, message| {
            sent.push((to, message.clone()));
        });
        self.keep(sent);
        self
    }

    fn cc(&mut self, number: u8, value: u8) -> &mut Self {
        self.receive("keys", &cc(number, value))
    }

    /// What one output has received since the last call.
    fn take(&mut self, output: &str) -> Vec<(u128, Message)> {
        let of = |(at, to, message)| (to == output).then_some((at, message));
        std::mem::take(&mut self.sent)
            .into_iter()
            .filter_map(of)
            .collect()
    }

    fn ticks(&mut self) -> Vec<u128> {
        let ticks = self.take("a").into_iter();
        ticks
            .filter_map(|(at, message)| (message == CLOCK).then_some(at))
            .collect()
    }
}

const fn cc(number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel: 1,
        number,
        value,
    }
}

const KNOB: &str =
    "tempo = { from = \"knob\", out = [\"60bpm\", \"240bpm\"], default = \"120bpm\" }\nto = \"a\"";

#[test]
fn it_ticks_24_times_per_beat_without_drifting() {
    let mut rig = Rig::new("steady", "tempo = \"120bpm\"\nto = \"a\"");
    // The thread wakes up late, always a little and sometimes more.
    for i in 0u64..10_000 {
        let Some(next) = rig.router.next_deadline() else {
            panic!("the clock has stopped");
        };
        let late = if i % 100 == 0 { 30_000 } else { i % 7 * 100 };
        rig.poll(next + Duration::from_micros(late));
    }
    let ticks = rig.ticks();
    // Late by 30 ms at most: 10 000 ticks later, it is where it must be.
    let expected = (ticks.len() as u128 - 1) * 500_000 / 24;
    let last = *ticks.last().unwrap();
    assert!((expected..=expected + 30_000).contains(&last), "{last}");
}

#[test]
fn only_the_outputs_of_the_clock_receive_it() {
    let mut rig = Rig::new("outputs", "tempo = \"100bpm\"\nto = \"a\"");
    rig.at(60);
    assert_eq!(rig.take("b"), []);
    rig.at(120);
    assert_eq!(rig.take("a"), [(75_000, CLOCK), (100_000, CLOCK)]);
}

/// Two clocks on the same output would mix two tempos.
#[test]
fn the_other_clocks_do_not_reach_these_outputs() {
    let mut rig = Rig::new("others", "tempo = \"100bpm\"\nto = \"a\"");
    rig.at(10);
    rig.sent.clear();
    let position = Message::SongPosition { beats: 4 };
    let transport = [CLOCK, START, CONTINUE, STOP, position];
    for message in &transport {
        rig.receive("keys", message);
    }
    let reset = Message::RealTime(RealTime::Reset);
    rig.receive("keys", &reset);
    let sent = rig.sent.clone();
    let to = |output: &str| {
        let of = sent.iter().filter(|(_, to, _)| to == output);
        of.map(|(.., message)| message.clone()).collect::<Vec<_>>()
    };
    assert_eq!(to("a"), std::slice::from_ref(&reset));
    let mut all = transport.to_vec();
    all.push(reset);
    assert_eq!(to("b"), all);
}

#[test]
fn the_button_starts_and_stops() {
    let mut rig = Rig::new("play", "tempo = \"100bpm\"\nto = \"a\"\nplay = \"button\"");
    rig.at(10).cc(2, 127).at(15).cc(2, 0).cc(2, 0);
    rig.at(30).cc(2, 100).cc(2, 101).at(40).cc(2, 0);
    let sent = rig.take("a").into_iter();
    // The CC of the button also goes through the route.
    let sent: Vec<_> = sent
        .filter(|(_, message)| matches!(message, Message::RealTime(_)))
        .collect();
    assert_eq!(
        sent,
        [(0, CLOCK), (10_000, START), (25_000, CLOCK), (30_000, STOP)]
    );
    // It was stopped: nothing more to say.
    let mut sent = Vec::new();
    rig.router.stop(|_, message| sent.push(message.clone()));
    assert!(!sent.contains(&STOP));
    assert_eq!(rig.router.next_deadline(), None);
}

#[test]
fn a_wired_switch_can_start_it() {
    let mut rig = Rig::new(
        "switch",
        "tempo = \"100bpm\"\nto = \"a\"\nplay = \"switch\"",
    );
    let switch = rig.router.input("switch").unwrap();
    // Closed at startup: it has not been pressed.
    rig.router.init_switch(switch, true);
    rig.at(10);
    let mut sent = Vec::new();
    for (ms, closed) in [
        (10, false),
        (20, true),
        (21, false),
        (22, true),
        (40, false),
    ] {
        rig.at(ms);
        rig.router
            .switch(switch, closed, Duration::from_millis(ms), |_, message| {
                sent.push((ms, message.clone()));
            });
    }
    assert_eq!(sent, [(20, START)]);
}

#[test]
fn a_panic_does_not_stop_the_clock_but_the_end_does() {
    let mut rig = Rig::new("end", "tempo = \"100bpm\"\nto = \"a\"\nplay = \"button\"");
    rig.at(10).cc(2, 127);
    let mut sent = Vec::new();
    rig.router.panic(|_, message| sent.push(message.clone()));
    assert!(!sent.contains(&STOP));
    assert!(rig.router.next_deadline().is_some());
    sent.clear();
    rig.router.stop(|_, message| sent.push(message.clone()));
    assert_eq!(sent[0], STOP);
}

#[test]
fn the_knob_sets_the_tempo() {
    let mut rig = Rig::new("knob", KNOB);
    rig.at(100);
    // 120 bpm: 20.8 ms.
    assert_eq!(rig.ticks(), [0, 20_833, 41_666, 62_499, 83_333]);
    // At its end, 240 bpm: from the next tick.
    rig.cc(1, 127).at(130);
    assert_eq!(rig.ticks(), [104_166, 114_583, 124_999]);
    assert_eq!(rig.router.take_tempo().map(f64::round), Some(240.0));
    assert_eq!(rig.router.take_tempo(), None);
    // In the middle, 60 * 4^(64/127) = 120.7, a whole number.
    rig.cc(1, 64);
    let tempo = rig.router.take_tempo().unwrap();
    assert!((tempo - 121.0).abs() < 1e-6, "{tempo}");
}

#[test]
fn a_knob_at_its_end_gives_exactly_what_is_written() {
    let clock = KNOB.replace("\"240bpm\"", "\"122.5bpm\"");
    let mut rig = Rig::new("exact", &clock);
    rig.cc(1, 127);
    let tempo = rig.router.take_tempo().unwrap();
    assert!((tempo - 122.5).abs() < 1e-3, "{tempo}");
}

#[test]
fn the_noise_of_a_potentiometer_does_not_change_the_tempo() {
    let mut rig = Rig::new("noise", &KNOB.replace("\"knob\"", "\"pot\""));
    let pot = rig.router.input("pot").unwrap();
    rig.router.adc(pot, 512, |_, _| {});
    assert!(rig.router.take_tempo().is_some());
    for raw in [511, 513, 510, 514] {
        rig.router.adc(pot, raw, |_, _| {});
        assert_eq!(rig.router.take_tempo(), None);
    }
}

#[test]
fn an_encoder_starts_from_the_tempo() {
    let mut rig = Rig::new("encoder", &KNOB.replace("\"knob\"", "\"enc\""));
    assert_eq!(rig.router.take_tempo(), None);
    // One click to each side of 120 bpm.
    rig.cc(20, 1);
    let tempo = rig.router.take_tempo().unwrap();
    assert!((120.5..125.0).contains(&tempo), "{tempo}");
    rig.cc(20, 127).cc(20, 127);
    let tempo = rig.router.take_tempo().unwrap();
    assert!((115.0..119.5).contains(&tempo), "{tempo}");
}

#[test]
fn the_clock_of_a_device_is_passed_on_with_its_transport() {
    let mut rig = Rig::new(
        "master",
        "from = \"master\"\ntempo = \"120bpm\"\nto = \"a\"",
    );
    // No tick of our own.
    assert_eq!(rig.router.next_deadline(), None);
    let position = Message::SongPosition { beats: 4 };
    let all = [position, CONTINUE, CLOCK, STOP, START];
    for message in &all {
        rig.receive("master", message);
    }
    rig.receive("keys", &CLOCK);
    let sent = rig.take("a").into_iter().map(|(_, message)| message);
    assert_eq!(sent.collect::<Vec<_>>(), all);

    // It was playing: without its clock, the others stop.
    let master = rig.router.input("master").unwrap();
    for expected in [vec![STOP], vec![]] {
        let mut sent = Vec::new();
        rig.router
            .unplug(master, |_, message| sent.push(message.clone()));
        assert_eq!(sent, expected);
    }
}

/// A route from the same device brings nothing twice.
#[test]
fn a_route_does_not_double_the_clock() {
    let setup = "[clock]\nfrom = \"keys\"\ntempo = \"120bpm\"\nto = \"a\"\n".to_owned() + ROUTE;
    let mut router = Router::new(&load("route", &setup).unwrap());
    let keys = router.input("keys").unwrap();
    let mut sent = Vec::new();
    router.handle(keys, &CLOCK, |to, message| {
        sent.push((to, message.clone()));
    });
    let (a, b) = (router.output("a").unwrap(), router.output("b").unwrap());
    assert_eq!(sent, [(a, CLOCK), (b, CLOCK)]);
}

/// Not thousands of ticks at once.
#[test]
fn it_goes_on_after_a_long_interruption() {
    let mut rig = Rig::new("late", "tempo = \"100bpm\"\nto = \"a\"");
    rig.at(100);
    rig.sent.clear();
    rig.poll(Duration::from_secs(60));
    assert_eq!(rig.ticks(), [60_000_000]);
    assert_eq!(
        rig.router.next_deadline(),
        Some(Duration::from_millis(60_025))
    );
    // Less than a beat: none is lost.
    rig.poll(Duration::from_millis(60_400));
    assert_eq!(rig.ticks().len(), 16);
}

#[test]
fn mistakes() {
    let range = "from 20 to 300 bpm, such as \"120bpm\"";
    let to = "to = \"a\"";
    let control = "`tempo` of `[clock]`";
    for (i, (clock, expected)) in [
        (
            "tempo = \"120bpm\"\nto = \"c\"".to_owned(),
            "3: `[clock]`: unknown output `c`".to_owned(),
        ),
        (
            "tempo = \"120bpm\"\nto = [\"a\", \"a\"]".into(),
            "3: `[clock]`: `to` contains `a` twice".into(),
        ),
        (
            format!("tempo = \"120bpm\"\n{to}\nplay = \"knob\""),
            "4: `[clock]` expects on_off, but `knob` is unipolar: `as` in hardware.toml changes it".into(),
        ),
        (
            format!("tempo = \"120bpm\"\n{to}\nplay = \"button\"\nfrom = \"master\""),
            "4: `[clock]`: `play` cannot be used with `from`: the device that gives the clock also starts and stops it".into(),
        ),
        (
            format!("{KNOB}\nfrom = \"master\""),
            "2: `[clock]`: `tempo` cannot follow a control with `from`: the device gives the tempo".into(),
        ),
        (
            KNOB.replace("\"knob\"", "\"pan\""),
            format!("2: {control} expects unipolar, but `pan` is bipolar: `as` in hardware.toml changes it"),
        ),
        (
            KNOB.replace("\"240bpm\"", "\"400bpm\""),
            format!("2: {control}: `out` must be two tempos from 20 to 300 bpm, such as [\"60bpm\", \"180bpm\"]"),
        ),
        (
            KNOB.replace(", \"240bpm\"", ""),
            format!("2: {control}: `out` must be two tempos from 20 to 300 bpm, such as [\"60bpm\", \"180bpm\"]"),
        ),
        (
            KNOB.replace("\"120bpm\"", "\"1/4\""),
            format!("2: {control}: `default` must be {range}"),
        ),
        (
            KNOB.replace(", default = \"120bpm\"", ""),
            format!("2: {control}: missing key `default`"),
        ),
        (
            KNOB.replace("default", "start = 1, default"),
            format!("2: {control}: unknown key `start`"),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let errors = load(&format!("error_{i}"), &setup(&clock)).unwrap_err();
        assert!(
            errors.len() == 1 && errors[0].ends_with(&format!("setup.toml:{expected}")),
            "{errors:?}, not {expected}"
        );
    }
}

#[test]
fn useless_keys_give_a_warning() {
    let warnings = |name: &str, clock: &str| {
        let config = load(name, &setup(clock)).unwrap();
        let clock = config.warnings.iter().map(ToString::to_string);
        clock.filter(|w| w.contains("clock")).collect::<Vec<_>>()
    };
    let useless = warnings("no_outputs", "tempo = \"120bpm\"\nplay = \"button\"");
    assert_eq!(useless.len(), 2, "{useless:?}");
    assert!(useless[1].ends_with("setup.toml:3: `[clock]`: `play` has no effect without `to`"));
    let useful = warnings("useful", "tempo = \"120bpm\"\nto = \"a\"");
    assert_eq!(useful, Vec::<String>::new());
}
