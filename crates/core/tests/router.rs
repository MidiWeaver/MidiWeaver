use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Degrees, MessageType, Node, Outside, Selection};
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::Router;

fn example(name: &str) -> config::Config {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    config::load(&root.join(name)).unwrap()
}

/// What comes out of the pass-through flow once `through` is added to it.
fn through(through: Vec<Node>, message: &Message) -> Option<Message> {
    let mut config = example("00-passthrough");
    config.setup.flows[0].through = through;
    let mut router = Router::new(&config);

    let mut sent = None;
    let input = router.input("keyboard").unwrap();
    router.handle(input, message, |_, message| sent = Some(message.clone()));
    sent
}

fn filter(message: Option<MessageType>, channels: Option<&[u8]>, cc: Option<&[u8]>) -> Node {
    Node::Filter {
        keep: selection(message.as_slice(), channels, cc),
        except: Selection::default(),
    }
}

/// No type stands for a setting that is not given.
fn selection(types: &[MessageType], channels: Option<&[u8]>, cc: Option<&[u8]>) -> Selection {
    Selection {
        types: (!types.is_empty()).then(|| types.to_vec()),
        channels: channels.map(<[u8]>::to_vec),
        cc: cc.map(<[u8]>::to_vec),
    }
}

/// One channel message of each kind, then the two without a channel.
fn samples(channel: u8) -> [Message; 9] {
    let (note, velocity, value) = (60, 64, 10);
    [
        Message::NoteOn {
            channel,
            note,
            velocity,
        },
        Message::NoteOff {
            channel,
            note,
            velocity,
        },
        Message::PolyPressure {
            channel,
            note,
            value,
        },
        Message::ControlChange {
            channel,
            number: 74,
            value,
        },
        Message::ProgramChange { channel, number: 5 },
        Message::ChannelPressure { channel, value },
        Message::PitchBend { channel, value: -1 },
        Message::SysEx(vec![0xF0, 0xF7]),
        Message::RealTime(RealTime::Clock),
    ]
}

/// Positions in `samples` of the messages that pass the filter.
fn kept(node: &Node) -> Vec<usize> {
    samples(2)
        .iter()
        .enumerate()
        .filter(|(_, message)| through(vec![node.clone()], message).is_some())
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn filter_keeps_what_matches_every_parameter() {
    use MessageType::{Aftertouch, Cc, Note, PitchBend, Program};

    assert_eq!(kept(&filter(Some(Note), None, None)), [0, 1]);
    assert_eq!(kept(&filter(Some(Aftertouch), None, None)), [2, 5]);
    assert_eq!(kept(&filter(Some(Cc), None, None)), [3]);
    assert_eq!(kept(&filter(Some(Program), None, None)), [4]);
    assert_eq!(kept(&filter(Some(PitchBend), None, None)), [6]);
    // SysEx and real-time have no channel.
    assert_eq!(
        kept(&filter(None, Some(&[1, 2]), None)),
        [0, 1, 2, 3, 4, 5, 6]
    );
    assert!(kept(&filter(None, Some(&[1]), None)).is_empty());
    assert_eq!(kept(&filter(Some(Cc), Some(&[2]), Some(&[1, 74]))), [3]);
    assert!(kept(&filter(Some(Cc), None, Some(&[1]))).is_empty());
}

#[test]
fn filter_can_drop_only_some_controllers() {
    let except = |message, channels: Option<&[u8]>, numbers: &[u8]| Node::Filter {
        keep: selection(Option::as_slice(&message), channels, None),
        except: selection(&[], None, Some(numbers)),
    };
    // Alone, it lets everything else through, SysEx and real-time included.
    assert_eq!(kept(&except(None, None, &[74])), [0, 1, 2, 4, 5, 6, 7, 8]);
    assert_eq!(kept(&except(None, None, &[1])).len(), 9);
    assert_eq!(kept(&except(None, Some(&[2]), &[74])), [0, 1, 2, 4, 5, 6]);
    assert_eq!(kept(&except(Some(MessageType::Cc), None, &[1])), [3]);
    assert!(kept(&except(Some(MessageType::Cc), None, &[74])).is_empty());
}

#[test]
fn filter_takes_several_types() {
    use MessageType::{Aftertouch, Cc, Clock, Note, PitchBend, SysEx};
    let keep = |types: &[_], channels: Option<&[u8]>, cc: Option<&[u8]>| {
        kept(&Node::Filter {
            keep: selection(types, channels, cc),
            except: Selection::default(),
        })
    };
    let except = |types: &[_], channels: Option<&[u8]>, cc: Option<&[u8]>| {
        kept(&Node::Filter {
            keep: Selection::default(),
            except: selection(types, channels, cc),
        })
    };
    assert_eq!(keep(&[Note, Aftertouch], None, None), [0, 1, 2, 5]);
    assert_eq!(keep(&[SysEx], None, None), [7]);
    assert_eq!(keep(&[Clock], None, None), [8]);
    // The controllers and channels do not concern the other messages.
    assert_eq!(keep(&[Note, Cc], None, Some(&[64])), [0, 1]);
    assert_eq!(keep(&[Note, Cc], None, Some(&[74])), [0, 1, 3]);
    assert_eq!(keep(&[Note, Clock], Some(&[2]), None), [0, 1, 8]);
    assert_eq!(keep(&[Note, Clock], Some(&[1]), None), [8]);

    assert_eq!(except(&[PitchBend], None, None), [0, 1, 2, 3, 4, 5, 7, 8]);
    assert_eq!(except(&[Clock, SysEx], None, None), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(except(&[], Some(&[2]), None), [7, 8]);
    assert_eq!(except(&[], Some(&[1]), None).len(), 9);
    // Any of them is enough to drop a message.
    assert_eq!(except(&[Note], Some(&[1]), Some(&[74])), [2, 4, 5, 6, 7, 8]);

    let both = Node::Filter {
        keep: selection(&[Note, Cc, Clock], None, None),
        except: selection(&[], Some(&[10]), Some(&[74])),
    };
    assert_eq!(kept(&both), [0, 1, 8]);
}

#[test]
fn a_filter_knows_what_belongs_to_the_clock() {
    let pass = |types: &[_], message: &Message| {
        let except = Node::Filter {
            keep: Selection::default(),
            except: selection(types, None, None),
        };
        let keep = Node::Filter {
            keep: selection(types, None, None),
            except: Selection::default(),
        };
        let kept = through(vec![keep], message).is_some();
        // One is the contrary of the other.
        assert_ne!(kept, through(vec![except], message).is_some());
        kept
    };
    for time in [
        RealTime::Clock,
        RealTime::Start,
        RealTime::Continue,
        RealTime::Stop,
    ] {
        assert!(pass(&[MessageType::Clock], &Message::RealTime(time)));
    }
    assert!(pass(
        &[MessageType::Clock],
        &Message::SongPosition { beats: 3 }
    ));
    for other in [
        Message::RealTime(RealTime::Reset),
        Message::SongSelect { song: 1 },
        Message::TimeCode { data: 1 },
        Message::TuneRequest,
    ] {
        assert!(!pass(&[MessageType::Clock, MessageType::SysEx], &other));
    }
}

#[test]
fn set_channel_changes_channel_messages_only() {
    for (before, after) in samples(2).iter().zip(samples(16)) {
        let sent = through(vec![Node::SetChannel { channel: 16 }], before);
        assert_eq!(sent, Some(after));
    }
}

#[test]
fn transpose_moves_everything_that_names_a_note() {
    let transpose = |semitones| vec![Node::Transpose { semitones }];
    let note_on = |note| Message::NoteOn {
        channel: 2,
        note,
        velocity: 90,
    };
    let note_off = |note| Message::NoteOff {
        channel: 2,
        note,
        velocity: 5,
    };
    let pressure = |note| Message::PolyPressure {
        channel: 2,
        note,
        value: 70,
    };
    for message in [&note_on as &dyn Fn(u8) -> Message, &note_off, &pressure] {
        for (note, semitones, expected) in [
            (60, -12, Some(48)),
            (60, 0, Some(60)),
            (0, 127, Some(127)),
            (127, -127, Some(0)),
            // Dropped rather than moved to another octave.
            (11, -12, None),
            (116, 12, None),
        ] {
            assert_eq!(
                through(transpose(semitones), &message(note)),
                expected.map(message)
            );
        }
    }
    for message in samples(1) {
        if !matches!(
            message,
            Message::NoteOn { .. } | Message::NoteOff { .. } | Message::PolyPressure { .. }
        ) {
            assert_eq!(through(transpose(5), &message), Some(message));
        }
    }
}

#[test]
fn split_keeps_the_keys_of_a_zone() {
    let split = |first, below| vec![Node::Split { first, below }];
    let messages = |note| {
        [
            Message::NoteOn {
                channel: 2,
                note,
                velocity: 90,
            },
            Message::NoteOff {
                channel: 2,
                note,
                velocity: 5,
            },
            Message::PolyPressure {
                channel: 2,
                note,
                value: 70,
            },
        ]
    };
    for (first, below) in [(0, 60), (60, 128), (48, 72)] {
        for note in 0..=127 {
            for message in messages(note) {
                let kept = (first..below).contains(&note);
                assert_eq!(
                    through(split(first, below), &message),
                    kept.then_some(message)
                );
            }
        }
    }
    for message in samples(1) {
        if !matches!(
            message,
            Message::NoteOn { .. } | Message::NoteOff { .. } | Message::PolyPressure { .. }
        ) {
            assert_eq!(through(split(127, 128), &message), Some(message));
        }
    }
}

#[test]
fn velocity_changes_how_hard_notes_are_played() {
    let play = |points: &[f64], out: &[f64], velocity| {
        let node = Node::Velocity {
            points: points.to_vec(),
            out: out.to_vec(),
        };
        let note = |velocity| Message::NoteOn {
            channel: 2,
            note: 60,
            velocity,
        };
        match through(vec![node], &note(velocity)) {
            Some(Message::NoteOn {
                channel: 2,
                note: 60,
                velocity,
            }) => velocity,
            other => panic!("{other:?}"),
        }
    };
    for velocity in 1..=127 {
        assert_eq!(play(&[0.0, 1.0], &[0.0, 1.0], velocity), velocity);
        assert_eq!(play(&[0.0, 1.0], &[0.8, 0.8], velocity), 102);
        // Never 0, which would mean note off, and never beyond 127.
        assert_eq!(play(&[0.0, 1.0], &[-1.0, 0.0], velocity), 1);
        assert_eq!(play(&[0.0, 1.0], &[1.0, 2.0], velocity), 127);
    }
    assert_eq!(play(&[0.0, 1.0], &[0.3, 1.0], 1), 39);
    assert_eq!(play(&[0.0, 1.0], &[0.3, 1.0], 127), 127);
    assert_eq!(play(&[0.0, 1.0], &[1.0, 0.0], 127), 1);
    assert_eq!(play(&[0.0, 0.5, 1.0], &[0.0, 0.8, 1.0], 32), 51);

    let half = Node::Velocity {
        points: vec![0.0, 1.0],
        out: vec![0.0, 0.5],
    };
    for message in samples(1) {
        if !matches!(message, Message::NoteOn { .. }) {
            assert_eq!(through(vec![half.clone()], &message), Some(message));
        }
    }
}

#[test]
fn scale_keeps_notes_in_the_scale() {
    let scale = |root, intervals: &[i8], outside| {
        vec![Node::Scale {
            root,
            degrees: Degrees::new(intervals),
            outside,
        }]
    };
    let messages = |note| {
        [
            Message::NoteOn {
                channel: 2,
                note,
                velocity: 90,
            },
            Message::NoteOff {
                channel: 2,
                note,
                velocity: 5,
            },
            Message::PolyPressure {
                channel: 2,
                note,
                value: 70,
            },
        ]
    };
    let major = [0, 2, 4, 5, 7, 9, 11];
    let pentatonic = [0, 3, 5, 7, 10];
    for (root, intervals, note, moved) in [
        // C major: a sharp is as near to both sides, and goes down.
        (60, &major[..], 60, 60),
        (60, &major, 61, 60),
        (60, &major, 66, 65),
        (60, &major, 71, 71),
        // Only the name of the root counts.
        (0, &major, 61, 60),
        (120, &major, 61, 60),
        // D major
        (62, &major, 60, 59),
        (62, &major, 61, 61),
        // A minor pentatonic: B is nearer to C than to A.
        (69, &pentatonic, 71, 72),
        (69, &pentatonic, 70, 69),
        // No note below or above: the other side.
        (1, &[0], 0, 1),
        (0, &[0], 127, 120),
        (0, &[11], 5, 11),
        // Any octave of an interval is the same.
        (60, &[-1, 14], 62, 62),
        (60, &[-1, 14], 59, 59),
    ] {
        for (message, moved) in messages(note).into_iter().zip(messages(moved)) {
            let dropped = (message == moved).then(|| message.clone());
            assert_eq!(
                through(scale(root, intervals, Outside::Move), &message),
                Some(moved),
                "{root} {intervals:?} {note}"
            );
            assert_eq!(
                through(scale(root, intervals, Outside::Drop), &message),
                dropped
            );
        }
    }
    for message in samples(1) {
        if !matches!(
            message,
            Message::NoteOn { .. } | Message::NoteOff { .. } | Message::PolyPressure { .. }
        ) {
            let kept = through(scale(60, &[1], Outside::Drop), &message);
            assert_eq!(kept, Some(message));
        }
    }
}

#[test]
fn nodes_apply_in_order() {
    let nodes = |channel| {
        vec![
            Node::SetChannel { channel: 5 },
            filter(None, Some(&[channel]), None),
        ]
    };
    let [note_on, ..] = samples(2);
    assert!(through(nodes(5), &note_on).is_some());
    assert!(through(nodes(2), &note_on).is_none());
}

#[test]
fn to_note_converts_the_velocity() {
    for (velocity, expected) in [(0.0, 1), (0.001, 1), (0.5, 64), (1.0, 127)] {
        let mut config = example("02-gpio");
        for flow in &mut config.setup.flows {
            for node in &mut flow.through {
                if let Node::ToNote { velocity: v, .. } = node {
                    *v = velocity;
                }
            }
        }
        let mut router = Router::new(&config);
        let button = router.input("button").unwrap();
        let mut sent = Vec::new();
        router.switch(button, true, Duration::ZERO, |_, message| {
            sent.push(message.clone());
        });
        let note_on = Message::NoteOn {
            channel: 10,
            note: 36,
            velocity: expected,
        };
        assert_eq!(sent, [note_on], "{velocity}");
    }
}

/// Two flows between the same devices would double the speed of a clock.
#[test]
fn each_flow_sends_its_copy_except_without_a_channel() {
    let mut config = example("00-passthrough");
    let output = config.hardware.outputs.values().next().unwrap().clone();
    config.hardware.outputs.insert("other".into(), output);
    let flow = config.setup.flows[0].clone();
    let to_other = config::Flow {
        to: "other".into(),
        ..flow.clone()
    };
    config.setup.flows = vec![flow.clone(), to_other, flow.clone(), flow.clone()];
    let mut router = Router::new(&config);
    let Some(config::Control::Input(from)) = &flow.from else {
        panic!("{flow:?}");
    };
    let input = router.input(from).unwrap();
    let other = router.output("other").unwrap();
    let mut play = |message: &Message| {
        let mut sent = [0, 0];
        router.handle(input, message, |to, received| {
            assert_eq!(received, message);
            sent[usize::from(to == other)] += 1;
        });
        sent
    };

    for message in [
        Message::RealTime(RealTime::Clock),
        Message::RealTime(RealTime::Clock),
        Message::RealTime(RealTime::Start),
        Message::SysEx(vec![0xf0, 1, 0xf7]),
    ] {
        assert_eq!(play(&message), [1, 1], "{message:?}");
    }
    // The other messages may be different in each flow.
    let cc = Message::ControlChange {
        channel: 1,
        number: 1,
        value: 1,
    };
    assert_eq!(play(&cc), [3, 1]);
}
