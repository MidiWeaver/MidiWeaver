//! Nothing is allocated while playing: the allocator can wait for another
//! thread, or for the system.

use std::hint::black_box;
use std::path::Path;

use midiweaver_checks::count;
use midiweaver_core::config::{self, Config};
use midiweaver_core::play::{Player, Sources, large, nodes};
use midiweaver_core::router::Router;

/// Plays `actions` actions, then stops. From the first one, nothing may be
/// allocated.
fn check(name: &str, config: &Config, actions: usize) {
    let mut router = Router::new(config);
    let mut player = Player::new(config, &router);
    let outputs: Vec<_> = config.hardware.outputs.keys().collect();
    let outputs: Vec<_> = outputs
        .iter()
        .filter_map(|name| router.output(name))
        .collect();
    let mut sent = 0;
    let mut send = |_, message: &_| {
        black_box(message);
        sent += 1;
    };
    let start = count();
    for output in &outputs {
        router.connected(*output, &mut send);
    }
    assert_eq!(count(), start, "{name}: when an output is connected");
    for number in 0..actions {
        let Some((now, action)) = player.play() else {
            break;
        };
        let start = count();
        while let Some(deadline) = router.next_deadline().filter(|time| *time <= now) {
            router.poll(deadline, &mut send);
        }
        assert_eq!(count(), start, "{name}: before action {number} at {now:?}");
        action.play(&mut router, now, &mut send);
        assert_eq!(count(), start, "{name}: action {number}, {action:?}");
        router.values(|_, value| {
            black_box(value);
        });
        assert_eq!(count(), start, "{name}: looking after action {number}");
    }
    let start = count();
    router.panic(&mut send);
    router.stop(&mut send);
    assert_eq!(count(), start, "{name}: at the end");
}

#[test]
fn the_counter_counts() {
    let start = count();
    drop(black_box(vec![1, 2, 3]));
    assert_eq!(count(), start + 2);
}

#[test]
fn examples_play_without_allocating() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut played = 0;
    for example in std::fs::read_dir(examples).unwrap() {
        let example = example.unwrap().path();
        if example.is_dir() {
            let name = example.file_name().unwrap().to_string_lossy();
            check(&name, &config::load(&example).unwrap(), 5000);
            played += 1;
        }
    }
    assert!(played > 20);
}

#[test]
fn nodes_play_without_allocating() {
    for node in nodes().unwrap() {
        check(node.name, &node.config, 5000);
    }
}

#[test]
fn many_routes_play_without_allocating() {
    for sources in [Sources::Mixed, Sources::Keyboard] {
        let config = large(10, 50, sources).unwrap();
        check(&format!("{sources:?}"), &config, 2000);
    }
}
