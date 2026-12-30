//! Random playing on two keyboards: no note may stay stuck, none may be cut
//! while a key still holds it, and every value stays in range.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Config, Control, Flow, Node};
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
    let flow = |from: &str, through| Flow {
        scene: None,
        from: Some(Control::Input(from.into())),
        positions: None,
        through,
        live: Vec::new(),
        to: "synth".into(),
    };
    let chord = |intervals: &[i8]| Node::Chord {
        intervals: intervals.to_vec(),
    };
    config.setup.flows = vec![
        flow("a", vec![chord(&CHORD_A)]),
        flow("a", vec![]),
        flow("b", vec![Node::SetChannel { channel: 1 }, chord(&CHORD_B)]),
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

/// Plays a message on the synth, checking its values. This synth starts a voice
/// for each note on, 16 at most per note, and stops one for each note off.
fn play(synth: &mut BTreeMap<(u8, u8), u8>, message: &Message) {
    assert!(message.channel().is_some_and(|c| (1..=16).contains(&c)));
    match *message {
        Message::NoteOn {
            channel,
            note,
            velocity,
        } => {
            assert!(note <= 127 && (1..=127).contains(&velocity));
            let voices = synth.entry((channel, note)).or_default();
            *voices = 16.min(*voices + 1);
        }
        Message::NoteOff {
            channel,
            note,
            velocity,
        } => {
            assert!(note <= 127 && velocity <= 127);
            if let Some(voices) = synth.get_mut(&(channel, note)) {
                *voices -= 1;
                if *voices == 0 {
                    synth.remove(&(channel, note));
                }
            }
        }
        Message::ControlChange { number, value, .. } => assert!(number <= 127 && value <= 127),
        _ => panic!("unexpected {message:?}"),
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn the_synth_plays_what_is_held(ops in prop::collection::vec(op(), 0..60)) {
        let mut router = Router::new(&config());
        let mut keys = BTreeSet::new();
        let mut synth = BTreeMap::new();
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
            let playing: BTreeSet<_> = synth.keys().copied().collect();
            prop_assert_eq!(&playing, &expected(&keys), "after {:?}", op);
        }
        prop_assert!(synth.is_empty());
    }
}

/// The potentiometer and the switch of the GPIO example.
#[derive(Clone, Copy, Debug)]
enum Physical {
    Turn(u16),
    Flip(bool),
    Wait(u64),
}

fn physical() -> impl Strategy<Value = Physical> {
    prop_oneof![
        4 => prop_oneof![0..=1023u16, Just(0), Just(1023)].prop_map(Physical::Turn),
        4 => any::<bool>().prop_map(Physical::Flip),
        1 => (0..30u64).prop_map(Physical::Wait),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn the_synth_follows_the_controls(ops in prop::collection::vec(physical(), 0..60)) {
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/02-gpio");
        let mut router = Router::new(&config::load(&example).unwrap());
        let pot = router.input("pot").unwrap();
        let button = router.input("button").unwrap();
        let mut now = Duration::ZERO;
        let (mut raw, mut closed) = (None, false);
        let (mut sent_cc, mut sounding) = (None, false);
        let mut send = |_, message: &Message| match *message {
            Message::ControlChange { value, .. } => {
                assert!(value <= 127);
                sent_cc = Some(value);
            }
            Message::NoteOn { .. } => sounding = true,
            Message::NoteOff { .. } => sounding = false,
            _ => panic!("unexpected {message:?}"),
        };

        for op in ops {
            now += Duration::from_millis(1);
            match op {
                Physical::Turn(position) => {
                    raw = Some(position);
                    router.adc(pot, position, &mut send);
                }
                Physical::Flip(state) => {
                    closed = state;
                    router.switch(button, state, now, &mut send);
                }
                Physical::Wait(millis) => now += Duration::from_millis(millis),
            }
            router.poll(now, &mut send);
        }
        while let Some(deadline) = router.next_deadline() {
            router.poll(deadline, &mut send);
        }

        prop_assert_eq!(sounding, closed);
        // Within the deadband of where the pot is, and exact at both ends.
        if let (Some(raw), Some(value)) = (raw, sent_cc) {
            let target = (f64::from(raw) / 1023.0 * 127.0).round();
            prop_assert!((target - f64::from(value)).abs() <= 1.0, "{raw} sent {value}");
            if raw == 0 || raw == 1023 {
                prop_assert_eq!(f64::from(value), target);
            }
        }
    }
}
