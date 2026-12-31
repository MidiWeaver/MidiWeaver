//! What a web page is told of a configuration.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use midiweaver_core::config::{self, Changes, overview, overview_changed};
use serde_json::{Value, json};

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

fn show(dir: &Path) -> Value {
    let overview = overview(dir).unwrap_or_else(|errors| panic!("{errors:?}"));
    serde_json::to_value(overview).unwrap()
}

/// What a route sends through a patch with these flows, each written as
/// `port channel type number: what it reads`.
fn sends(name: &str, params: &str, flows: &str) -> Vec<String> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("overview-{name}"));
    fs::create_dir_all(dir.join("patches")).unwrap();
    let hardware = r#"
[inputs]
keys = { type = "midi", device = "a" }
knob = { type = "cc", source = "keys", channel = 1, cc = 3 }
pad = { type = "note", source = "keys", channel = 1, note = 3 }
[outputs]
synth = { type = "midi", device = "b" }
"#;
    let patch = format!(
        "[inputs]\nkeys = \"midi\"\nknob = \"unipolar\"\npad = \"on_off\"\n[outputs]\nout = \"midi\"\n{flows}"
    );
    let setup = format!(
        "[[routes]]\nuse = \"patch\"\nto = \"synth\"\n\
         inputs = {{ keys = \"keys\", knob = \"knob\", pad = \"pad\" }}\n{params}"
    );
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    fs::write(dir.join("patches/patch.toml"), patch).unwrap();
    fs::write(dir.join("setup.toml"), setup).unwrap();
    let shown = show(&dir);
    let sends = shown["routes"][0]["sends"].as_array().unwrap();
    let or_dash = |value: &Value| {
        value
            .as_u64()
            .map_or("-".into(), |number| number.to_string())
    };
    sends
        .iter()
        .map(|sent| {
            let reads: Vec<&str> = sent["reads"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            format!(
                "{} {} {}: {}",
                or_dash(&sent["channel"]),
                sent["type"].as_str().unwrap(),
                or_dash(&sent["number"]),
                reads.join(" ")
            )
        })
        .collect()
}

#[test]
fn every_example_can_be_shown() {
    for example in fs::read_dir(examples()).unwrap() {
        let dir = example.unwrap().path();
        let shown = show(&dir);
        let config = config::load(&dir).unwrap();
        assert_eq!(
            shown["inputs"].as_object().unwrap().len(),
            config.hardware.inputs.len() + config.setup.selectors.len()
        );
        for route in shown["routes"].as_array().unwrap() {
            assert_ne!(route["sends"], json!([]), "{}", dir.display());
        }
    }
}

#[test]
fn the_files_keep_their_order() {
    let overview = overview(&examples().join("06-scenes")).unwrap();
    let text = serde_json::to_string(&overview.files["hardware.toml"]).unwrap();
    let places = ["keyboard\":", "controller\":", "button_1\":", "synth\":"]
        .map(|name| text.find(name).unwrap());
    assert!(places.is_sorted(), "{text}");
    let text = serde_json::to_string(&overview.files["setup.toml"]).unwrap();
    let last = text.rfind("\"chorus\"").unwrap();
    assert!(text.find("\"verse\"").unwrap() < last, "{text}");
}

#[test]
fn an_overview_can_show_a_draft() {
    let dir = examples().join("06-scenes");
    let setup = fs::read_to_string(dir.join("setup.toml")).unwrap();
    let mut changes = Changes::new();
    changes.insert("setup.toml".into(), Some(setup.replace("verse", "intro")));
    let patch = fs::read_to_string(examples().join("03-chord/patches/chord.toml")).unwrap();
    changes.insert("patches/new.toml".into(), Some(patch));
    let shown = serde_json::to_value(overview_changed(&dir, &changes).unwrap()).unwrap();
    assert_eq!(shown["routes"][0]["scene"], "intro");
    assert_eq!(shown["files"]["setup.toml"]["start"], "intro");
    assert_eq!(shown["patches"]["new"]["outputs"]["out"]["type"], "midi");
    // The files have not changed.
    assert_eq!(show(&dir)["routes"][0]["scene"], "verse");

    changes.insert("setup.toml".into(), None);
    let errors = overview_changed(&dir, &changes).unwrap_err();
    assert!(errors[0].file.ends_with("setup.toml"), "{errors:?}");
}

#[test]
fn the_patches_that_nothing_uses_are_shown_too() {
    let dir = examples().join("03-chord");
    let chord = fs::read_to_string(dir.join("patches/chord.toml")).unwrap();
    let mut changes = Changes::new();
    let mut add = |name: &str, text: &str| {
        changes.insert(format!("patches/{name}.toml"), Some(text.into()));
    };
    add("other", &chord);
    add(
        "hollow",
        &chord.replace("node = \"chord\"", "node = \"cord\""),
    );
    // On the disk, nothing has checked them.
    let copy = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("overview-unused");
    let _ = fs::remove_dir_all(&copy);
    fs::create_dir_all(copy.join("patches")).unwrap();
    for file in ["hardware.toml", "setup.toml", "patches/chord.toml"] {
        fs::copy(dir.join(file), copy.join(file)).unwrap();
    }
    for (file, text) in &changes {
        fs::write(copy.join(file), text.as_ref().unwrap()).unwrap();
    }
    fs::write(copy.join("patches/torn.toml"), "[inputs").unwrap();
    fs::write(copy.join("patches/note.txt"), "").unwrap();
    fs::write(copy.join("patches/a b.toml"), &chord).unwrap();

    let shown = show(&copy);
    assert_eq!(shown["patches"]["other"], shown["patches"]["chord"]);
    let files: Vec<&String> = shown["files"].as_object().unwrap().keys().collect();
    let expected = ["chord", "hollow", "other"].map(|name| format!("patches/{name}.toml"));
    assert_eq!(files[1..4], expected.each_ref());
    // A wrong one can be opened, but not used.
    assert!(shown["patches"].get("hollow").is_none());
    assert!(shown["patches"].get("a b").is_none());
    let warnings = shown["warnings"].as_array().unwrap();
    let wrong: Vec<&Value> = warnings.iter().map(|warning| &warning["file"]).collect();
    assert_eq!(wrong, ["patches/hollow.toml", "patches/torn.toml"]);
}

#[test]
fn an_overview_gives_the_ports_of_the_patches() {
    let shown = show(&examples().join("04-controls"));
    assert_eq!(shown["inputs"]["sound"], "selector");
    assert_eq!(
        shown["patches"]["programs"],
        json!({
            "system": false,
            "about": "Selects one of the first 8 programs of a synthesizer",
            "inputs": { "sound": { "type": "selector", "optional": false, "positions": 8 } },
            "outputs": { "out": { "type": "midi", "optional": false, "positions": null } },
            "params": { "channel": null },
        })
    );
    assert_eq!(shown["patches"]["to_cc"]["system"], true);
}

#[test]
fn the_routes_follow_the_scenes() {
    let shown = show(&examples().join("06-scenes"));
    let scenes: Vec<&Value> = shown["routes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|route| &route["scene"])
        .collect();
    assert_eq!(scenes, ["verse", "chorus"]);
}

#[test]
fn a_device_gives_its_notes_and_the_rest() {
    let flows = "[[flows]]\nfrom = \"keys\"\nto = \"out\"\n\
                 [[flows]]\nfrom = \"knob\"\nthrough = [{ node = \"to_cc\", cc = 74, channel = 2 }]\nto = \"out\"";
    assert_eq!(
        sends("rest", "", flows),
        ["- note -: keys", "- other -: keys", "2 cc 74: knob"]
    );
}

#[test]
fn a_filter_tells_what_it_keeps() {
    let flow = |nodes: &str| {
        format!(
            "[[flows]]\nfrom = \"keys\"\nthrough = [{nodes}]\nto = \"out\"\n\
             [[flows]]\nfrom = \"pad\"\nthrough = [{{ node = \"to_note\", note = 36, channel = 10 }}, {{ node = \"transpose\", semitones = 1 }}]\nto = \"out\""
        )
    };
    let cases = [
        (
            "type = [\"note\", \"cc\"], cc = [1, 11], channels = [4]",
            vec!["4 note -: keys", "4 cc 1: keys", "4 cc 11: keys"],
        ),
        (
            "type = [\"pitchbend\"], channels = [4, 5]",
            vec!["- pitchbend -: keys"],
        ),
        ("except_type = [\"note\"]", vec!["- other -: keys"]),
        (
            "type = [\"note\", \"clock\"] }, { node = \"filter\", except_type = [\"clock\"]",
            vec!["- note -: keys"],
        ),
    ];
    for (number, (settings, mut expected)) in cases.into_iter().enumerate() {
        let nodes = format!("{{ node = \"filter\", {settings} }}");
        expected.push("10 note -: pad");
        assert_eq!(
            sends(&format!("filter-{number}"), "", &flow(&nodes)),
            expected,
            "{settings}"
        );
    }
}

#[test]
fn what_goes_through_a_signal_is_followed() {
    let flows = r#"
[signals]
level = "unipolar"
made = "midi"
[params]
channel = { type = "channel", default = 3 }
depth = { type = "unipolar", default = 0 }
[[flows]]
from = "keys"
through = [{ node = "envelope" }]
to = "level"
[[flows]]
from = "level"
through = [{ node = "mul", with = ["knob"] }, { node = "to_cc", cc = 7, channel = "$channel" }]
to = "made"
[[flows]]
from = "made"
to = "out"
[[flows]]
from = "keys"
through = [{ node = "velocity", in = [0, 1], out = ["$depth", 1] }]
to = "made"
"#;
    assert_eq!(
        sends("signal", "", flows),
        [
            "3 cc 7: channel keys knob",
            "- note -: depth keys",
            "- other -: depth keys"
        ]
    );
}

#[test]
fn errors_are_those_of_the_check() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("overview-wrong");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("hardware.toml"), "[inputs]\nkeys = {}").unwrap();
    fs::write(dir.join("setup.toml"), "").unwrap();
    assert_eq!(overview(&dir).unwrap_err(), config::load(&dir).unwrap_err());
}

/// The tests of the page rely on this file: it is what they receive.
/// `UPDATE=1` writes it again.
#[test]
fn the_page_is_tested_with_what_it_receives() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/tests");
    let overview = overview(&tests.join("demo")).unwrap();
    // As text, since the page shows everything in the order of the files.
    let shown = serde_json::to_string_pretty(&overview).unwrap() + "\n";
    let file = tests.join("demo.json");
    if std::env::var_os("UPDATE").is_some() {
        fs::write(&file, &shown).unwrap();
    }
    let written = fs::read_to_string(file).unwrap();
    assert!(written == shown, "run it again with UPDATE=1");
}

#[test]
fn a_file_that_changes_meanwhile_is_read_once() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("overview-meanwhile");
    fs::create_dir_all(&dir).unwrap();
    let setup = dir.join("setup.toml");
    let right = "routes = [{ from = \"keys\", use = \"thru\", to = \"synth\" }]";
    let hardware = r#"
inputs.keys = { type = "midi", device = "a" }
outputs.synth = { type = "midi", device = "b" }
"#;
    fs::write(dir.join("hardware.toml"), hardware).unwrap();
    fs::write(&setup, right).unwrap();
    show(&dir);
    let is_over = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            let other = dir.join("other");
            for text in ["[[routes", right].into_iter().cycle() {
                if is_over.load(Ordering::Relaxed) {
                    break;
                }
                fs::write(&other, text).unwrap();
                fs::rename(&other, &setup).unwrap();
            }
        });
        let is_whole = (0..2000).all(|_| {
            overview(&dir).map_or(true, |overview| overview.files.contains_key("setup.toml"))
        });
        is_over.store(true, Ordering::Relaxed);
        assert!(is_whole);
    });
}
