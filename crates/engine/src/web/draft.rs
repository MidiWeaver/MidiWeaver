//! What someone changes in a page: tried on the configuration as it is now, and
//! then written.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use midiweaver_core::config::{self, Changes, ConfigError, Edit, Notice, Overview};
use serde_json::json;

use crate::store::{self, Seen};

/// What a draft makes of the files.
struct Prepared {
    changes: Changes,
    /// What it replaces.
    seen: Seen,
    /// The files that no longer say what the draft began with.
    outdated: Vec<String>,
}

fn prepare(dir: &Path, request: &[u8]) -> Result<Prepared, String> {
    let request = serde_json::from_slice(request);
    let Edit {
        mut files,
        from,
        mut texts,
        read,
        like,
    } = request.map_err(|error| error.to_string())?;
    let mut prepared = Prepared {
        changes: Changes::new(),
        seen: Seen::new(),
        outdated: Vec::new(),
    };
    let names: BTreeSet<String> = files.keys().chain(texts.keys()).cloned().collect();
    for file in names {
        store::check_name(&file)?;
        let text = match fs::read_to_string(dir.join(&file)) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(format!("{file}: {error}")),
        };
        let own = texts.remove(&file);
        let is_current = match (&text, from.get(&file).and_then(Option::as_ref)) {
            // Even a comment would be lost.
            _ if own.is_some() => read.get(&file).is_some_and(|read| *read == text),
            // A file that is wrong now was right then.
            (Some(text), Some(from)) => from.is_same(text).unwrap_or(false),
            (None, None) => true,
            _ => false,
        };
        if !is_current {
            prepared.outdated.push(file.clone());
        }
        let new = match (files.remove(&file), own) {
            (Some(Some(draft)), Some(own)) => Some(config::merge(&own, &draft)),
            (None, own) => own.map(Ok),
            (Some(None), _) => None,
            (Some(Some(draft)), None) => Some({
                let other = like
                    .get(&file)
                    .filter(|other| store::check_name(other).is_ok());
                let other = other.filter(|_| text.is_none());
                let other = other.and_then(|other| fs::read_to_string(dir.join(other)).ok());
                // A file that is wrong now is not in the way of the checks.
                let text = text.as_deref().or(other.as_deref()).unwrap_or_default();
                config::merge(text, &draft).or_else(|_| config::merge("", &draft))
            }),
        };
        let new = new.transpose();
        prepared.changes.insert(
            file.clone(),
            new.map_err(|error| format!("{file}: {error}"))?,
        );
        prepared.seen.insert(file, text);
    }
    Ok(prepared)
}

/// Writes an object whose values are already written.
///
/// A `serde_json::Value` would sort the scenes and the devices, which a page
/// shows in the order of the files.
fn object(fields: &[(&str, String)]) -> String {
    let fields = fields
        .iter()
        .map(|(key, value)| format!("\"{key}\":{value}"));
    format!("{{{}}}", fields.collect::<Vec<_>>().join(","))
}

/// What a page shows of a configuration, or of its errors, in JSON.
pub fn shown(dir: &Path, overview: Result<Overview, Vec<ConfigError>>) -> String {
    let shown = match overview {
        Ok(overview) => serde_json::to_string(&overview),
        Err(errors) => {
            let errors = errors.iter().map(|error| Notice::new(dir, error));
            serde_json::to_string(&errors.collect::<Vec<_>>())
                .map(|errors| object(&[("errors", errors)]))
        }
    };
    // Names and numbers can always be written.
    shown.unwrap_or_default()
}

/// The files as they are written, by name, even those that are wrong.
pub fn texts(dir: &Path) -> Result<String, String> {
    let mut names = vec!["hardware.toml".to_owned(), "setup.toml".to_owned()];
    for entry in fs::read_dir(dir.join("patches")).into_iter().flatten() {
        let name = entry.map_err(|error| error.to_string())?.file_name();
        names.push(format!("patches/{}", name.to_string_lossy()));
    }
    names.retain(|name| store::is_configuration(name));
    let mut texts = BTreeMap::new();
    for name in names {
        match fs::read_to_string(dir.join(&name)) {
            Ok(text) => drop(texts.insert(name, text)),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{name}: {error}")),
        }
    }
    Ok(json!({ "texts": texts }).to_string())
}

/// Changes nothing. Returns the configuration that this would make, and the text
/// of the files.
pub fn check(dir: &Path, request: &[u8]) -> Result<String, String> {
    let Prepared {
        changes, outdated, ..
    } = prepare(dir, request)?;
    let overview = config::overview_changed(dir, &changes);
    Ok(object(&[
        ("outdated", json!(outdated).to_string()),
        ("config", shown(dir, overview)),
        ("texts", json!(changes).to_string()),
    ]))
}

/// Writes the files if nobody else has changed them, and makes the engine that
/// runs them read them. `reload` says whether there is one.
pub fn apply(
    dir: &Path,
    request: &[u8],
    reload: impl FnOnce() -> Result<bool, String>,
) -> Result<String, String> {
    let prepared = prepare(dir, request)?;
    if !prepared.outdated.is_empty() {
        return Ok(json!({ "outdated": prepared.outdated }).to_string());
    }
    match store::apply(dir, &prepared.changes, &prepared.seen, reload) {
        Ok((_, _, runs)) => Ok(object(&[
            ("outdated", "[]".into()),
            ("config", shown(dir, config::overview(dir))),
            ("runs", json!(runs).to_string()),
        ])),
        Err(error) => Ok(json!({ "outdated": [], "failed": error }).to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;
    use crate::test_support::copy;

    // As a page receives them.
    fn value(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    fn shown(dir: &Path) -> Value {
        value(&super::shown(dir, config::overview(dir)))
    }

    fn check(dir: &Path, request: &[u8]) -> Result<Value, String> {
        super::check(dir, request).map(|answer| value(&answer))
    }

    fn apply(
        dir: &Path,
        request: &[u8],
        reload: impl FnOnce() -> Result<bool, String>,
    ) -> Result<Value, String> {
        super::apply(dir, request, reload).map(|answer| value(&answer))
    }

    fn read(dir: &Path, file: &str) -> String {
        fs::read_to_string(dir.join(file)).unwrap()
    }

    /// The files as a page has them, and the same with a deeper reverb.
    fn change(dir: &Path) -> (Value, Value) {
        let shown = shown(dir);
        let from = json!({ "hardware.toml": shown["files"]["hardware.toml"] });
        let mut files = from.clone();
        files["hardware.toml"]["inputs"]["reverb"]["pickup"] = json!(true);
        (from, files)
    }

    fn request(from: &Value, files: &Value) -> Vec<u8> {
        json!({ "from": from, "files": files })
            .to_string()
            .into_bytes()
    }

    fn open(name: &str) -> (PathBuf, Value, Value) {
        let dir = copy("04-controls", name);
        let (from, files) = change(&dir);
        (dir, from, files)
    }

    #[test]
    fn a_draft_is_checked_without_a_change() {
        let (dir, from, mut files) = open("draft-check");
        let before = read(&dir, "hardware.toml");
        let answer = check(&dir, &request(&from, &files)).unwrap();
        assert_eq!(answer["outdated"], json!([]));
        let shown = &answer["config"]["files"]["hardware.toml"];
        assert_eq!(*shown, files["hardware.toml"]);
        let text = answer["texts"]["hardware.toml"].as_str().unwrap();
        assert!(text.contains("pickup = true"));
        assert_eq!(text.lines().next(), before.lines().next());

        files["hardware.toml"]["inputs"]["reverb"]["cc"] = json!(200);
        let answer = check(&dir, &request(&from, &files)).unwrap();
        assert_eq!(answer["config"]["errors"][0]["file"], "hardware.toml");
        assert_eq!(read(&dir, "hardware.toml"), before);
        fs::remove_dir_all(dir).unwrap();
    }

    /// So that nothing moves in the page once a draft is applied.
    #[test]
    fn the_order_of_the_files_is_kept() {
        let dir = copy("06-scenes", "draft-order");
        let file = dir.join("setup.toml");
        let mut text = read(&dir, "setup.toml");
        text.push_str("\n[scenes.a]\nroutes = [{ from = \"keyboard\", to = \"synth\" }]\n");
        fs::write(file, &text).unwrap();
        let shown = super::shown(&dir, config::overview(&dir));
        let scenes = &shown[shown.find("\"scenes\"").unwrap()..];
        assert!(scenes.find("\"verse\"") < scenes.find("\"a\""), "{scenes}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_draft_is_applied() {
        let (dir, from, files) = open("draft-apply");
        let answer = apply(&dir, &request(&from, &files), || Ok(true)).unwrap();
        assert_eq!(answer["runs"], true);
        assert!(read(&dir, "hardware.toml").contains("pickup = true"));
        assert!(dir.join("history/hardware.toml.1").exists());
        // The page goes on from what it receives.
        assert_eq!(
            answer["config"]["files"]["hardware.toml"],
            files["hardware.toml"]
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_the_engine_refuses_is_not_kept() {
        let (dir, from, files) = open("draft-refused");
        let before = read(&dir, "hardware.toml");
        let refused = || Err("cannot open the chip".into());
        let answer = apply(&dir, &request(&from, &files), refused).unwrap();
        let failed = answer["failed"].as_str().unwrap();
        assert_eq!(failed, "cannot open the chip\nthe previous files are back");
        assert_eq!(read(&dir, "hardware.toml"), before);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_has_changed_is_not_overwritten() {
        let (dir, from, files) = open("draft-outdated");
        let file = dir.join("hardware.toml");
        let text = read(&dir, "hardware.toml");
        // A comment changes nothing for the draft, and stays.
        fs::write(&file, format!("{text}# mine\n")).unwrap();
        let answer = check(&dir, &request(&from, &files)).unwrap();
        assert_eq!(answer["outdated"], json!([]));
        let checked = answer["texts"]["hardware.toml"].as_str().unwrap();
        assert!(checked.contains("# mine"));

        let other = text.replace("cc = 16", "cc = 17");
        for other in [other, "[inputs".into()] {
            assert_ne!(other, text);
            fs::write(&file, &other).unwrap();
            let request = || request(&from, &files);
            let answer = apply(&dir, &request(), || panic!("not applied")).unwrap();
            assert_eq!(answer, json!({ "outdated": ["hardware.toml"] }));
            assert_eq!(read(&dir, "hardware.toml"), other);
            let answer = check(&dir, &request()).unwrap();
            assert_eq!(answer["outdated"], json!(["hardware.toml"]));
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_text_is_kept_as_it_is_written() {
        let dir = copy("04-controls", "draft-text");
        let before = read(&dir, "hardware.toml");
        let texts = value(&texts(&dir).unwrap());
        assert_eq!(texts["texts"]["hardware.toml"], before);
        assert!(texts["texts"].as_object().unwrap().len() > 1);

        let text = format!("{before}\n# Mine,   with its spaces.\n");
        let send = |text: &str, read: &str| {
            json!({
                "texts": { "hardware.toml": text },
                "read": { "hardware.toml": read },
            })
        };
        let bytes = |request: &Value| request.to_string().into_bytes();
        let answer = check(&dir, &bytes(&send(&text, &before))).unwrap();
        assert_eq!(answer["outdated"], json!([]));
        assert_eq!(answer["texts"]["hardware.toml"], text);
        assert_eq!(read(&dir, "hardware.toml"), before);

        // The rest of the page changes this text, and not the one of the file.
        let (_, files) = change(&dir);
        let mut both = send(&text, &before);
        both["files"] = files;
        let answer = check(&dir, &bytes(&both)).unwrap();
        let merged = answer["texts"]["hardware.toml"].as_str().unwrap();
        assert!(merged.contains("pickup = true"));
        assert!(merged.contains("# Mine,   with its spaces."));

        // Only a comment has changed: it would be lost.
        let answer = check(&dir, &bytes(&send(&text, "# other"))).unwrap();
        assert_eq!(answer["outdated"], json!(["hardware.toml"]));

        let answer = apply(&dir, &bytes(&send(&text, &before)), || Ok(true)).unwrap();
        assert_eq!(answer["runs"], true, "{answer}");
        assert_eq!(read(&dir, "hardware.toml"), text);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_wrong_file_is_corrected_in_its_text() {
        let dir = copy("04-controls", "draft-wrong");
        let right = read(&dir, "setup.toml");
        let wrong = format!("[[routes\n{right}");
        fs::write(dir.join("setup.toml"), &wrong).unwrap();
        assert_eq!(shown(&dir)["errors"][0]["line"], 1);
        let texts = value(&texts(&dir).unwrap());
        assert_eq!(texts["texts"]["setup.toml"], wrong);
        let request = json!({ "texts": { "setup.toml": right }, "read": { "setup.toml": wrong } });
        let answer = apply(&dir, request.to_string().as_bytes(), || Ok(false)).unwrap();
        assert!(answer["config"]["files"].is_object(), "{answer}");
        assert_eq!(read(&dir, "setup.toml"), right);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_the_files_of_a_configuration_can_change() {
        let (dir, ..) = open("draft-names");
        for file in ["../x.toml", "patches/../x.toml", "state.toml", "/etc/x"] {
            let files = json!({ file: {} });
            let error = check(&dir, &request(&json!({}), &files)).unwrap_err();
            assert!(error.contains("cannot be written"), "{error}");
        }
        assert!(check(&dir, br#"{ "files": 1 }"#).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    /// Its comments go with it.
    #[test]
    fn a_patch_takes_another_name() {
        let dir = copy("26-moving-filter", "draft-name");
        let [old, new] = ["patches/moving-filter.toml", "patches/sweep.toml"];
        let before = read(&dir, old);
        let shown = shown(&dir);
        let files = &shown["files"];
        let mut setup = files["setup.toml"].clone();
        let route = setup["routes"].as_array_mut().unwrap().iter_mut();
        for route in route.filter(|route| route["use"] == "moving-filter") {
            route["use"] = json!("sweep");
        }
        let request = json!({
            "from": { "setup.toml": files["setup.toml"], old: files[old] },
            "files": { "setup.toml": setup, old: null, new: files[old] },
            "like": { new: old, "patches/other.toml": "../secret" },
        });
        let answer = apply(&dir, request.to_string().as_bytes(), || Ok(false)).unwrap();
        assert_eq!(answer["failed"], Value::Null, "{answer}");
        assert_eq!(read(&dir, new), before);
        assert!(!dir.join(old).exists());

        // The one that it is made from must be a file of the configuration.
        let request = |like: &str| {
            json!({
                "from": {},
                "files": { "patches/other.toml": files[old] },
                "like": { "patches/other.toml": like },
            })
        };
        let text = |like: &str| {
            let answer = check(&dir, request(like).to_string().as_bytes()).unwrap();
            let text = answer["texts"]["patches/other.toml"].as_str();
            text.unwrap().to_owned()
        };
        assert_eq!(text(new), before);
        for like in ["patches/../setup.toml", "patches/none.toml"] {
            assert!(!text(like).contains('#'), "{like}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_patch_is_written_in_the_order_of_the_page() {
        let (dir, ..) = open("draft-order");
        let request = br#"{ "from": {}, "files": { "patches/new.toml": {
            "inputs": { "knob": "unipolar", "keys": "midi" },
            "outputs": { "out": "midi" },
            "flows": [{
                "name": "The knob",
                "from": "knob",
                "through": [{ "node": "to_cc", "cc": 74, "channel": 1 }],
                "to": "out"
            }]
        } } }"#;
        let answer = check(&dir, request).unwrap();
        let text = "[inputs]
knob = \"unipolar\"
keys = \"midi\"

[outputs]
out = \"midi\"

[[flows]]
name = \"The knob\"
from = \"knob\"
through = [{ node = \"to_cc\", cc = 74, channel = 1 }]
to = \"out\"
";
        assert_eq!(answer["texts"]["patches/new.toml"], text);
        fs::remove_dir_all(dir).unwrap();
    }
}
