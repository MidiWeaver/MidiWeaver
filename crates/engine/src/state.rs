//! `state.toml`: the last active scene, for `resume` in `setup.toml`.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use midiweaver_core::config::{self, Setup};

/// The active scene, which the real-time thread only has to store.
pub type SharedScene = Arc<AtomicUsize>;

pub struct State {
    file: PathBuf,
    scenes: Vec<String>,
    active: SharedScene,
    /// The scene that the file gives, or that was tried last.
    saved: usize,
}

impl State {
    /// Makes `setup` start with the scene that was saved in `dir`, if there is
    /// one. `None` if the setup does not ask for it. The text explains why the
    /// saved scene is not used.
    pub fn resume(
        dir: &Path,
        setup: &mut Setup,
        active: &SharedScene,
    ) -> Option<(Self, Option<String>)> {
        let start = setup.start.filter(|_| setup.resume)?;
        let file = dir.join("state.toml");
        let found = match fs::read_to_string(&file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(start),
            Err(error) => Err(error.to_string()),
            Ok(text) => config::saved_scene(&text).and_then(|name| {
                let position = setup.scenes.iter().position(|scene| *scene == name);
                position.ok_or_else(|| format!("unknown scene `{name}`"))
            }),
        };
        let (scene, problem) = match found {
            Ok(scene) => (scene, None),
            Err(reason) => {
                let first = &setup.scenes[start];
                let problem = format!("{}: {reason}: starting with `{first}`", file.display());
                (start, Some(problem))
            }
        };
        setup.start = Some(scene);
        active.store(scene, Ordering::Relaxed);
        let state = Self {
            saved: scene,
            ..Self::follow(dir, setup, active)?
        };
        Some((state, problem))
    }

    /// Saves the scene of a setup that goes on from another one, starting with
    /// the one that is active now. `None` if the setup does not ask for it.
    pub fn follow(dir: &Path, setup: &Setup, active: &SharedScene) -> Option<Self> {
        setup.start.filter(|_| setup.resume)?;
        Some(Self {
            file: dir.join("state.toml"),
            scenes: setup.scenes.clone(),
            active: Arc::clone(active),
            // Another scene may have the same place now.
            saved: usize::MAX,
        })
    }

    /// Writes the file if the scene has changed. After an error, waits for the
    /// next change.
    pub fn save(&mut self) -> Result<(), String> {
        let scene = self.active.load(Ordering::Relaxed);
        if scene == self.saved {
            return Ok(());
        }
        self.saved = scene;
        // What JSON escapes, TOML reads in the same way.
        let name = serde_json::Value::from(self.scenes[scene].as_str());
        let text = format!(
            "# Written by MidiWeaver for `resume`. Without this file, it starts with `start`.\nscene = {name}\n"
        );
        replace(&self.file, &text).map_err(|error| {
            format!(
                "{}: cannot save the active scene: {error}",
                self.file.display()
            )
        })
    }
}

/// Leaves the old or the new content, even if the power fails.
fn replace(file: &Path, text: &str) -> io::Result<()> {
    let temporary = file.with_extension("tmp");
    let mut new = File::create(&temporary)?;
    new.write_all(text.as_bytes())?;
    new.sync_all()?;
    fs::rename(&temporary, file)?;
    // An empty parent is the current folder.
    let dir = file.parent().filter(|dir| *dir != Path::new(""));
    File::open(dir.unwrap_or(Path::new(".")))?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty folder. `name` must be unique, because tests run in parallel.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("midiweaver-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn setup() -> Setup {
        Setup {
            scenes: vec!["verse".into(), "a \"loud\"\nchorus é".into()],
            start: Some(0),
            resume: true,
            ..Setup::default()
        }
    }

    #[test]
    fn the_last_scene_is_found_again() {
        let dir = folder("resume");
        let active = SharedScene::default();
        let mut first = setup();
        let (mut state, problem) = State::resume(&dir, &mut first, &active).unwrap();
        assert_eq!((first.start, problem), (Some(0), None));
        // Nothing to write yet.
        state.save().unwrap();
        assert!(!dir.join("state.toml").exists());

        for scene in [1, 0, 1] {
            active.store(scene, Ordering::Relaxed);
            state.save().unwrap();
            let mut next = setup();
            let (_, problem) = State::resume(&dir, &mut next, &SharedScene::default()).unwrap();
            assert_eq!((next.start, problem), (Some(scene), None));
        }
        let files = fs::read_dir(&dir).unwrap().count();
        assert_eq!(files, 1, "no temporary file is left");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_wrong_file_is_explained() {
        let dir = folder("wrong");
        let active = SharedScene::default();
        for (text, expected) in [
            ("scene = \"bridge\"", "unknown scene `bridge`"),
            ("", "missing field `scene`"),
            ("scene = 1", "invalid type: integer `1`, expected a string"),
        ] {
            fs::write(dir.join("state.toml"), text).unwrap();
            let mut setup = setup();
            let (_, problem) = State::resume(&dir, &mut setup, &active).unwrap();
            assert_eq!(setup.start, Some(0));
            let file = dir.join("state.toml");
            let expected = format!("{}: {expected}: starting with `verse`", file.display());
            assert_eq!(problem, Some(expected));
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failure_is_reported_once_for_each_change() {
        let dir = folder("failure");
        let active = SharedScene::default();
        let mut setup = setup();
        let (mut state, _) = State::resume(&dir, &mut setup, &active).unwrap();
        // Works for root as well, unlike the rights of the folder.
        fs::remove_dir_all(&dir).unwrap();
        active.store(1, Ordering::Relaxed);
        let error = state.save().unwrap_err();
        assert!(error.contains("cannot save the active scene"), "{error}");
        assert_eq!(state.save(), Ok(()));
    }

    #[test]
    fn only_on_request() {
        let mut setup = Setup {
            resume: false,
            ..setup()
        };
        assert!(State::resume(Path::new("."), &mut setup, &SharedScene::default()).is_none());
    }
}
