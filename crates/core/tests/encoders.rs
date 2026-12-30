//! Encoders of MIDI controllers, which send movements instead of positions.

use std::fs;
use std::path::Path;

use midiweaver_core::config::{self, Config};
use midiweaver_core::midi::Message;
use midiweaver_core::router::Router;
use proptest::prelude::*;

/// Each encoder has its own CC. `other` and `scene_a` are ordinary controls.
const HARDWARE: &str = r#"
[inputs.desk]
type = "midi"
device = "a"
[inputs.enc]
type = "cc"
source = "desk"
channel = 1
cc = 20
right = 1
left = 127
[inputs.pan]
type = "cc"
source = "desk"
channel = 1
cc = 21
as = "bipolar"
right = 1
left = 127
[inputs.choice]
type = "cc"
source = "desk"
channel = 1
cc = 22
as = "selector"
right = 1
left = 127
[inputs.other]
type = "cc"
source = "desk"
channel = 1
cc = 30
[inputs.go]
type = "cc"
source = "desk"
channel = 1
cc = 31
as = "on_off"
[inputs.wired]
type = "encoder"
pins = ["GPIO5", "GPIO6"]
[inputs.wired_pan]
type = "encoder"
pins = ["GPIO12", "GPIO13"]
as = "bipolar"
steps = 4
[inputs.wired_choice]
type = "encoder"
pins = ["GPIO22", "GPIO23"]
as = "selector"
[outputs]
synth = { type = "midi", device = "b" }
"#;

const ENC: u8 = 20;
const PAN: u8 = 21;
const CHOICE: u8 = 22;
const OTHER: u8 = 30;
const GO: u8 = 31;
const RIGHT: u8 = 1;
const LEFT: u8 = 127;

/// A patch with one input, of this type.
fn patch(kind: &str, through: &str) -> String {
    format!(
        "[inputs]\ncontrol = {kind}\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"control\"\nthrough = [{through}]\nto = \"out\"\n"
    )
}

fn route(from: &str, patch: &str) -> String {
    format!("[[routes]]\nfrom = \"{from}\"\nuse = \"{patch}\"\nto = \"synth\"\n")
}

fn to_cc(from: &str) -> String {
    route(from, "to_cc") + "params = { cc = 74, channel = 1 }\n"
}

/// `name` must be unique, because tests run in parallel.
fn load(name: &str, hardware: &str, setup: &str, patch: &str) -> Result<Config, Vec<String>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("encoders_{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    fs::write(dir.join("patches/test.toml"), patch).unwrap();
    config::load(&dir).map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

fn router(name: &str, setup: &str, patch: &str) -> Router {
    Router::new(&load(name, HARDWARE, setup, patch).unwrap())
}

/// What the synth receives, as raw bytes, when this CC of the desk is received.
fn turn(router: &mut Router, number: u8, value: u8) -> Vec<Vec<u8>> {
    let message = Message::ControlChange {
        channel: 1,
        number,
        value,
    };
    handle(router, &message)
}

fn handle(router: &mut Router, message: &Message) -> Vec<Vec<u8>> {
    let mut sent = Vec::new();
    let desk = router.input("desk").unwrap();
    router.handle(desk, message, |_, message| sent.push(bytes(message)));
    sent
}

fn bytes(message: &Message) -> Vec<u8> {
    let mut bytes = Vec::new();
    message.write(&mut bytes);
    bytes
}

fn cutoff(value: u8) -> [[u8; 3]; 1] {
    [[0xB0, 74, value]]
}

const NOTHING: [[u8; 3]; 0] = [];

#[test]
fn every_coding_is_recognized() {
    // (right, left, three clicks to the right, three to the left)
    let codings = [
        (1, 127, 3, 125),
        (127, 1, 125, 3),
        (65, 63, 67, 61),
        (63, 65, 61, 67),
        (1, 65, 3, 67),
        (65, 1, 67, 3),
    ];
    for (i, (right, left, more, less)) in codings.into_iter().enumerate() {
        let hardware = HARDWARE.replacen(
            "right = 1\nleft = 127",
            &format!("right = {right}\nleft = {left}\nsteps = 127"),
            1,
        );
        let config = load(&format!("coding_{i}"), &hardware, &to_cc("enc"), "").unwrap();
        let mut router = Router::new(&config);
        assert_eq!(turn(&mut router, ENC, more), cutoff(3));
        assert_eq!(turn(&mut router, ENC, right), cutoff(4));
        assert_eq!(turn(&mut router, ENC, less), cutoff(1));
        assert_eq!(turn(&mut router, ENC, left), cutoff(0));
        // Beyond the end, then back at once.
        assert_eq!(turn(&mut router, ENC, less), NOTHING);
        assert_eq!(turn(&mut router, ENC, right), cutoff(1));
    }
}

#[test]
fn it_starts_from_what_another_control_sent() {
    let setup = to_cc("enc") + &to_cc("other");
    let mut router = router("other", &setup, "");
    assert_eq!(turn(&mut router, OTHER, 100), cutoff(100));
    assert_eq!(turn(&mut router, ENC, LEFT), cutoff(98));
    assert_eq!(turn(&mut router, OTHER, 10), cutoff(10));
    assert_eq!(turn(&mut router, ENC, RIGHT), cutoff(12));
}

#[test]
fn it_goes_back_through_the_nodes() {
    let half = "{ node = \"range\", out = [0.5, 0.0] }, { node = \"to_cc\", cc = 74, channel = 1 }";
    let setup = route("enc", "test") + &to_cc("other");
    let mut router = router("nodes", &setup, &patch("\"unipolar\"", half));
    assert_eq!(turn(&mut router, OTHER, 32), cutoff(32));
    // The range is inverted: one click to the right is one step down.
    assert_eq!(turn(&mut router, ENC, RIGHT), cutoff(31));
    // Out of reach: the nearest end.
    assert_eq!(turn(&mut router, OTHER, 120), cutoff(120));
    assert_eq!(turn(&mut router, ENC, LEFT), cutoff(64));
    assert_eq!(turn(&mut router, ENC, LEFT), NOTHING);
}

#[test]
fn one_click_never_misses_the_centre() {
    let setup = to_cc("other") + &route("pan", "test");
    let through = "{ node = \"to_cc\", cc = 74, channel = 1 }";
    let mut router = router("bipolar", &setup, &patch("\"bipolar\"", through));
    assert_eq!(turn(&mut router, PAN, RIGHT), cutoff(66));
    assert_eq!(turn(&mut router, OTHER, 63), cutoff(63));
    assert_eq!(turn(&mut router, PAN, RIGHT), cutoff(64));
    assert_eq!(turn(&mut router, PAN, RIGHT), cutoff(66));
    assert_eq!(turn(&mut router, PAN, 64), cutoff(0));
}

#[test]
fn it_starts_from_the_program_in_use() {
    let programs = patch(
        "{ type = \"selector\", positions = 128 }",
        "{ node = \"to_program\", channel = 1 }",
    );
    let setup = route("choice", "test") + &route("desk", "thru");
    let mut router = router("program", &setup, &programs);
    let program = |router: &mut Router, value| {
        let mut sent = turn(router, CHOICE, value);
        // The CC itself passes through the other route.
        sent.retain(|message| message[0] == 0xC0);
        sent
    };
    assert_eq!(program(&mut router, LEFT), Vec::<Vec<u8>>::new());
    assert_eq!(program(&mut router, RIGHT), [[0xC0, 1]]);
    let sent = Message::ProgramChange {
        channel: 1,
        number: 48,
    };
    assert_eq!(handle(&mut router, &sent), [[0xC0, 48]]);
    assert_eq!(program(&mut router, RIGHT), [[0xC0, 49]]);
    assert_eq!(program(&mut router, 5), [[0xC0, 54]]);
}

#[test]
fn a_parameter_starts_from_its_default() {
    let velocity = "[inputs]\nbutton = \"on_off\"\n[outputs]\nout = \"midi\"\n[params]\nlevel = { type = \"unipolar\", default = 0.5 }\nkey = { type = \"selector\", options = [60, 62, 64], default = 1 }\n[[flows]]\nfrom = \"button\"\nthrough = [{ node = \"to_note\", note = \"$key\", channel = 1, velocity = \"$level\" }]\nto = \"out\"\n";
    let setup = route("go", "test") + "params = { level = \"enc\", key = \"choice\" }\n";
    let mut router = router("param", &setup, velocity);
    let press = |router: &mut Router| {
        let sent = turn(router, GO, 127);
        turn(router, GO, 0);
        sent
    };
    assert_eq!(press(&mut router), [[0x90, 62, 64]]);
    assert_eq!(turn(&mut router, ENC, RIGHT), NOTHING);
    assert_eq!(turn(&mut router, CHOICE, LEFT), NOTHING);
    assert_eq!(press(&mut router), [[0x90, 60, 65]]);
    // Beyond the first position.
    turn(&mut router, CHOICE, LEFT);
    turn(&mut router, CHOICE, RIGHT);
    assert_eq!(press(&mut router), [[0x90, 62, 65]]);
}

/// Each scene keeps its own value of the parameter.
#[test]
fn it_only_moves_the_active_scene_and_starts_from_it() {
    let velocity = "[inputs]\nkey = \"on_off\"\n[outputs]\nout = \"midi\"\n[params]\nlevel = { type = \"unipolar\", default = 0.5 }\n[[flows]]\nfrom = \"key\"\nthrough = [{ node = \"to_note\", note = 60, channel = 1, velocity = \"$level\" }]\nto = \"out\"\n";
    let scene = |name: &str| {
        format!(
            "[[scenes.{name}.routes]]\nfrom = \"go\"\nuse = \"test\"\nparams = {{ level = \"enc\" }}\nto = \"synth\"\n"
        )
    };
    let setup = format!(
        "start = \"b\"\ncontrols.scene = {{ from = \"choice\", scenes = [\"a\", \"b\", \"c\", \"b\"] }}\n{}{}{}",
        scene("a"),
        scene("b"),
        scene("c")
    );
    let mut router = router("scenes", &setup, velocity);
    let velocity = |router: &mut Router| {
        let sent = turn(router, GO, 127);
        turn(router, GO, 0);
        sent[0][2]
    };
    turn(&mut router, ENC, 11);
    assert_eq!(velocity(&mut router), 85);
    // From the start scene, not from the first one.
    turn(&mut router, CHOICE, RIGHT);
    assert_eq!(router.scene(), Some(2));
    assert_eq!(velocity(&mut router), 64);
    // The second place of `b`, where one more click changes nothing.
    turn(&mut router, CHOICE, RIGHT);
    turn(&mut router, CHOICE, RIGHT);
    assert_eq!(router.scene(), Some(1));
    assert_eq!(velocity(&mut router), 85);
    turn(&mut router, CHOICE, LEFT);
    assert_eq!(router.scene(), Some(2));
}

#[test]
fn a_wired_encoder_works_in_the_same_way() {
    let wired = |router: &mut Router, name: &str, clicks| {
        let mut sent = Vec::new();
        let input = router.input(name).unwrap();
        router.turn(input, clicks, |_, message| sent.push(bytes(message)));
        sent
    };
    let setup = to_cc("wired") + &to_cc("other") + &route("wired_choice", "test");
    let programs = patch(
        "{ type = \"selector\", positions = 3 }",
        "{ node = \"to_program\", channel = 1 }",
    );
    let mut router = router("wired", &setup, &programs);
    assert_eq!(turn(&mut router, OTHER, 100), cutoff(100));
    assert_eq!(wired(&mut router, "wired", 1), cutoff(102));
    assert_eq!(wired(&mut router, "wired", -1), cutoff(100));
    assert_eq!(wired(&mut router, "wired", 0), NOTHING);
    assert_eq!(wired(&mut router, "wired_choice", 1), [[0xC0, 1]]);
    assert_eq!(wired(&mut router, "wired_choice", 5), [[0xC0, 2]]);
    assert_eq!(wired(&mut router, "wired_choice", 1), NOTHING);
    // Not an encoder wired to the Pi.
    assert_eq!(wired(&mut router, "enc", 1), NOTHING);

    let pan = patch("\"bipolar\"", "{ node = \"to_cc\", cc = 74, channel = 1 }");
    let config = load("wired_pan", HARDWARE, &route("wired_pan", "test"), &pan).unwrap();
    let mut router = Router::new(&config);
    // From the centre, with 4 steps.
    assert_eq!(wired(&mut router, "wired_pan", -1), cutoff(32));
    assert_eq!(wired(&mut router, "wired_pan", 1), cutoff(64));
}

#[test]
fn a_calculation_starts_from_0() {
    let sum = "[inputs]\na = \"unipolar\"\nb = \"unipolar\"\n[outputs]\nout = \"midi\"\n[[flows]]\nfrom = \"a\"\nthrough = [{ node = \"sum\", with = [\"b\"] }, { node = \"to_cc\", cc = 74, channel = 1 }]\nto = \"out\"\n";
    let setup =
        "[[routes]]\ninputs = { a = \"other\", b = \"enc\" }\nuse = \"test\"\nto = \"synth\"\n";
    let mut router = router("sum", setup, sum);
    assert_eq!(turn(&mut router, OTHER, 50), cutoff(50));
    assert_eq!(turn(&mut router, ENC, RIGHT), cutoff(52));
    assert_eq!(turn(&mut router, ENC, LEFT), cutoff(50));
}

#[test]
fn its_values_survive_unplugging_except_a_pitch_bend() {
    let bend = patch("\"bipolar\"", "{ node = \"to_pitchbend\", channel = 1 }");
    let setup = to_cc("enc") + &route("pan", "test");
    let mut router = router("unplug", &setup, &bend);
    assert_eq!(turn(&mut router, ENC, 10), cutoff(20));
    let first = turn(&mut router, PAN, RIGHT);
    assert_eq!(first.len(), 1);
    assert_ne!(turn(&mut router, PAN, RIGHT), first);

    let desk = router.input("desk").unwrap();
    let mut sent = Vec::new();
    router.unplug(desk, |_, message| sent.push(bytes(message)));
    assert_eq!(sent, [[0xE0, 0, 64]]);
    assert_eq!(turn(&mut router, ENC, RIGHT), cutoff(22));
    // The bend was reset, so it starts from the centre again.
    assert_eq!(turn(&mut router, PAN, RIGHT), first);
    router.panic(|_, _| {});
    assert_eq!(turn(&mut router, PAN, RIGHT), first);
}

#[test]
fn mistakes() {
    let line = 11;
    let cases = [
        (
            "left = 127\n",
            "",
            "input `enc`: missing key `left`".to_owned(),
        ),
        (
            "left = 127\n",
            "left = 2\n",
            "input `enc`: `right` and `left` must be 1 and 127, 65 and 63, or 1 and 65, in either order: turn by one click at a time to see them".to_owned(),
        ),
        (
            "left = 127\n",
            "left = 127\nsteps = 0\n",
            "input `enc`: `steps` must be an integer from 1 to 1000".to_owned(),
        ),
        (
            "left = 127\n",
            "left = 127\nsteps = 10\nas = \"selector\"\n",
            "input `enc`: `steps` is not for a selector: one click is one position".to_owned(),
        ),
        (
            "left = 127\n",
            "left = 127\nas = \"on_off\"\n",
            "input `enc`: an encoder cannot be on_off: add `as`, which must be unipolar or bipolar or selector".to_owned(),
        ),
        (
            "left = 127\n",
            "left = 127\npickup = true\n",
            "input `enc`: `pickup` is not for an encoder: it has no position to reach a value with".to_owned(),
        ),
        (
            "right = 1\nleft = 127\n",
            "steps = 10\n",
            "input `enc`: unknown key `steps`".to_owned(),
        ),
    ];
    for (i, (old, new, expected)) in cases.into_iter().enumerate() {
        let hardware = HARDWARE.replacen(old, new, 1);
        let errors = load(&format!("mistake_{i}"), &hardware, &to_cc("enc"), "").unwrap_err();
        assert!(errors[0].ends_with(&expected), "{errors:?}");
        let found = errors[0].split(':').nth(1).and_then(|n| n.parse().ok());
        let found: usize = found.unwrap();
        assert!((line - 6..=line + 3).contains(&found), "{errors:?}");
    }
}

proptest! {
    /// One click never moves the value by more than one step, wherever the
    /// value came from.
    #[test]
    fn it_never_jumps(movements in prop::collection::vec((any::<bool>(), 0_u8..=127), 1..60)) {
        let setup = to_cc("enc") + &to_cc("other");
        let mut router = router("property", &setup, "");
        let mut current = 0;
        for (is_encoder, value) in movements {
            let sent = if is_encoder {
                turn(&mut router, ENC, if value < 64 { RIGHT } else { LEFT })
            } else {
                turn(&mut router, OTHER, value)
            };
            if let Some(new) = sent.last().map(|message| message[2]) {
                if is_encoder {
                    prop_assert!(new.abs_diff(current) <= 2);
                    prop_assert_eq!(new > current, value < 64);
                }
                current = new;
            }
        }
    }
}
