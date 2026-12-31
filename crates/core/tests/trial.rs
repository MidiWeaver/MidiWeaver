//! Playing a patch alone, without any device.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use midiweaver_core::midi::Message;
use midiweaver_core::trial::{Midi, Played, Said, Shown, Trial, View};

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

fn trial(patch: &str) -> Trial {
    let text = fs::read_to_string(examples().join(patch)).unwrap();
    Trial::new(&text, "120bpm").unwrap()
}

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn notes(notes: &[u8]) -> Option<Shown> {
    Some(Shown::Midi(Midi {
        notes: notes.to_vec(),
        last: Vec::new(),
    }))
}

fn unipolar(shown: Option<&Shown>) -> f64 {
    match shown {
        Some(Shown::Unipolar(value)) => *value,
        other => panic!("{other:?}"),
    }
}

fn is_near(value: f64, expected: f64) -> bool {
    (value - expected).abs() < 0.01
}

/// The last message, which is a CC.
fn cc(view: &View, output: &str) -> (u8, i16) {
    let last = view.outputs[output].last[0];
    assert_eq!(last.kind, "cc");
    (last.number.unwrap(), last.value)
}

#[test]
fn every_patch_of_the_examples_can_be_tried() {
    let mut count = 0;
    for example in fs::read_dir(examples()).unwrap() {
        let patches = fs::read_dir(example.unwrap().path().join("patches"));
        for patch in patches.into_iter().flatten() {
            let path = patch.unwrap().path();
            let text = fs::read_to_string(&path).unwrap();
            let mut trial = Trial::new(&text, "120bpm")
                .unwrap_or_else(|errors| panic!("{}: {errors:?}", path.display()));
            trial.advance(ms(100));
            trial.view();
            count += 1;
        }
    }
    assert!(count > 15);
}

#[test]
fn each_point_of_a_flow_shows_its_value() {
    let mut trial = trial("26-moving-filter/patches/moving-filter.toml");
    trial.advance(ms(0));
    // Nothing has moved: the envelope is at rest, and the knob is unknown.
    // The sum does without it.
    let view = trial.view();
    let rest = Some(Shown::Unipolar(0.0));
    assert_eq!(view.flows[1], [None, rest.clone(), rest]);
    assert_eq!(view.flows[3][0], None);
    assert_eq!(view.flows[0], [None]);

    trial.turn("cutoff", 0.5);
    trial.play("keys", 60, Some(100));
    trial.advance(ms(1));
    let view = trial.view();
    assert_eq!(view.flows[1][0], notes(&[60]));
    assert!(is_near(unipolar(view.flows[1][1].as_ref()), 1.0));
    assert!(is_near(unipolar(view.flows[1][2].as_ref()), 0.4));
    // Nothing comes before the wave.
    assert_eq!(view.flows[2][0], None);
    let wave = |view: &View| match view.flows[2][2] {
        Some(Shown::Unipolar(value) | Shown::Bipolar(value)) => value,
        ref other => panic!("{other:?}"),
    };
    assert!(is_near(unipolar(view.flows[3][0].as_ref()), 0.5));
    let sum = unipolar(view.flows[3][1].as_ref());
    assert!(is_near(sum, 0.5 + 0.4 + wave(&view)), "{view:?}");
    let sent = cc(&view, "out");
    assert_eq!(sent.0, 74);
    assert!(is_near(f64::from(sent.1) / 127.0, sum));
    let Some(Shown::Midi(last)) = &view.flows[3][2] else {
        panic!("{view:?}");
    };
    assert_eq!(last.last[0].value, sent.1);

    // It moves by itself.
    trial.advance(ms(400));
    let view = trial.view();
    assert!(is_near(unipolar(view.flows[1][1].as_ref()), 0.0));
    let sum = unipolar(view.flows[3][1].as_ref());
    assert!(is_near(sum, 0.5 + wave(&view)), "{view:?}");
}

#[test]
fn a_note_that_is_over_is_seen_once() {
    let mut trial = trial("03-chord/patches/chord.toml");
    trial.play("keys", 60, Some(100));
    trial.play("keys", 60, None);
    let view = trial.view();
    assert_eq!(view.outputs["out"].notes, [60, 64, 67]);
    assert_eq!(view.flows[0].first(), Some(&notes(&[60])));
    assert_eq!(view.flows[0].last(), Some(&notes(&[60, 64, 67])));
    assert!(trial.view().outputs["out"].notes.is_empty());

    trial.play("keys", 62, Some(100));
    trial.view();
    assert_eq!(trial.view().outputs["out"].notes, [62, 66, 69]);
}

const CONTROLS: &str = r#"
[inputs]
choice = { type = "selector", positions = 5 }
wheel = "bipolar"
switch = "on_off"

[outputs]
out = "midi"

[params]
note = { type = "selector", options = [40, 41, 42], default = 0 }
time = { type = "duration", default = "100ms" }
length = "duration"
channel = "channel"

[[flows]]
from = "choice"
through = [{ node = "map", in = [0, 1, 2, 3, 4], out = [0, 0.25, 0.5, 0.75, 1], as = "unipolar" }, { node = "to_cc", cc = 1, channel = "$channel" }]
to = "out"

[[flows]]
from = "wheel"
through = [{ node = "to_pitchbend", channel = 2 }]
to = "out"

[[flows]]
from = "switch"
through = [{ node = "delay", time = "$time" }, { node = "to_note", note = "$note", channel = 1 }]
to = "out"

[[flows]]
from = "wheel"
through = [{ node = "abs" }, { node = "to_duration", out = ["10ms", "1/4"] }]
to = "$time"
"#;

#[test]
fn a_control_of_each_type_reaches_the_patch() {
    // Not a duration that `to_duration` can give.
    assert!(Trial::new(CONTROLS, "120bpm").is_err());
    let text = CONTROLS.replace("\"1/4\"", "\"1s\"");
    let mut trial = Trial::new(&text, "120bpm").unwrap();
    for position in 0..5 {
        trial.turn("choice", f64::from(position));
        let view = trial.view();
        assert_eq!(view.flows[0][0], Some(Shown::Selector(position)));
        assert!(is_near(
            unipolar(view.flows[0][1].as_ref()),
            f64::from(position) / 4.0
        ));
    }
    trial.turn("wheel", -1.0);
    let view = trial.view();
    assert_eq!(view.flows[1][0], Some(Shown::Bipolar(-1.0)));
    assert_eq!(
        view.outputs["out"].last[0],
        Said {
            kind: "pitchbend",
            channel: 2,
            number: None,
            value: -8192
        }
    );
    assert_eq!(view.flows[3][2], Some(Shown::Duration(1.0)));

    // A flow sets the time: only the other one has a control.
    trial.turn("$time", 0.0);
    trial.turn("wheel", 0.0);
    trial.turn("$note", 2.0);
    trial.turn("switch", 1.0);
    let view = trial.view();
    assert_eq!(view.flows[2][0], Some(Shown::OnOff(true)));
    assert!(view.outputs["out"].notes.is_empty());
    trial.advance(ms(11));
    assert_eq!(trial.view().outputs["out"].notes, [42]);
}

#[test]
fn what_is_recorded_has_its_exact_time() {
    let patch = r#"
[inputs]
keys = "midi"
[outputs]
dry = "midi"
wet = "midi"
[[flows]]
from = "keys"
to = "dry"
[[flows]]
from = "keys"
through = [{ node = "delay", time = "30ms" }]
to = "wet"
"#;
    let on = |at: u64, output: Option<usize>, velocity: u8| {
        let message = Message::NoteOn {
            channel: 1,
            note: 60,
            velocity,
        };
        Played {
            at: ms(at),
            output,
            message,
        }
    };
    let mut trial = Trial::new(patch, "120bpm").unwrap();
    trial.play("keys", 60, Some(100));
    trial.advance(ms(10));
    assert!(trial.take_played().is_empty());
    trial.record();
    trial.play("keys", 60, Some(100));
    assert_eq!(trial.output_name(0), "dry");
    assert_eq!(trial.output_name(1), "wet");
    // Looked at much later than it is played.
    trial.advance(ms(500));
    let played = trial.take_played();
    assert_eq!(played[..2], [on(10, None, 100), on(10, Some(0), 100)]);
    let mut echoes: Vec<_> = played[2..].iter().map(|played| played.at).collect();
    assert!(played[2..].iter().all(|played| played.output == Some(1)));
    echoes.dedup();
    assert_eq!(echoes, [ms(30), ms(40)]);
    assert!(trial.take_played().is_empty());
}

#[test]
fn what_does_not_exist_is_ignored() {
    let mut trial = trial("03-chord/patches/chord.toml");
    trial.play("other", 60, Some(100));
    trial.turn("keys", 1.0);
    trial.turn("$other", 1.0);
    assert!(trial.view().outputs["out"].notes.is_empty());
}

#[test]
fn a_wrong_patch_says_why() {
    let errors = Trial::new("[inputs]\nin = \"note\"\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"in\"\nto = \"out\"\n", "120bpm").err().unwrap();
    assert!(
        errors.iter().any(|error| error.contains("note")),
        "{errors:?}"
    );
}
