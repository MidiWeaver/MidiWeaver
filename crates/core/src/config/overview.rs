//! A configuration as a web page needs it: what the files say, and what is
//! worked out from them.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use super::hardware::result;
use super::patch::{Patch, Port, PortType, SYSTEM};
use super::{Changes, Config, ConfigError, Draft, Files, Sent, load_all, unreadable};

#[derive(Debug, Serialize)]
pub struct Overview {
    /// What `hardware.toml`, `setup.toml` and the patches that the routes use
    /// hold, in their order.
    pub files: BTreeMap<String, Draft>,
    /// The type of each input and selector.
    pub inputs: BTreeMap<String, &'static str>,
    /// By name, with the system patches.
    pub patches: BTreeMap<String, Ports>,
    pub routes: Vec<Route>,
    pub warnings: Vec<Notice>,
}

/// An error or a warning, and where it is.
#[derive(Debug, Serialize)]
pub struct Notice {
    /// In the folder of the configuration, such as `patches/bass.toml`.
    pub file: String,
    pub line: Option<usize>,
    pub reason: String,
}

impl Notice {
    #[must_use]
    pub fn new(dir: &Path, error: &ConfigError) -> Self {
        let file = error.file.strip_prefix(dir).unwrap_or(&error.file);
        Self {
            file: file.to_string_lossy().into_owned(),
            line: error.line,
            reason: error.reason.clone(),
        }
    }
}

/// What a route connects to a patch.
#[derive(Debug, Serialize)]
pub struct Ports {
    /// It is built into `MidiWeaver`, and has no file.
    pub system: bool,
    /// The first sentence of its file.
    pub about: Option<String>,
    pub inputs: BTreeMap<String, Plug>,
    pub outputs: BTreeMap<String, Plug>,
    /// For each one, the type of the control that it can follow, if it can.
    pub params: BTreeMap<String, Option<&'static str>>,
}

#[derive(Debug, Serialize)]
pub struct Plug {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub optional: bool,
    pub positions: Option<u8>,
}

/// What a route gives, in the order of `setup.toml`, those of every scene first.
#[derive(Debug, Serialize)]
pub struct Route {
    pub scene: Option<String>,
    pub sends: Vec<Sent>,
}

/// Reads and validates the configuration in `dir`, for those who look at it.
///
/// # Errors
/// Like [`super::load`].
pub fn overview(dir: &Path) -> Result<Overview, Vec<ConfigError>> {
    overview_changed(dir, &Changes::new())
}

/// The same, as the configuration would be after these changes.
///
/// # Errors
/// Like [`super::load`].
pub fn overview_changed(dir: &Path, changes: &Changes) -> Result<Overview, Vec<ConfigError>> {
    let files = Files { dir, changes };
    let (config, patches) = load_all(files);
    let config = config?;
    let mut drafts = BTreeMap::new();
    let mut about = BTreeMap::new();
    let is_system = |name: &str| SYSTEM.iter().any(|(system, _)| *system == name);
    let own = patches.keys().filter(|name| !is_system(name));
    let names = ["hardware.toml".into(), "setup.toml".into()];
    for file in names
        .into_iter()
        .chain(own.map(|name| format!("patches/{name}.toml")))
    {
        let path = files.path(&file);
        let text = files
            .read(&file)
            .map_err(|error| vec![unreadable(&path, &error)])?;
        let draft = Draft::read(&text).map_err(|reason| {
            vec![ConfigError {
                file: path,
                line: None,
                reason,
            }]
        })?;
        about.insert(file.clone(), sentence(&text));
        drafts.insert(file, draft);
    }
    let patches = patches.into_iter().filter_map(|(name, patch)| {
        let about = about.remove(&format!("patches/{name}.toml")).flatten();
        let ports = ports(&patch?, is_system(&name), about);
        Some((name, ports))
    });
    let scene = |place: usize| config.setup.scenes.get(place).cloned();
    let routes = config.setup.routes.iter().map(|route| Route {
        scene: route.scene.and_then(scene),
        sends: route.sends.clone(),
    });
    Ok(Overview {
        files: drafts,
        inputs: kinds(&config),
        patches: patches.collect(),
        routes: routes.collect(),
        warnings: config
            .warnings
            .iter()
            .map(|warning| Notice::new(dir, warning))
            .collect(),
    })
}

fn ports(patch: &Patch, system: bool, about: Option<String>) -> Ports {
    let plugs = |ports: &BTreeMap<String, Port>| {
        let plug = |port: &Port| Plug {
            kind: port.kind.name(),
            optional: port.optional,
            positions: port.positions,
        };
        let ports = ports.iter();
        ports
            .map(|(name, port)| (name.clone(), plug(port)))
            .collect()
    };
    let params = patch.params.iter();
    let params = params.map(|(name, param)| (name.clone(), param.follows().map(PortType::name)));
    Ports {
        system,
        about,
        inputs: plugs(&patch.inputs),
        outputs: plugs(&patch.outputs),
        params: params.collect(),
    }
}

fn kinds(config: &Config) -> BTreeMap<String, &'static str> {
    let hardware = &config.hardware;
    let inputs = hardware.inputs.iter().filter_map(|(name, input)| {
        let nodes = hardware.through.get(name).map_or(&[][..], Vec::as_slice);
        let (types, _) = result(nodes, input.produces());
        Some((name.clone(), PortType::of(types)?.name()))
    });
    let selectors = config.setup.selectors.iter();
    let selectors = selectors.map(|group| (group.name.clone(), PortType::Selector.name()));
    inputs.chain(selectors).collect()
}

/// The first sentence of the comment that opens a file.
fn sentence(text: &str) -> Option<String> {
    let lines = text.lines().map_while(|line| line.strip_prefix('#'));
    let words: Vec<&str> = lines.flat_map(str::split_whitespace).collect();
    // A `.` between spaces shows a rest.
    let end = words
        .iter()
        .position(|word| word.len() > 1 && word.ends_with('.'));
    let words = &words[..end.map_or(words.len(), |end| end + 1)];
    let sentence = words.join(" ");
    let sentence = sentence.trim_end_matches('.');
    (!sentence.is_empty()).then(|| sentence.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_sentence_tells_what_a_file_is_about() {
        for (text, expected) in [
            ("# Two\n# lines. More.\nkey = 1", Some("Two lines")),
            ("# CC 7.5 is not a number\n", Some("CC 7.5 is not a number")),
            (
                "# x is a note, . a rest. More",
                Some("x is a note, . a rest"),
            ),
            ("\n# Not at the top.", None),
            ("#\nkey = 1", None),
            ("", None),
        ] {
            assert_eq!(sentence(text).as_deref(), expected, "{text:?}");
        }
    }
}
