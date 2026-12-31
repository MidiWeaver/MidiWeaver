//! The documentation: its links lead somewhere and its examples are valid.

use std::fs;
use std::path::{Path, PathBuf};

use midiweaver_core::config;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every Markdown file of `docs`, and those that link to it.
fn pages() -> Vec<PathBuf> {
    let others = ["README.md", "hardware/README.md", "web/README.md"];
    let mut pages: Vec<PathBuf> = others.iter().map(|page| root().join(page)).collect();
    let mut folders = vec![root().join("docs")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "md") {
                pages.push(path);
            }
        }
    }
    pages
}

/// The lines outside code blocks, and the code blocks with their language.
fn split(text: &str) -> (Vec<&str>, Vec<(&str, String)>) {
    let (mut prose, mut blocks) = (Vec::new(), Vec::new());
    let mut inside = false;
    for line in text.lines() {
        if let Some(language) = line.strip_prefix("```") {
            inside = !inside;
            if inside {
                blocks.push((language, String::new()));
            }
        } else if inside {
            let (_, code) = blocks.last_mut().unwrap();
            code.push_str(line);
            code.push('\n');
        } else {
            prose.push(line);
        }
    }
    assert!(!inside, "a code block is not closed");
    (prose, blocks)
}

/// The anchor that GitHub gives to a title.
fn anchor(title: &str) -> String {
    title
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

#[test]
fn links_lead_somewhere() {
    let mut broken = Vec::new();
    let mut checked = 0;
    for page in pages() {
        let text = fs::read_to_string(&page).unwrap();
        for part in split(&text).0.join("\n").split("](").skip(1) {
            let link = part.split(')').next().unwrap();
            if link.starts_with("http") {
                continue;
            }
            checked += 1;
            let (file, title) = link.split_once('#').unwrap_or((link, ""));
            let target = if file.is_empty() {
                page.clone()
            } else {
                page.parent().unwrap().join(file)
            };
            let found = target.exists()
                && (title.is_empty()
                    || split(&fs::read_to_string(&target).unwrap())
                        .0
                        .iter()
                        .filter(|line| line.starts_with('#'))
                        .any(|line| anchor(line.trim_start_matches('#')) == title));
            if !found {
                broken.push(format!("{}: {link}", page.display()));
            }
        }
    }
    assert!(broken.is_empty(), "{broken:#?}");
    assert!(checked > 50, "only {checked} links found");
}

/// Each complete patch of the documentation is loaded, connected to an input
/// of each type.
#[test]
fn patches_are_valid() {
    let hardware = r#"
        [inputs]
        midi = { type = "midi", device = "a" }
        unipolar = { type = "cc", source = "midi", channel = 1, cc = 1 }
        bipolar = { type = "cc", source = "midi", channel = 1, cc = 10 }
        on_off = { type = "cc", source = "midi", channel = 1, cc = 64 }
        selector = { type = "cc", source = "midi", channel = 1, cc = 0 }
        [outputs]
        synth = { type = "midi", device = "b" }
    "#;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("docs");
    fs::create_dir_all(dir.join("patches")).unwrap();
    fs::write(dir.join("hardware.toml"), hardware).unwrap();

    let mut checked = 0;
    for page in pages() {
        let text = fs::read_to_string(&page).unwrap();
        for (language, code) in split(&text).1 {
            if language != "toml" {
                continue;
            }
            let table: toml::Table = code
                .parse()
                .unwrap_or_else(|error| panic!("{}: {error}\n{code}", page.display()));
            if !table.contains_key("flows") {
                continue;
            }
            checked += 1;
            let connect = |key: &str, to: &dyn Fn(&toml::Value) -> String| {
                // A patch may have no input.
                let ports = table.get(key).map(|ports| ports.as_table().unwrap());
                let ports = ports.into_iter().flatten();
                let ports: Vec<String> = ports
                    .map(|(name, port)| format!("{name} = \"{}\"", to(port)))
                    .collect();
                ports.join(", ")
            };
            let inputs = connect("inputs", &|port| {
                let kind = port.get("type").unwrap_or(port);
                kind.as_str().unwrap().to_owned()
            });
            let outputs = connect("outputs", &|_| "synth".to_owned());
            // Only note values need a tempo: it is useless without them.
            let clock = if code.contains("\"1/") {
                "[clock]\ntempo = \"120bpm\"\n"
            } else {
                ""
            };
            let setup = format!(
                "{clock}[[routes]]\nuse = \"example\"\ninputs = {{ {inputs} }}\noutputs = {{ {outputs} }}\n"
            );
            fs::write(dir.join("setup.toml"), setup).unwrap();
            fs::write(dir.join("patches/example.toml"), &code).unwrap();
            match config::load(&dir) {
                Ok(config) => assert!(config.warnings.is_empty(), "{:?}", config.warnings),
                Err(errors) => panic!("{}: {errors:?}\n{code}", page.display()),
            }
        }
    }
    assert!(checked >= 30, "only {checked} patches found");
}
