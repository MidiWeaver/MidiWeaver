//! Replays `tests/scenarios/`: the output must match exactly, in order.

use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config;
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::{PortId, Router};
use serde::Deserialize;
use toml::{Table, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scenario {
    config: String,
    events: Vec<Table>,
    expect: Vec<Table>,
}

/// A time in milliseconds, a port name and a message.
type Sent = (u64, String, Message);

enum Action {
    Receive(String, Message),
    Adc(String, u16),
    Switch(String, bool),
    Turn(String, i16),
    Unplug(String),
    Connect(String),
    Panic,
    Stop,
}

fn time(table: &mut Table) -> u64 {
    let at = text(table, "at");
    let at = at.strip_suffix("ms").expect("times end with `ms`");
    at.parse().expect("times are whole milliseconds")
}

fn text(table: &mut Table, key: &str) -> String {
    match table.remove(key) {
        Some(Value::String(text)) => text,
        other => panic!("`{key}` must be a string, not {other:?}"),
    }
}

fn input_event(mut table: Table) -> (u64, Action) {
    if table.contains_key("panic") {
        let at = time(&mut table);
        assert_eq!(table.remove("panic"), Some(Value::Boolean(true)));
        assert!(table.is_empty(), "panic takes nothing else: {table:?}");
        return (at, Action::Panic);
    }
    if table.contains_key("stop") {
        let at = time(&mut table);
        assert_eq!(table.remove("stop"), Some(Value::Boolean(true)));
        assert!(table.is_empty(), "stop takes nothing else: {table:?}");
        return (at, Action::Stop);
    }
    if table.contains_key("unplug") {
        let at = time(&mut table);
        assert_eq!(table.remove("unplug"), Some(Value::Boolean(true)));
        let port = text(&mut table, "from");
        assert!(table.is_empty(), "unplug only takes `from`: {table:?}");
        return (at, Action::Unplug(port));
    }
    if table.contains_key("connect") {
        let at = time(&mut table);
        assert_eq!(table.remove("connect"), Some(Value::Boolean(true)));
        let port = text(&mut table, "to");
        assert!(table.is_empty(), "connect only takes `to`: {table:?}");
        return (at, Action::Connect(port));
    }
    if let Some(value) = table.remove("adc") {
        let raw = value.as_integer().and_then(|n| u16::try_from(n).ok());
        let raw = raw.filter(|n| *n <= 1023).expect("adc is 0 to 1023");
        let at = time(&mut table);
        return (at, Action::Adc(text(&mut table, "from"), raw));
    }
    if let Some(value) = table.remove("switch") {
        let closed = match value.as_integer() {
            Some(0) => false,
            Some(1) => true,
            _ => panic!("switch is 0 or 1"),
        };
        let at = time(&mut table);
        return (at, Action::Switch(text(&mut table, "from"), closed));
    }
    if let Some(value) = table.remove("turn") {
        let clicks = value.as_integer().and_then(|n| i16::try_from(n).ok());
        let at = time(&mut table);
        let clicks = clicks.expect("turn is a number of clicks");
        return (at, Action::Turn(text(&mut table, "from"), clicks));
    }
    let (at, port, message) = event(table, "from");
    (at, Action::Receive(port, message))
}

fn event(mut table: Table, port_key: &str) -> Sent {
    let at = time(&mut table);
    let port = text(&mut table, port_key);
    assert_eq!(table.len(), 1, "one message per event: {table:?}");
    let (key, value) = table.into_iter().next().unwrap();
    (at, port, message(&key, &value))
}

fn message(key: &str, value: &Value) -> Message {
    if key == "realtime" {
        return Message::RealTime(match value.as_str() {
            Some("clock") => RealTime::Clock,
            Some("start") => RealTime::Start,
            Some("continue") => RealTime::Continue,
            Some("stop") => RealTime::Stop,
            _ => panic!("unknown real-time message {value:?}"),
        });
    }
    let numbers: Vec<i64> = value
        .as_array()
        .expect("a message is a list")
        .iter()
        .map(|n| n.as_integer().expect("a list of integers"))
        .collect();
    let byte = |n: i64, max: i64| {
        assert!((0..=max).contains(&n), "{key}: {n} is out of range");
        u8::try_from(n).unwrap()
    };
    let data = |n| byte(n, 127);
    let channel = |n| {
        assert!(n >= 1, "{key}: channels start at 1");
        byte(n, 16)
    };
    match (key, numbers.as_slice()) {
        ("note_on", &[c, note, velocity]) => Message::NoteOn {
            channel: channel(c),
            note: data(note),
            velocity: data(velocity),
        },
        ("note_off", &[c, note, velocity]) => Message::NoteOff {
            channel: channel(c),
            note: data(note),
            velocity: data(velocity),
        },
        ("poly_pressure", &[c, note, value]) => Message::PolyPressure {
            channel: channel(c),
            note: data(note),
            value: data(value),
        },
        ("cc", &[c, number, value]) => Message::ControlChange {
            channel: channel(c),
            number: data(number),
            value: data(value),
        },
        ("program", &[c, number]) => Message::ProgramChange {
            channel: channel(c),
            number: data(number),
        },
        ("channel_pressure", &[c, value]) => Message::ChannelPressure {
            channel: channel(c),
            value: data(value),
        },
        ("pitch_bend", &[c, value]) => {
            assert!((-8192..=8191).contains(&value), "pitch_bend out of range");
            Message::PitchBend {
                channel: channel(c),
                value: i16::try_from(value).unwrap(),
            }
        }
        ("sysex", bytes) => Message::SysEx(bytes.iter().map(|&n| byte(n, 255)).collect()),
        _ => panic!("unknown message `{key}` = {value:?}"),
    }
}

/// The simulated clock: stops at every deadline up to `end`.
fn poll_until(router: &mut Router, end: Duration, sent: &mut Vec<(u64, PortId, Message)>) {
    while let Some(now) = router.next_deadline().filter(|deadline| *deadline <= end) {
        let at = u64::try_from(now.as_millis()).unwrap();
        router.poll(now, |to, message| sent.push((at, to, message.clone())));
    }
}

fn run(name: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = fs::read_to_string(root.join("tests/scenarios").join(name)).unwrap();
    let scenario: Scenario = toml::from_str(&text).unwrap();
    let mut router = Router::new(&config::load(&root.join(&scenario.config)).unwrap());

    let mut sent = Vec::new();
    for table in scenario.events {
        let (at, action) = input_event(table);
        let now = Duration::from_millis(at);
        poll_until(&mut router, now, &mut sent);
        router.poll(now, |_, message| unreachable!("{message:?} is late"));
        let send = |to, message: &Message| sent.push((at, to, message.clone()));
        let port = |name: &str| router.input(name).expect("unknown input");
        match action {
            Action::Receive(from, message) => router.handle(port(&from), &message, send),
            Action::Adc(from, raw) => router.adc(port(&from), raw, send),
            Action::Switch(from, closed) => router.switch(port(&from), closed, now, send),
            Action::Turn(from, clicks) => router.turn(port(&from), clicks, send),
            Action::Unplug(from) => router.unplug(port(&from), send),
            Action::Connect(to) => {
                router.connected(router.output(&to).expect("unknown output"), send);
            }
            Action::Panic => router.panic(send),
            // A clock or an `lfo` never ends by itself.
            Action::Stop => router.stop(send),
        }
    }
    poll_until(&mut router, Duration::MAX, &mut sent);
    let sent: Vec<Sent> = sent
        .into_iter()
        .map(|(at, to, message)| (at, router.output_name(to).to_owned(), message))
        .collect();
    let expected: Vec<Sent> = scenario
        .expect
        .into_iter()
        .map(|table| event(table, "to"))
        .collect();
    assert_eq!(sent, expected, "{name}");
}

#[test]
fn passthrough() {
    run("passthrough.toml");
}

#[test]
fn merge() {
    run("merge.toml");
}

#[test]
fn chord_shared_notes() {
    run("chord_shared_notes.toml");
}

#[test]
fn panic() {
    run("panic.toml");
}

#[test]
fn unplug() {
    run("unplug.toml");
}

#[test]
fn gpio() {
    run("gpio.toml");
}

#[test]
fn debounce() {
    run("debounce.toml");
}

#[test]
fn deadband() {
    run("deadband.toml");
}

#[test]
fn controls() {
    run("controls.toml");
}

#[test]
fn live() {
    run("live.toml");
}

#[test]
fn scenes() {
    run("scenes.toml");
}

#[test]
fn settings() {
    run("settings.toml");
}

#[test]
fn sounds() {
    run("sounds.toml");
}

#[test]
fn pedals() {
    run("pedals.toml");
}

#[test]
fn pickup() {
    run("pickup.toml");
}

#[test]
fn encoders() {
    run("encoders.toml");
}

#[test]
fn wired_encoder() {
    run("wired_encoder.toml");
}

#[test]
fn dynamics() {
    run("dynamics.toml");
}

#[test]
fn echo() {
    run("echo.toml");
}

#[test]
fn synced_echo() {
    run("synced_echo.toml");
}

#[test]
fn clock() {
    run("clock.toml");
}

#[test]
fn arpeggiator() {
    run("arpeggiator.toml");
}

#[test]
fn hold() {
    run("hold.toml");
}

#[test]
fn rhythms() {
    run("rhythms.toml");
}

#[test]
fn envelope() {
    run("envelope.toml");
}

#[test]
fn fading_arpeggio() {
    run("fading_arpeggio.toml");
}

#[test]
fn lfo() {
    run("lfo.toml");
}

#[test]
fn vibrato() {
    run("vibrato.toml");
}

#[test]
fn moving_filter() {
    run("moving_filter.toml");
}

#[test]
fn shared_arpeggio() {
    run("shared_arpeggio.toml");
}
