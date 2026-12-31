//! The values of the controls, for those who watch them.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;
use midiweaver_core::value::Value;

const HARDWARE: &str = r#"
[inputs]
desk = { type = "midi", device = "a" }
fader = { type = "cc", source = "desk", channel = 1, cc = 1 }
pan = { type = "cc", source = "desk", channel = 1, cc = 2, as = "bipolar" }
low = { type = "cc", source = "desk", channel = 1, cc = 3, through = [{ node = "range", out = [0, 0.5] }] }
latch = { type = "cc", source = "desk", channel = 1, cc = 4, as = "on_off", toggle = true }
turn = { type = "cc", source = "desk", channel = 1, cc = 5, right = 1, left = 127 }
sound = { type = "cc", source = "desk", channel = 1, cc = 6, as = "selector" }
idle = { type = "cc", source = "desk", channel = 1, cc = 7 }
one = { type = "cc", source = "desk", channel = 1, cc = 8, as = "on_off" }
two = { type = "cc", source = "desk", channel = 1, cc = 9, as = "on_off" }
pot = { type = "adc", chip = "mcp3008", bus = "spi0.0", channel = 0 }
key = { type = "switch", pin = "GPIO17" }
[outputs]
synth = { type = "midi", device = "b" }
"#;

const PATCH: &str = r#"
[inputs]
sound = { type = "selector", positions = 4 }
[outputs]
out = "midi"
[[flows]]
from = "sound"
through = [{ node = "to_program", channel = 1 }]
to = "out"
"#;

const SETUP: &str = r#"
[selectors]
choice = { one = 0, two = 1 }
[[routes]]
use = "sounds"
from = ["sound", "choice"]
to = "synth"
"#;

fn load(name: &str) -> Config {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gauges-{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    let route = |(number, from): (usize, &&str)| {
        let params = format!("params = {{ cc = {}, channel = 1 }}", 20 + number);
        format!("[[routes]]\nuse = \"to_cc\"\nfrom = \"{from}\"\n{params}\nto = \"synth\"\n")
    };
    let controls = ["fader", "low", "latch", "turn", "pot", "key"];
    let routes: String = controls.iter().enumerate().map(route).collect();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("patches/sounds.toml"), PATCH).unwrap();
    fs::write(dir.join("setup.toml"), format!("{SETUP}{routes}")).unwrap();
    config::load(&dir).unwrap_or_else(|errors| panic!("{errors:?}"))
}

/// The values that are known, by name.
fn values(router: &mut Router, config: &Config) -> BTreeMap<String, Value> {
    let names: Vec<String> = config.hardware.inputs.keys().cloned().collect();
    let groups = config.setup.selectors.iter();
    let names: Vec<String> = names
        .into_iter()
        .chain(groups.map(|group| group.name.clone()))
        .collect();
    let mut all = BTreeMap::new();
    router.values(|place, value| {
        if let Some(value) = value {
            all.insert(names[place].clone(), value);
        }
    });
    all
}

fn cc(router: &mut Router, number: u8, value: u8) {
    let desk = router.input("desk").unwrap();
    let message = Message::ControlChange {
        channel: 1,
        number,
        value,
    };
    router.handle(desk, &message, |_, _| {});
}

/// Moves everything but `idle`.
fn play(router: &mut Router) {
    for (number, value) in [
        (1, 127),
        (2, 0),
        (3, 127),
        (4, 127),
        (4, 0),
        (5, 1),
        (5, 1),
        (6, 127),
        (8, 127),
        (9, 127),
        (9, 0),
    ] {
        cc(router, number, value);
    }
    let pot = router.input("pot").unwrap();
    router.adc(pot, 1023, |_, _| {});
    let key = router.input("key").unwrap();
    router.switch(key, true, Duration::from_millis(100), |_, _| {});
}

fn expected() -> BTreeMap<String, Value> {
    [
        ("fader", Value::Number(1.0)),
        ("pan", Value::Bipolar(-1.0)),
        ("low", Value::Number(0.5)),
        ("latch", Value::OnOff(true)),
        ("turn", Value::Number(2.0 / 64.0)),
        ("sound", Value::Position(3)),
        ("one", Value::OnOff(true)),
        ("two", Value::OnOff(false)),
        ("pot", Value::Number(1.0)),
        ("key", Value::OnOff(true)),
        ("choice", Value::Position(1)),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect()
}

#[test]
fn each_control_tells_where_it_is() {
    let config = load("each");
    let mut router = Router::new(&config);
    assert_eq!(values(&mut router, &config), BTreeMap::new());
    play(&mut router);
    let shown = values(&mut router, &config);
    assert_eq!(shown, expected());
    // Looking changes nothing.
    assert_eq!(values(&mut router, &config), shown);
}

#[test]
fn a_reload_keeps_the_values() {
    let config = load("reload");
    let mut router = Router::new(&config);
    play(&mut router);
    let before = values(&mut router, &config);
    let mut next = Router::new(&config);
    router.replace(&mut next, |_, _| {});
    assert_eq!(values(&mut next, &config), before);
}

#[test]
fn an_unplugged_device_tells_nothing() {
    let config = load("unplugged");
    let mut router = Router::new(&config);
    play(&mut router);
    let desk = router.input("desk").unwrap();
    router.unplug(desk, |_, _| {});
    let shown = values(&mut router, &config);
    assert!(
        !shown.contains_key("fader") && shown.contains_key("pot"),
        "{shown:?}"
    );
}

#[test]
fn an_encoder_shows_what_it_moves_in_the_active_scene() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("gauges-scenes");
    fs::create_dir_all(&dir).unwrap();
    let route = |scene: &str, cc: u8| {
        let params = format!("params = {{ cc = {cc}, channel = 1 }}");
        format!(
            "[[scenes.{scene}.routes]]\nuse = \"to_cc\"\nfrom = \"turn\"\n{params}\nto = \"synth\"\n"
        )
    };
    let setup = format!("start = \"a\"\n{}{}", route("a", 1), route("b", 2));
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    let config = config::load(&dir).unwrap();
    let mut router = Router::new(&config);
    cc(&mut router, 5, 2);
    let turn = |router: &mut Router| values(router, &config).get("turn").copied();
    assert_eq!(turn(&mut router), Some(Value::Number(2.0 / 64.0)));
    router.select_scene(1, |_, _| {});
    assert_eq!(turn(&mut router), None);
    cc(&mut router, 5, 1);
    assert_eq!(turn(&mut router), Some(Value::Number(1.0 / 64.0)));
    router.select_scene(0, |_, _| {});
    assert_eq!(turn(&mut router), Some(Value::Number(2.0 / 64.0)));
}
