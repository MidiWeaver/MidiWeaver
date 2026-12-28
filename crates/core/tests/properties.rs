//! Random playing on two keyboards: no note may stay stuck, none may be cut
//! while a key still holds it, and every value stays in range.

use std::collections::BTreeSet;
use std::path::Path;

use midiweaver_core::config::{self, Config, Node, Route};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;
use proptest::prelude::*;

const INPUTS: [&str; 2] = ["a", "b"];
const CHORD_A: [i8; 3] = [0, 4, 7];
const CHORD_B: [i8; 2] = [0, -3];
/// Few notes, so that chords often share some, with both ends of the range.
const NOTES: [u8; 7] = [0, 1, 60, 64, 67, 124, 127];

/// `a` plays a chord and itself, `b` another chord on channel 1.
fn config() -> Config {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/03-chord");
    let mut config = config::load(&example).unwrap();
    let keyboard = config.hardware.inputs.remove("keyboard").unwrap();
    for name in INPUTS {
        config.hardware.inputs.insert(name.into(), keyboard.clone());
    }
    let route = |from: &str, through| Route {
        from: from.into(),
        through,
        to: "synth".into(),
    };
    let chord = |intervals: &[i8]| Node::Chord {
        intervals: intervals.to_vec(),
    };
    config.patch.routes = vec![
        route("a", vec![chord(&CHORD_A)]),
        route("a", vec![]),
        route("b", vec![Node::SetChannel { channel: 1 }, chord(&CHORD_B)]),
    ];
    config
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Press {
        input: usize,
        channel: u8,
        note: u8,
        velocity: u8,
    },
    Release {
        input: usize,
        channel: u8,
        note: u8,
    },
    Unplug(usize),
    Panic,
}

fn op() -> impl Strategy<Value = Op> {
    let key = (0..2usize, 1..=2u8, proptest::sample::select(&NOTES[..]));
    prop_oneof![
        8 => (key.clone(), 0..=127u8).prop_map(|((input, channel, note), velocity)| Op::Press {
            input, channel, note, velocity,
        }),
        8 => key.prop_map(|(input, channel, note)| Op::Release { input, channel, note }),
        1 => (0..2usize).prop_map(Op::Unplug),
        1 => Just(Op::Panic),
    ]
}

/// What the synth should be playing for the keys held down.
fn expected(keys: &BTreeSet<(usize, u8, u8)>) -> BTreeSet<(u8, u8)> {
    let mut notes = BTreeSet::new();
    for &(input, channel, note) in keys {
        let (channel, intervals) = if input == 0 {
            (channel, &CHORD_A[..])
        } else {
            (1, &CHORD_B[..])
        };
        for &interval in intervals {
            if let Some(shifted) = note.checked_add_signed(interval).filter(|n| *n <= 127) {
                notes.insert((channel, shifted));
            }
        }
    }
    notes
}

/// Plays a message on the synth, checking its values.
fn play(synth: &mut BTreeSet<(u8, u8)>, message: &Message) {
    assert!(message.channel().is_some_and(|c| (1..=16).contains(&c)));
    match *message {
        Message::NoteOn {
            channel,
            note,
            velocity,
        } => {
            assert!(note <= 127 && (1..=127).contains(&velocity));
            synth.insert((channel, note));
        }
        Message::NoteOff {
            channel,
            note,
            velocity,
        } => {
            assert!(note <= 127 && velocity <= 127);
            synth.remove(&(channel, note));
        }
        Message::ControlChange { number, value, .. } => assert!(number <= 127 && value <= 127),
        _ => panic!("unexpected {message:?}"),
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn the_synth_plays_what_is_held(ops in prop::collection::vec(op(), 0..60)) {
        let mut router = Router::new(&config()).unwrap();
        let mut keys = BTreeSet::new();
        let mut synth = BTreeSet::new();
        // Releasing every possible key at the end must silence the synth.
        let releases = (0..2).flat_map(|input| {
            (1..=2).flat_map(move |channel| {
                NOTES.map(|note| Op::Release { input, channel, note })
            })
        });

        for op in ops.into_iter().chain(releases) {
            let send = |_, message: &Message| play(&mut synth, message);
            match op {
                Op::Press { input, channel, note, velocity } => {
                    let port = router.input(INPUTS[input]).unwrap();
                    router.handle(port, &Message::NoteOn { channel, note, velocity }, send);
                    // A velocity of 0 is a release.
                    if velocity == 0 {
                        keys.remove(&(input, channel, note));
                    } else {
                        keys.insert((input, channel, note));
                    }
                }
                Op::Release { input, channel, note } => {
                    let port = router.input(INPUTS[input]).unwrap();
                    router.handle(port, &Message::NoteOff { channel, note, velocity: 0 }, send);
                    keys.remove(&(input, channel, note));
                }
                Op::Unplug(input) => {
                    router.unplug(router.input(INPUTS[input]).unwrap(), send);
                    keys.retain(|key| key.0 != input);
                }
                Op::Panic => {
                    router.panic(send);
                    keys.clear();
                }
            }
            prop_assert_eq!(&synth, &expected(&keys), "after {:?}", op);
        }
        prop_assert!(synth.is_empty());
    }
}
