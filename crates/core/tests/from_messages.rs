//! The `from_` nodes, which make a value from a message.

use std::fs;
use std::path::Path;
use std::time::Duration;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;
use proptest::prelude::*;

const HARDWARE: &str = r#"
[inputs]
keys = { type = "midi", device = "a" }
desk = { type = "midi", device = "b" }
knob = { type = "cc", source = "desk", channel = 1, cc = 20 }
choice = { type = "cc", source = "desk", channel = 1, cc = 21, as = "selector" }
go = { type = "cc", source = "desk", channel = 1, cc = 22, as = "on_off" }
[outputs]
synth = { type = "midi", device = "c" }
"#;
const SETUP: &str = r#"
[[routes]]
use = "test"
inputs = { keys = "keys", knob = "knob", go = "go" }
to = "synth"
"#;
const PORTS: &str = r#"
[inputs]
keys = "midi"
knob = { type = "unipolar", optional = true }
go = { type = "on_off", optional = true }
[outputs]
out = "midi"
"#;
const TO_CC: &str = r#"{ node = "to_cc", cc = 74, channel = 1 }"#;
const TO_NOTE: &str = r#"{ node = "to_note", note = 36, channel = 10, velocity = 1 }"#;
const HARD: &str = r#"{ node = "zones", at = [0.5], out = [false, true] }"#;

fn flow(from: &str, through: &[&str], to: &str) -> String {
    let through = through.join(", ");
    format!("[[flows]]\nfrom = \"{from}\"\nthrough = [{through}]\nto = \"{to}\"\n")
}

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("from_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), HARDWARE).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), format!("{PORTS}{patch}")).unwrap();
    config::load(&dir).map_err(|errors| errors.into_iter().map(|error| error.reason).collect())
}

struct Rig {
    router: Router,
    ms: u64,
}

impl Rig {
    fn new(name: &str, patch: &str) -> Self {
        Self::with_setup(name, SETUP, patch)
    }

    fn with_setup(name: &str, setup: &str, patch: &str) -> Self {
        let router = Router::new(&load(name, setup, patch).unwrap());
        Self { router, ms: 0 }
    }

    /// What a message of a device sends.
    fn give(&mut self, device: &str, message: &Message) -> Vec<Message> {
        let input = self.router.input(device).unwrap();
        let mut sent = Vec::new();
        self.router
            .handle(input, message, |_, message| sent.push(message.clone()));
        sent
    }

    fn keys(&mut self, message: &Message) -> Vec<Message> {
        self.give("keys", message)
    }

    fn knob(&mut self, value: u8) -> Vec<Message> {
        self.give("desk", &cc(1, 20, value))
    }

    fn wait(&mut self, ms: u64) -> Vec<Message> {
        self.ms += ms;
        let mut sent = Vec::new();
        let now = Duration::from_millis(self.ms);
        self.router
            .poll(now, |_, message| sent.push(message.clone()));
        sent
    }
}

const fn cc(channel: u8, number: u8, value: u8) -> Message {
    Message::ControlChange {
        channel,
        number,
        value,
    }
}

const fn on(note: u8, velocity: u8) -> Message {
    Message::NoteOn {
        channel: 1,
        note,
        velocity,
    }
}

const fn off(note: u8) -> Message {
    Message::NoteOff {
        channel: 1,
        note,
        velocity: 0,
    }
}

const fn bend(channel: u8, value: i16) -> Message {
    Message::PitchBend { channel, value }
}

const fn pressure(channel: u8, value: u8) -> Message {
    Message::ChannelPressure { channel, value }
}

/// What `to_cc` and `to_note` make.
const fn result(value: u8) -> Message {
    cc(1, 74, value)
}

const DRUM_ON: Message = Message::NoteOn {
    channel: 10,
    note: 36,
    velocity: 127,
};
const DRUM_OFF: Message = Message::NoteOff {
    channel: 10,
    note: 36,
    velocity: 0,
};

#[test]
fn each_message_gives_its_value() {
    let key = Message::PolyPressure {
        channel: 1,
        note: 60,
        value: 9,
    };
    let note = on(60, 100);
    for (i, (node, message, expected)) in [
        ("from_velocity\"", &note, Some(100)),
        ("from_note\"", &note, Some(60)),
        ("from_cc\", cc = 1", &cc(1, 1, 33), Some(33)),
        ("from_cc\", cc = 1", &cc(9, 1, 33), Some(33)),
        ("from_cc\", cc = 1, channel = 9", &cc(9, 1, 33), Some(33)),
        ("from_cc\", cc = 1, channel = 9", &cc(1, 1, 33), None),
        ("from_cc\", cc = 1", &cc(1, 2, 33), None),
        ("from_cc\", cc = 1", &note, None),
        ("from_pitchbend\"", &bend(3, -8192), Some(0)),
        ("from_pitchbend\"", &bend(3, 0), Some(64)),
        ("from_pitchbend\"", &bend(3, 8191), Some(127)),
        ("from_pitchbend\", channel = 2", &bend(3, 99), None),
        ("from_aftertouch\"", &pressure(3, 50), Some(50)),
        ("from_aftertouch\", channel = 2", &pressure(3, 50), None),
        // Each key has its own: there is no single value.
        ("from_aftertouch\"", &key, None),
        ("from_velocity\"", &key, None),
        ("from_note\"", &cc(1, 1, 33), None),
    ]
    .into_iter()
    .enumerate()
    {
        let node = format!("{{ node = \"{node} }}");
        let patch = flow("keys", &[&node, TO_CC], "out");
        let mut rig = Rig::new(&format!("value_{i}"), &patch);
        // What the node does not read goes on unchanged.
        let expected = expected.map_or_else(|| message.clone(), result);
        assert_eq!(rig.keys(message), [expected], "{node}: {message:?}");
    }
}

#[test]
fn a_note_off_gives_nothing() {
    for (name, node) in [("velocity", "from_velocity"), ("note", "from_note")] {
        let node = format!("{{ node = \"{node}\" }}");
        let mut rig = Rig::new(
            &format!("off_{name}"),
            &flow("keys", &[&node, TO_CC], "out"),
        );
        assert_eq!(rig.keys(&on(60, 60)), [result(60)]);
        assert_eq!(rig.keys(&off(60)), []);
        // The same value again: each note counts.
        assert_eq!(rig.keys(&on(60, 60)), [result(60)]);
        // This is a note off too.
        assert_eq!(rig.keys(&on(60, 0)), []);
    }
}

#[test]
fn one_flow_can_read_several_messages() {
    let patch = flow(
        "keys",
        &[
            r#"{ node = "from_cc", cc = 1 }"#,
            r#"{ node = "from_aftertouch" }"#,
            r#"{ node = "range", out = [1, 0] }"#,
            TO_CC,
        ],
        "out",
    );
    let mut rig = Rig::new("several", &patch);
    assert_eq!(rig.keys(&cc(1, 1, 0)), [result(127)]);
    assert_eq!(rig.keys(&pressure(1, 127)), [result(0)]);
    assert_eq!(rig.keys(&on(60, 1)), [on(60, 1)]);
}

#[test]
fn a_pitch_bend_is_finer_than_a_cc() {
    let patch = flow("keys", &[r#"{ node = "from_pitchbend" }"#, TO_CC], "out");
    let mut rig = Rig::new("fine", &patch);
    assert_eq!(rig.keys(&bend(1, 1000)), [result(72)]);
    assert_eq!(rig.keys(&bend(1, 1001)), []);
    assert_eq!(rig.keys(&bend(1, 0)), [result(64)]);
}

#[test]
fn a_value_goes_to_a_parameter() {
    let patch = [
        "[params]\nforce = { type = \"unipolar\", default = 1 }\n".to_owned(),
        // The messages that are left go nowhere.
        flow("keys", &[r#"{ node = "from_cc", cc = 1 }"#], "$force"),
        flow(
            "keys",
            &[r#"{ node = "velocity", out = [0, "$force"] }"#],
            "out",
        ),
    ];
    let mut rig = Rig::new("param", &patch.concat());
    assert_eq!(rig.keys(&on(60, 127)), [on(60, 127)]);
    assert_eq!(rig.keys(&off(60)), [off(60)]);
    assert_eq!(rig.keys(&cc(1, 1, 64)), [cc(1, 1, 64)]);
    assert_eq!(rig.keys(&on(60, 127)), [on(60, 64)]);
}

#[test]
fn a_note_sets_a_parameter_before_it_is_played() {
    let patch = [
        "[params]\ncutoff = { type = \"unipolar\", default = 1 }\n".to_owned(),
        flow("keys", &[r#"{ node = "from_note" }"#], "$cutoff"),
        flow(
            "keys",
            &[r#"{ node = "velocity", out = ["$cutoff", "$cutoff"] }"#],
            "out",
        ),
    ];
    let mut rig = Rig::new("before", &patch.concat());
    assert_eq!(rig.keys(&on(40, 127)), [on(40, 40)]);
    assert_eq!(rig.keys(&on(80, 127)), [on(80, 80)]);
}

#[test]
fn a_value_is_combined_with_a_knob() {
    let patch = flow(
        "keys",
        &[
            r#"{ node = "from_cc", cc = 1 }"#,
            r#"{ node = "mul", with = "knob" }"#,
            TO_CC,
        ],
        "out",
    );
    let mut rig = Rig::new("combined", &patch);
    // Only one of them is known.
    assert_eq!(rig.keys(&cc(1, 1, 100)), [result(100)]);
    assert_eq!(rig.knob(0), [result(0)]);
    assert_eq!(rig.knob(127), [result(100)]);
    // The same result is not sent again, but the same note is.
    assert_eq!(rig.keys(&cc(1, 1, 100)), []);
    for _ in 0..2 {
        assert_eq!(rig.keys(&on(60, 99)), [on(60, 99)]);
        assert_eq!(rig.keys(&off(60)), [off(60)]);
    }
    // The clock has no channel, and comes back again and again.
    let tick = Message::RealTime(midiweaver_core::midi::RealTime::Clock);
    for _ in 0..3 {
        assert_eq!(rig.keys(&tick).len(), 1);
    }
    assert_eq!(rig.keys(&cc(1, 1, 50)), [result(50)]);
}

#[test]
fn a_control_of_the_same_device_still_goes_through() {
    let patch = flow(
        "keys",
        &[
            r#"{ node = "from_cc", cc = 1 }"#,
            r#"{ node = "sum", with = "knob" }"#,
            TO_CC,
        ],
        "out",
    );
    let setup = SETUP.replace("keys = \"keys\"", "keys = \"desk\"");
    let mut rig = Rig::with_setup("same_device", &setup, &patch);
    assert_eq!(rig.knob(10), [result(10), cc(1, 20, 10)]);
    assert_eq!(rig.give("desk", &cc(1, 1, 30)), [result(40)]);
}

#[test]
fn the_cc_can_follow_a_control() {
    let patch = [
        "[params]\nnumber = { type = \"selector\", options = [1, 11], default = 0 }\nchannel = { type = \"selector\", options = [1, 2], default = 0 }\n".to_owned(),
        flow("keys", &[r#"{ node = "from_cc", cc = "$number", channel = "$channel" }"#, TO_CC], "out"),
    ];
    let setup = format!("{SETUP}params = {{ number = \"choice\", channel = \"choice\" }}\n");
    let mut rig = Rig::with_setup("live", &setup, &patch.concat());
    assert_eq!(rig.keys(&cc(1, 1, 5)), [result(5)]);
    assert_eq!(rig.give("desk", &cc(1, 21, 127)), []);
    assert_eq!(rig.keys(&cc(1, 1, 5)), [cc(1, 1, 5)]);
    assert_eq!(rig.keys(&cc(1, 11, 5)), [cc(1, 11, 5)]);
    assert_eq!(rig.keys(&cc(2, 11, 5)), [result(5)]);
}

/// A note of any key ends what another one has begun.
#[test]
fn a_hard_note_holds_another_until_a_soft_one() {
    let patch = flow(
        "keys",
        &[r#"{ node = "from_velocity" }"#, HARD, TO_NOTE],
        "out",
    );
    let mut rig = Rig::new("hard", &patch);
    assert_eq!(rig.keys(&on(60, 127)), [DRUM_ON]);
    assert_eq!(rig.keys(&off(60)), []);
    assert_eq!(rig.keys(&on(62, 120)), []);
    assert_eq!(rig.keys(&on(64, 10)), [DRUM_OFF]);
}

#[test]
fn a_pedal_is_released_by_any_message() {
    let pedal = r#"{ node = "to_cc", cc = 64, channel = 1 }"#;
    let patch = flow("keys", &[r#"{ node = "from_velocity" }"#, pedal], "out");
    let mut rig = Rig::new("pedal", &patch);
    assert_eq!(rig.keys(&on(60, 127)), [cc(1, 64, 127)]);
    assert_eq!(rig.keys(&on(62, 1)), [cc(1, 64, 1)]);
    // Nothing holds it any more.
    let keys = rig.router.input("keys").unwrap();
    let mut sent = 0;
    rig.router.unplug(keys, |_, _| sent += 1);
    assert_eq!(sent, 0);
}

#[test]
fn unplugging_releases_what_a_value_holds() {
    let patch = flow(
        "keys",
        &[r#"{ node = "from_cc", cc = 1 }"#, HARD, TO_NOTE],
        "out",
    );
    let mut rig = Rig::new("unplug", &patch);
    assert_eq!(rig.keys(&cc(1, 1, 127)), [DRUM_ON]);
    let keys = rig.router.input("keys").unwrap();
    let mut sent = Vec::new();
    rig.router
        .unplug(keys, |_, message| sent.push(message.clone()));
    assert_eq!(sent, [DRUM_OFF]);
    assert_eq!(rig.keys(&cc(1, 1, 127)), [DRUM_ON]);
}

#[test]
fn a_cc_starts_an_envelope() {
    let envelope = r#"{ node = "envelope", attack = "0ms", release = "0ms" }"#;
    let patch = flow(
        "keys",
        &[r#"{ node = "from_cc", cc = 1 }"#, HARD, envelope, TO_CC],
        "out",
    );
    let mut rig = Rig::new("envelope", &patch);
    assert_eq!(rig.keys(&cc(1, 1, 127)), [result(127)]);
    assert_eq!(rig.keys(&cc(1, 1, 0)), [result(0)]);
    // The same through a parameter.
    // The notes would start it too.
    let only = r#"{ node = "filter", type = "cc" }"#;
    let patch = [
        "[params]\nforce = { type = \"unipolar\", default = 1 }\n".to_owned(),
        flow(
            "keys",
            &[only, r#"{ node = "from_cc", cc = 1 }"#, HARD, envelope],
            "$force",
        ),
        flow(
            "keys",
            &[
                r#"{ node = "filter", type = "note" }"#,
                r#"{ node = "velocity", out = ["$force", "$force"] }"#,
            ],
            "out",
        ),
    ];
    let mut rig = Rig::new("envelope_param", &patch.concat());
    rig.keys(&cc(1, 1, 127));
    assert_eq!(rig.keys(&on(60, 1)), [on(60, 127)]);
    rig.keys(&cc(1, 1, 0));
    assert_eq!(rig.keys(&on(62, 1)), [on(62, 1)]);
}

#[test]
fn a_delay_goes_on_either_side() {
    let delay = r#"{ node = "delay", time = "50ms" }"#;
    let read = r#"{ node = "from_velocity" }"#;
    for (name, through) in [
        ("after", [read, HARD, TO_NOTE, delay]),
        ("middle", [read, delay, HARD, TO_NOTE]),
        ("before", [delay, read, HARD, TO_NOTE]),
    ] {
        let mut rig = Rig::new(&format!("delay_{name}"), &flow("keys", &through, "out"));
        assert_eq!(rig.keys(&on(60, 127)), [], "{name}");
        assert_eq!(rig.keys(&off(60)), []);
        assert_eq!(rig.wait(50), [DRUM_ON], "{name}");
        assert_eq!(rig.keys(&on(62, 1)), []);
        assert_eq!(rig.wait(49), []);
        assert_eq!(rig.wait(1), [DRUM_OFF], "{name}");
    }
}

#[test]
fn a_chord_still_passes_whole() {
    let patch = flow(
        "keys",
        &[
            r#"{ node = "chord", intervals = [0, 7] }"#,
            r#"{ node = "from_cc", cc = 1 }"#,
            HARD,
            TO_NOTE,
        ],
        "out",
    );
    let mut rig = Rig::new("chord", &patch);
    assert_eq!(rig.keys(&on(60, 1)), [on(60, 1), on(67, 1)]);
    assert_eq!(rig.keys(&off(60)), [off(60), off(67)]);
}

#[test]
fn what_cannot_work_is_refused() {
    for (i, (from, through, to, expected)) in [
        ("knob", r#"{ node = "from_cc", cc = 1 }"#, "out", "node `from_cc` expects other MIDI but receives unipolar 0..1"),
        ("keys", r#"{ node = "from_cc" }"#, "out", "node `from_cc`: missing key `cc`"),
        ("keys", r#"{ node = "from_cc", cc = 1, channel = 17 }"#, "out", "node `from_cc`: `channel` must be an integer from 1 to 16"),
        ("keys", r#"{ node = "from_note", channel = 1 }"#, "out", "node `from_note`: unknown key `channel`"),
        ("keys", r#"{ node = "filter", type = "cc" }, { node = "from_velocity" }"#, "out", "node `from_velocity` expects note but receives other MIDI"),
        ("keys", r#"{ node = "from_velocity" }"#, "out", "output `out` expects MIDI but receives unipolar 0..1 or other MIDI: add a node such as `to_cc` or `to_note`"),
        ("keys", r#"{ node = "from_pitchbend" }"#, "$force", "parameter `force` expects on/off or unipolar 0..1 but receives bipolar -1..1"),
    ].into_iter().enumerate() {
        let params = "[params]\nforce = { type = \"unipolar\", default = 1 }\n";
        let used = flow("keys", &[r#"{ node = "velocity", out = [0, "$force"] }"#], "out");
        let patch = format!("{params}{used}{}", flow(from, &[through], to));
        let errors = load(&format!("error_{i}"), SETUP, &patch).unwrap_err();
        assert_eq!(errors[0], expected);
    }
}

/// A note gets no more note offs than this at once, however often it was struck.
const MOST_RELEASES: usize = 16;

#[test]
fn a_note_struck_very_often_gets_a_limited_burst_of_releases() {
    for (strikes, releases) in [(15, 15), (16, 16), (18, MOST_RELEASES)] {
        let patch = flow("keys", &[], "out");
        let mut rig = Rig::new(&format!("strikes_{strikes}"), &patch);
        for _ in 0..strikes {
            assert_eq!(rig.keys(&on(40, 1)), [on(40, 1)]);
        }
        let keys = rig.router.input("keys").unwrap();
        let mut sent = Vec::new();
        rig.router
            .unplug(keys, |_, message| sent.push(message.clone()));
        assert_eq!(sent, vec![off(40); releases]);
    }
}

fn message() -> impl Strategy<Value = Message> {
    prop_oneof![
        (40..44_u8, 0..128_u8).prop_map(|(note, velocity)| on(note, velocity)),
        (40..44_u8).prop_map(off),
        (0..128_u8).prop_map(|value| cc(1, 1, value)),
        (-8192..8192_i16).prop_map(|value| bend(1, value)),
        (0..128_u8).prop_map(|value| pressure(1, value)),
    ]
}

proptest! {
    /// Whatever is played, unplugging leaves no note and no pedal.
    #[test]
    fn nothing_stays_held(messages in prop::collection::vec((message(), 0..30_u64), 1..60)) {
        let pedal = r#"{ node = "to_cc", cc = 64, channel = 1 }"#;
        let delay = r#"{ node = "delay", time = "20ms" }"#;
        let patch = [
            flow("keys", &[r#"{ node = "from_velocity" }"#, HARD, TO_NOTE], "out"),
            flow("keys", &[r#"{ node = "from_cc", cc = 1 }"#, pedal], "out"),
            flow("keys", &[delay, r#"{ node = "from_aftertouch" }"#, HARD, TO_NOTE], "out"),
        ];
        let mut rig = Rig::new("held", &patch.concat());
        let mut all = Vec::new();
        for (message, ms) in &messages {
            all.extend(rig.wait(*ms));
            all.extend(rig.keys(message));
        }
        let keys = rig.router.input("keys").unwrap();
        rig.router.unplug(keys, |_, message| all.push(message.clone()));
        all.extend(rig.wait(100));
        let mut down = std::collections::BTreeMap::new();
        let mut pedal = 0;
        for message in all {
            match message {
                Message::NoteOn { channel, note, .. } => {
                    let count = down.entry((channel, note)).or_insert(0);
                    *count = MOST_RELEASES.min(*count + 1);
                }
                Message::NoteOff { channel, note, .. } => {
                    let count = down.entry((channel, note)).or_insert(0_usize);
                    *count = count.saturating_sub(1);
                }
                Message::ControlChange { number: 64, value, .. } => pedal = value,
                _ => {}
            }
        }
        prop_assert!(down.values().all(|count| *count == 0), "{down:?}");
        prop_assert!(pedal < 64);
    }
}
