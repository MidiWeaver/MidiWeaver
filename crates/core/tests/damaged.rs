//! Files with any mistake are refused with their reasons, or played. Nothing
//! stops the program.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use midiweaver_core::config::{self, Changes, Draft, merge};
use midiweaver_core::play::Player;
use midiweaver_core::router::Router;
use midiweaver_core::trial::Trial;
use proptest::prelude::*;
use proptest::sample::{Index, select};

/// The examples, by file.
static EXAMPLES: LazyLock<Vec<Changes>> = LazyLock::new(|| {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut folders: Vec<PathBuf> = fs::read_dir(root)
        .unwrap()
        .map(|folder| folder.unwrap().path())
        .collect();
    folders.sort();
    let examples: Vec<Changes> = folders.iter().map(|folder| read(folder)).collect();
    assert!(examples.len() > 20);
    examples
});

fn read(folder: &Path) -> Changes {
    let mut files = Changes::new();
    for part in ["", "patches/"] {
        for file in fs::read_dir(folder.join(part)).into_iter().flatten() {
            let file = file.unwrap().path();
            if file.extension().is_some_and(|end| end == "toml") {
                let name = format!("{part}{}", file.file_name().unwrap().to_str().unwrap());
                files.insert(name, Some(fs::read_to_string(file).unwrap()));
            }
        }
    }
    files
}

/// The pieces of a text: its words, its numbers, and each other character.
fn pieces(text: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let in_word = |c: char| c.is_alphanumeric() || "_.-".contains(c);
        let end = if in_word(first) {
            rest.find(|c| !in_word(c)).unwrap_or(rest.len())
        } else {
            first.len_utf8()
        };
        let (piece, after) = rest.split_at(end);
        pieces.push(piece);
        rest = after;
    }
    pieces
}

#[rustfmt::skip]
const ODD: [&str; 42] = [
    "0", "-1", "1", "2", "16", "17", "127", "128", "255", "256", "65536", "4294967296",
    "9223372036854775807", "-9223372036854775808", "0.0", "-0.0", "0.5", "1e-300", "1e308",
    "nan", "inf", "-inf", "true", "false", "\"\"", "\"é\"", "\"0ms\"", "\"1bpm\"", "\"1e99s\"",
    "\"1/4\"", "\"0/0\"", "[]", "{}", "[", "]", "\"", "=", "\n", "#", "\0", "é", "1979-05-27",
];

/// Most often, the file can still be read.
const NUMBERS: [&str; 16] = [
    "0", "-1", "1", "2", "3", "7", "16", "64", "127", "128", "0.0", "0.01", "0.5", "0.99", "1.0",
    "-0.5",
];

/// What happens to a piece.
#[derive(Clone, Debug)]
enum Damage {
    Lost(Index),
    Replaced(Index, &'static str),
    Number(Index, &'static str),
    /// By another one of the same file.
    Copied(Index, Index),
    /// Everything from there on.
    Cut(Index),
}

fn damage() -> impl Strategy<Value = Damage> {
    let place = any::<Index>;
    prop_oneof![
        2 => place().prop_map(Damage::Lost),
        12 => (place(), select(&NUMBERS[..])).prop_map(|(at, other)| Damage::Number(at, other)),
        6 => (place(), select(&ODD[..])).prop_map(|(at, odd)| Damage::Replaced(at, odd)),
        6 => (place(), place()).prop_map(|(at, from)| Damage::Copied(at, from)),
        1 => place().prop_map(Damage::Cut),
    ]
}

fn apply(text: &str, damages: &[Damage]) -> String {
    let mut pieces = pieces(text);
    for damage in damages {
        let is_hit = |piece: &str| match damage {
            Damage::Number(..) => piece.parse::<f64>().is_ok(),
            // A space or a line would rarely make a difference.
            _ => !piece.trim().is_empty(),
        };
        let places = 0..pieces.len();
        let words: Vec<usize> = places.filter(|at| is_hit(pieces[*at])).collect();
        if words.is_empty() {
            continue;
        }
        match damage {
            Damage::Lost(at) => pieces[*at.get(&words)] = "",
            Damage::Replaced(at, other) | Damage::Number(at, other) => {
                pieces[*at.get(&words)] = other;
            }
            Damage::Copied(at, from) => pieces[*at.get(&words)] = pieces[*from.get(&words)],
            Damage::Cut(at) => pieces.truncate(*at.get(&words)),
        }
    }
    pieces.concat()
}

/// An example, of which some files are damaged.
fn damaged() -> impl Strategy<Value = Changes> {
    let damages = prop::collection::vec((any::<Index>(), damage()), 1..4);
    (any::<Index>(), damages).prop_map(|(example, damages)| {
        let mut files = example.get(&EXAMPLES).clone();
        for (file, damage) in damages {
            let name = file.get(&files.keys().cloned().collect::<Vec<_>>()).clone();
            let text = files[&name].clone().unwrap();
            files.insert(name, Some(apply(&text, &[damage])));
        }
        files
    })
}

fn nowhere() -> &'static Path {
    Path::new("/nowhere")
}

fn settings() -> ProptestConfig {
    ProptestConfig {
        cases: 1000,
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

proptest! {
    #![proptest_config(settings())]

    #[test]
    fn a_damaged_configuration_is_refused_or_played(files in damaged()) {
        let config = match config::load_changed(nowhere(), &files) {
            Ok(config) => config,
            Err(errors) => {
                prop_assert!(!errors.is_empty());
                for error in errors {
                    prop_assert!(!error.reason.is_empty());
                    let name = error.file.strip_prefix(nowhere()).unwrap().to_str().unwrap();
                    let text = files.get(name).and_then(Option::as_ref);
                    let lines = text.map_or(0, |text| text.split('\n').count());
                    prop_assert!(error.line.is_none_or(|line| (1..=lines).contains(&line)), "{error}");
                }
                prop_assert!(config::overview_changed(nowhere(), &files).is_err());
                return Ok(());
            }
        };
        prop_assert!(config::overview_changed(nowhere(), &files).is_ok());
        let mut router = Router::new(&config);
        let mut player = Player::new(&config, &router);
        for scene in 0..=config.setup.scenes.len() {
            if scene < config.setup.scenes.len() {
                router.select_scene(scene, |_, _| {});
            }
            for _ in 0..60 {
                let Some((now, action)) = player.play() else { break };
                router.poll(now, |_, _| {});
                action.play(&mut router, now, |_, _| {});
            }
        }
        router.panic(|_, _| {});
        router.stop(|_, _| {});
    }

    /// What a page writes stays a file that it can read.
    #[test]
    fn a_damaged_file_can_be_changed(files in damaged(), others in damaged()) {
        for (from, to) in files.values().zip(others.values()) {
            let (Some(from), Some(to)) = (from, to) else { continue };
            if let Ok(draft) = toml::from_str::<Draft>(to)
                && let Ok(text) = merge(from, &draft)
            {
                prop_assert!(draft.is_same(&text).unwrap(), "{text}");
            }
        }
    }

    #[test]
    fn a_damaged_patch_is_refused_or_tried(files in damaged(), tempo in select(&ODD[..])) {
        for (name, text) in files {
            let (true, Some(text)) = (name.starts_with("patches/"), text) else { continue };
            for tempo in ["120bpm", tempo.trim_matches('"')] {
                if let Ok(mut trial) = Trial::new(&text, tempo) {
                    for input in ["keys", "knob", "keyboard", "input"] {
                        trial.play(input, 60, Some(100));
                        trial.turn(input, 0.5);
                    }
                    trial.advance(std::time::Duration::from_secs(2));
                    trial.view();
                }
            }
        }
    }
}
