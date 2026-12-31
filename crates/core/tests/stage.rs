//! The switch that locks the web interface.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;

/// Nothing else uses the switch.
fn load(name: &str, switch: &str, setup: &str) -> Config {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("stage-{name}"));
    fs::create_dir_all(&dir).unwrap();
    let hardware = format!(
        "live = \"stage\"\n[inputs]\nkeys = {{ type = \"midi\", device = \"a\" }}\n\
         stage = {{ type = \"switch\", pin = \"GPIO17\"{switch} }}\n\
         [outputs]\nsynth = {{ type = \"midi\", device = \"b\" }}\n"
    );
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    let route = "[[routes]]\nfrom = \"keys\"\nto = \"synth\"\n";
    fs::write(dir.join("setup.toml"), format!("{setup}{route}")).unwrap();
    config::load(&dir).unwrap()
}

/// Whether it is on at first, then after each change, and after a reload.
fn follow(config: &Config, closed: bool, changes: &[bool]) -> Vec<bool> {
    let mut router = Router::new(config);
    let switch = router.input("stage").unwrap();
    router.init_switch(switch, closed);
    let mut seen = vec![router.is_on_stage()];
    for (closed, time) in changes.iter().zip(1..) {
        router.switch(switch, *closed, Duration::from_secs(time), |_, _| {});
        seen.push(router.is_on_stage());
    }
    let mut next = Router::new(config);
    router.replace(&mut next, |_, _| {});
    seen.push(next.is_on_stage());
    seen
}

#[test]
fn it_is_on_while_it_is_closed() {
    let config = load("plain", "", "");
    assert_eq!(follow(&config, false, &[true]), [false, true, true]);
    assert_eq!(follow(&config, true, &[false]), [true, false, false]);
    assert_eq!(follow(&config, true, &[]), [true, true]);
}

#[test]
fn its_nodes_count() {
    let invert = ", through = [{ node = \"invert\" }]";
    let config = load("invert", invert, "");
    assert_eq!(follow(&config, false, &[true]), [true, false, false]);
}

#[test]
fn a_press_can_lock_until_the_next_one() {
    let config = load("toggle", ", toggle = true", "");
    let presses = [true, false, true, false];
    let seen = [false, true, true, false, false, false];
    assert_eq!(follow(&config, false, &presses), seen);
    assert_eq!(
        follow(&config, false, &presses[..2]),
        [false, true, true, true]
    );
    // What is down at startup has not been pressed.
    assert_eq!(follow(&config, true, &[]), [false, false]);
}

#[test]
fn a_reload_can_begin_to_lock() {
    let config = load("reload", "", "");
    let mut before = config.clone();
    before.hardware.live = None;
    let mut router = Router::new(&before);
    router.init_switch(router.input("stage").unwrap(), true);
    assert!(!router.is_on_stage());
    let mut next = Router::new(&config);
    router.replace(&mut next, |_, _| {});
    assert!(next.is_on_stage());
}

#[test]
fn the_tempo_is_known_with_a_clock() {
    let router = Router::new(&load("no_clock", "", ""));
    assert_eq!((router.tempo(), router.is_on_stage()), (None, false));
    let clock = "[clock]\ntempo = \"96bpm\"\nfrom = \"keys\"\n";
    let mut router = Router::new(&load("clock", "", clock));
    let near = |router: &Router, tempo: f64| (router.tempo().unwrap() - tempo).abs() < 0.1;
    assert!(near(&router, 96.0));
    // A device that plays at 125.
    let keys = router.input("keys").unwrap();
    let tick = Message::parse(&[0xF8]).unwrap();
    for number in 0..100 {
        router.poll(Duration::from_millis(20) * number, |_, _| {});
        router.handle(keys, &tick, |_, _| {});
    }
    assert!(near(&router, 125.0), "{:?}", router.tempo());
}
