//! Replays `tests/scenarios/`: the output must match exactly, in order.

use std::fs;
use std::path::Path;

use midiweaver_core::config;
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::Router;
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
    Unplug(String),
    Panic,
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
    if table.contains_key("unplug") {
        let at = time(&mut table);
        assert_eq!(table.remove("unplug"), Some(Value::Boolean(true)));
        let port = text(&mut table, "from");
        assert!(table.is_empty(), "unplug only takes `from`: {table:?}");
        return (at, Action::Unplug(port));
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

fn run(name: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = fs::read_to_string(root.join("tests/scenarios").join(name)).unwrap();
    let scenario: Scenario = toml::from_str(&text).unwrap();
    let mut router = Router::new(&config::load(&root.join(&scenario.config)).unwrap()).unwrap();

    let mut sent = Vec::new();
    for table in scenario.events {
        let (at, action) = input_event(table);
        let send = |to, message: &Message| sent.push((at, to, message.clone()));
        match action {
            Action::Receive(from, message) => {
                let input = router.input(&from).expect("unknown input");
                router.handle(input, &message, send);
            }
            Action::Unplug(from) => {
                let input = router.input(&from).expect("unknown input");
                router.unplug(input, send);
            }
            Action::Panic => router.panic(send),
        }
    }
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

// The other scenarios are added with the nodes they need.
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
