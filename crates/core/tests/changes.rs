//! A configuration is checked before its files are written.

use std::fs;
use std::path::{Path, PathBuf};

use midiweaver_core::config::{self, Changes, Draft, merge};

fn example(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    root.join(name)
}

fn changes(files: &[(&str, Option<&str>)]) -> Changes {
    let files = files.iter();
    files
        .map(|(file, text)| ((*file).to_owned(), text.map(str::to_owned)))
        .collect()
}

fn errors(changes: &Changes) -> Vec<String> {
    let dir = example("03-chord");
    let errors = config::load_changed(&dir, changes).unwrap_err();
    let errors = errors.iter().map(|error| {
        let file = error.file.strip_prefix(&dir).unwrap().display();
        format!("{file}:{}: {}", error.line.unwrap_or(0), error.reason)
    });
    errors.collect()
}

#[test]
fn changes_take_the_place_of_the_files() {
    let dir = example("03-chord");
    let hardware = fs::read_to_string(dir.join("hardware.toml")).unwrap();
    let hardware = hardware.replace("KeyStep", "Other");
    let files = changes(&[("hardware.toml", Some(&hardware))]);
    let changed = config::load_changed(&dir, &files).unwrap();
    let same = config::load(&dir).unwrap();
    assert_ne!(changed.hardware, same.hardware);
    assert_eq!(changed.setup, same.setup);
}

#[test]
fn a_removed_file_is_missing() {
    let removed = errors(&changes(&[("patches/chord.toml", None)]));
    assert!(
        removed[0].ends_with("unknown patch `chord`: there is no patches/chord.toml"),
        "{removed:?}"
    );
    let removed = errors(&changes(&[("setup.toml", None)]));
    assert!(removed[0].starts_with("setup.toml:0: cannot read the file"));
}

#[test]
fn changed_patches_are_checked_even_if_nothing_uses_them() {
    let found = errors(&changes(&[
        ("patches/new.toml", Some("\nnew = 1\n")),
        ("patches/old.toml", None),
    ]));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("patches/new.toml:2: "), "{found:?}");
    let found = errors(&changes(&[("patches/with space.toml", Some(""))]));
    assert_eq!(
        found,
        [
            "patches/with space.toml:0: wrong patch name `with space`: use letters, digits, `-` and `_`"
        ]
    );
}

/// JSON does not tell 1 and 1.0 apart, nor how a table was written.
#[test]
fn files_written_from_json_mean_the_same() {
    fn numbers(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Array(list) => list.iter_mut().for_each(numbers),
            serde_json::Value::Object(table) => table.values_mut().for_each(numbers),
            serde_json::Value::Number(number) => {
                let text = number.to_string();
                if let Some(whole) = text.strip_suffix(".0") {
                    *value = whole.parse::<i64>().unwrap().into();
                }
            }
            _ => {}
        }
    }
    let mut tried = 0;
    for example in fs::read_dir(example("")).unwrap() {
        let dir = example.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        let mut files = Changes::new();
        let patches = fs::read_dir(dir.join("patches")).into_iter().flatten();
        let patches = patches.map(|file| {
            let name = file.unwrap().file_name().into_string().unwrap();
            format!("patches/{name}")
        });
        for file in patches.chain(["hardware.toml".into(), "setup.toml".into()]) {
            let text = fs::read_to_string(dir.join(&file)).unwrap();
            let content: toml::Table = toml::from_str(&text).unwrap();
            let mut json = serde_json::to_value(content).unwrap();
            numbers(&mut json);
            let draft: Draft = serde_json::from_str(&json.to_string()).unwrap();
            // The order of the scenes counts.
            if !text.contains("[[scenes.") {
                files.insert(file, Some(merge("", &draft).unwrap()));
            }
        }
        let same = config::load(&dir).unwrap();
        let written = config::load_changed(&dir, &files).unwrap_or_else(|errors| {
            panic!("{errors:?}\n{files:?}");
        });
        assert_eq!(written.hardware, same.hardware);
        assert_eq!(written.setup, same.setup);
        tried += 1;
    }
    assert!(tried > 20);
}
