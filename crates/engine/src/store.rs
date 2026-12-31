//! Changes the files of a configuration. The previous versions stay in the
//! folder `history`, and a power cut leaves all the old files or all the new
//! ones.
//!
//! New files are first written in `history/pending.tmp`. Once complete, this
//! folder becomes `history/pending`: from there on, the change is done, even if
//! the files are only put in place at the next start.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use midiweaver_core::config::{self, Changes, Config};

/// The names of the files to remove, one on each line, in `pending`.
const REMOVED: &str = "removed";

/// What someone has read of some files, or `None` for a missing one.
pub type Seen = BTreeMap<String, Option<String>>;

/// Files with their content, or `None` for those to remove.
type Files = BTreeMap<String, Option<Vec<u8>>>;

/// A folder that nothing else changes in the meantime.
pub struct Folder {
    dir: PathBuf,
    /// Unlocked when it is closed.
    _lock: File,
}

/// What a change has replaced.
#[derive(Debug)]
pub struct Replaced(Vec<Old>);

#[derive(Debug)]
struct Old {
    file: String,
    content: Option<Vec<u8>>,
    /// Where it is kept, relative to the folder.
    version: Option<String>,
    is_removed: bool,
}

/// A file that the engine reads.
pub fn is_configuration(file: &str) -> bool {
    let patch = |file: &str| {
        let name = file.strip_prefix("patches/")?.strip_suffix(".toml")?;
        let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        (!name.is_empty() && name.chars().all(allowed)).then_some(())
    };
    matches!(file, "hardware.toml" | "setup.toml") || patch(file).is_some()
}

/// Nothing else is ever written.
pub fn check_name(file: &str) -> Result<(), String> {
    if is_configuration(file) {
        return Ok(());
    }
    Err(format!(
        "`{file}` cannot be written: only hardware.toml, setup.toml and patches/<name>.toml"
    ))
}

/// Completes a change that a power cut has interrupted.
pub fn recover(dir: &Path) -> Result<(), String> {
    if dir.join("history/pending").exists() {
        Folder::lock(dir)?;
    }
    Ok(())
}

/// Makes these changes if the whole configuration is then valid, and if `accept`
/// agrees once the files are in place. Otherwise, the previous files come back.
pub fn apply<T>(
    dir: &Path,
    changes: &Changes,
    seen: &Seen,
    accept: impl FnOnce() -> Result<T, String>,
) -> Result<(Replaced, Config, T), String> {
    let folder = Folder::lock(dir)?;
    folder.check(changes, seen)?;
    let config = config::load_changed(dir, changes).map_err(|errors| {
        let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
        errors.join("\n")
    })?;
    let replaced = folder.replace(changes)?;
    match accept() {
        Ok(accepted) => Ok((replaced, config, accepted)),
        Err(error) => Err(match folder.undo(replaced) {
            Ok(()) => format!("{error}\nthe previous files are back"),
            Err(undo) => format!("{error}\nthe previous files are not back: {undo}"),
        }),
    }
}

impl Folder {
    /// Waits until nothing else changes `dir`, which is created if needed.
    pub fn lock(dir: &Path) -> Result<Self, String> {
        let lock = || {
            let history = dir.join("history");
            if !history.exists() {
                fs::create_dir_all(&history)?;
                sync(dir)?;
            }
            let lock = File::create(history.join("lock"))?;
            lock.lock()?;
            complete(dir)?;
            Ok(lock)
        };
        Ok(Self {
            _lock: lock().map_err(|error| failed(dir, &error))?,
            dir: dir.into(),
        })
    }

    /// Refuses to change a file that is no longer as it was `seen`.
    pub fn check(&self, changes: &Changes, seen: &Seen) -> Result<(), String> {
        for (file, new) in changes {
            if let Some(seen) = seen.get(file) {
                let current = self.read(file).map_err(|error| failed(&self.dir, &error))?;
                let is = |text: &Option<String>| {
                    current.as_deref() == text.as_deref().map(str::as_bytes)
                };
                if !is(seen) && !is(new) {
                    return Err(format!(
                        "{file} has changed since it was read: read it again"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Makes these changes, whatever the files say.
    pub fn replace(&self, changes: &Changes) -> Result<Replaced, String> {
        let mut replaced = Replaced(Vec::new());
        let mut files = Files::new();
        let mut replace = || {
            for (file, new) in changes {
                let new = new.as_ref().map(|text| text.clone().into_bytes());
                let content = self.read(file)?;
                if content == new {
                    continue;
                }
                replaced.0.push(Old {
                    file: file.clone(),
                    version: None,
                    is_removed: new.is_none(),
                    content,
                });
                files.insert(file.clone(), new);
            }
            for old in &mut replaced.0 {
                if let Some(content) = &old.content {
                    let version = self.free_version(&old.file)?;
                    old.version = Some(version.clone());
                    self.write(&version, content)?;
                }
            }
            self.commit(&files)
        };
        let result: io::Result<()> = replace();
        result.map_err(|error| {
            if !self.dir.join("history/pending").exists() {
                self.forget(&replaced);
            }
            failed(&self.dir, &error)
        })?;
        Ok(replaced)
    }

    /// Puts the previous files back.
    pub fn undo(&self, replaced: Replaced) -> Result<(), String> {
        let old = replaced.0.iter();
        let files = old.map(|old| (old.file.clone(), old.content.clone()));
        self.commit(&files.collect())
            .map_err(|error| failed(&self.dir, &error))?;
        // They are the files themselves again.
        self.forget(&replaced);
        Ok(())
    }

    fn forget(&self, replaced: &Replaced) {
        for version in replaced.0.iter().filter_map(|old| old.version.as_ref()) {
            let _ = fs::remove_file(self.dir.join(version));
        }
    }

    fn read(&self, file: &str) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.dir.join(file)) {
            Ok(content) => Ok(Some(content)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// `history/<file>.<number>`, after all those that exist.
    fn free_version(&self, file: &str) -> io::Result<String> {
        let first = format!("history/{file}.");
        let (folder, name) = first.rsplit_once('/').unwrap_or_default();
        let mut last: u64 = 0;
        match fs::read_dir(self.dir.join(folder)) {
            Ok(entries) => {
                for entry in entries {
                    let entry = entry?.file_name();
                    let number = entry.to_str().and_then(|entry| entry.strip_prefix(name));
                    let number = number.and_then(|number| number.parse().ok());
                    last = last.max(number.unwrap_or(0));
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        Ok(format!("{first}{}", last.saturating_add(1)))
    }

    /// Writes a new file, and the folder around it if needed.
    fn write(&self, file: &str, content: &[u8]) -> io::Result<()> {
        let path = self.dir.join(file);
        let folder = parent(&path);
        fs::create_dir_all(folder)?;
        let mut new = File::create(&path)?;
        new.write_all(content)?;
        new.sync_all()?;
        sync(folder)
    }

    /// Everything or nothing.
    fn commit(&self, files: &Files) -> io::Result<()> {
        if files.is_empty() {
            return Ok(());
        }
        self.prepare(files)?;
        let history = self.dir.join("history");
        fs::rename(history.join("pending.tmp"), history.join("pending"))?;
        sync(&history)?;
        complete(&self.dir)
    }

    fn prepare(&self, files: &Files) -> io::Result<()> {
        let new = self.dir.join("history/pending.tmp");
        match fs::remove_dir_all(&new) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => fs::create_dir(&new)?,
        }
        let mut removed = String::new();
        for (file, content) in files {
            // Nothing must fail once the change is done.
            fs::create_dir_all(parent(&self.dir.join(file)))?;
            match content {
                Some(content) => self.write(&format!("history/pending.tmp/{file}"), content)?,
                None => removed.extend([file, "\n"]),
            }
        }
        self.write(
            &format!("history/pending.tmp/{REMOVED}"),
            removed.as_bytes(),
        )?;
        sync(&self.dir.join("history"))
    }
}

/// Puts the files of `history/pending` in place, if there are some.
fn complete(dir: &Path) -> io::Result<()> {
    let pending = dir.join("history/pending");
    if !pending.exists() {
        return Ok(());
    }
    let removed = pending.join(REMOVED);
    match fs::read_to_string(&removed) {
        Ok(files) => {
            for file in files.lines() {
                match fs::remove_file(dir.join(file)) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                    _ => {}
                }
            }
            fs::remove_file(removed)?;
        }
        // It was already done.
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    for folder in ["patches", ""] {
        let from = pending.join(folder);
        let to = dir.join(folder);
        if !from.exists() {
            continue;
        }
        for file in fs::read_dir(&from)? {
            let file = file?;
            if file.file_type()?.is_file() {
                fs::rename(file.path(), to.join(file.file_name()))?;
            }
        }
    }
    for folder in [dir.to_owned(), dir.join("patches")] {
        if folder.exists() {
            sync(&folder)?;
        }
    }
    fs::remove_dir_all(&pending)?;
    sync(&dir.join("history"))
}

/// Replaces one file, which is not a part of the configuration. Leaves the old
/// or the new content, even if the power fails.
pub fn replace(file: &Path, text: &str) -> io::Result<()> {
    let temporary = file.with_extension("tmp");
    let mut new = File::create(&temporary)?;
    new.write_all(text.as_bytes())?;
    new.sync_all()?;
    fs::rename(&temporary, file)?;
    sync(parent(file))
}

/// Makes sure that the names of the files of a folder are written.
fn sync(folder: &Path) -> io::Result<()> {
    File::open(if folder == Path::new("") {
        Path::new(".")
    } else {
        folder
    })?
    .sync_all()
}

fn parent(file: &Path) -> &Path {
    file.parent().unwrap_or(Path::new(""))
}

fn failed(dir: &Path, error: &io::Error) -> String {
    format!("cannot write in {}: {error}", dir.display())
}

impl Replaced {
    /// What has changed, for people.
    pub fn lines(&self) -> Vec<String> {
        let lines = self.0.iter().map(|old| {
            let done = match (&old.content, old.is_removed) {
                (None, _) => "created",
                (_, true) => "removed",
                _ => "replaced",
            };
            let version = old.version.as_ref();
            let version = version.map(|version| format!(", its previous version is {version}"));
            format!("{} is {done}{}", old.file, version.unwrap_or_default())
        });
        lines.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::copy;

    fn changes(files: &[(&str, Option<&str>)]) -> Changes {
        let files = files.iter();
        files
            .map(|(file, text)| ((*file).to_owned(), text.map(str::to_owned)))
            .collect()
    }

    /// Every file except the lock, with its content.
    fn files(dir: &Path) -> BTreeMap<String, String> {
        fn list(dir: &Path, folder: &str, files: &mut BTreeMap<String, String>) {
            for entry in fs::read_dir(dir.join(folder)).unwrap() {
                let entry = entry.unwrap();
                let name = format!("{folder}{}", entry.file_name().to_str().unwrap());
                if entry.path().is_dir() {
                    list(dir, &format!("{name}/"), files);
                } else if name != "history/lock" {
                    files.insert(name, fs::read_to_string(entry.path()).unwrap());
                }
            }
        }
        let mut found = BTreeMap::new();
        list(dir, "", &mut found);
        found
    }

    /// Valid changes of `03-chord`: one file of each kind.
    fn valid(dir: &Path) -> Changes {
        let read = |file: &str| fs::read_to_string(dir.join(file)).unwrap();
        let setup = read("setup.toml").replace("\"chord\"", "\"other\"");
        assert!(setup.contains("\"other\""));
        changes(&[
            ("setup.toml", Some(&setup)),
            ("patches/chord.toml", None),
            ("patches/other.toml", Some(&read("patches/chord.toml"))),
        ])
    }

    #[test]
    fn valid_changes_are_made_and_the_old_files_kept() {
        let dir = copy("03-chord", "store-valid");
        let before = files(&dir);
        let new = valid(&dir);
        let (replaced, _, seen) = apply(&dir, &new, &Seen::new(), || Ok(files(&dir))).unwrap();
        assert_eq!(
            replaced.lines(),
            [
                "patches/chord.toml is removed, its previous version is history/patches/chord.toml.1",
                "patches/other.toml is created",
                "setup.toml is replaced, its previous version is history/setup.toml.1",
            ]
        );
        let after = files(&dir);
        // Everything is in place when the engine reads it.
        assert_eq!(seen, after);
        assert_eq!(after["history/setup.toml.1"], before["setup.toml"]);
        assert_eq!(after["setup.toml"], *new["setup.toml"].as_ref().unwrap());
        assert_eq!(after["hardware.toml"], before["hardware.toml"]);
        assert!(!after.contains_key("patches/chord.toml"));
        assert_eq!(after.len(), 5, "{after:?}");

        // Nothing changes the second time.
        let (replaced, ..) = apply(&dir, &new, &Seen::new(), || Ok(())).unwrap();
        assert!(replaced.lines().is_empty());
        assert_eq!(files(&dir), after);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_changes_without_agreement() {
        let dir = copy("03-chord", "store-undo");
        let before = files(&dir);
        let refuse = || Err::<(), _>("no such device".to_owned());
        let error = apply(&dir, &valid(&dir), &Seen::new(), refuse).unwrap_err();
        assert_eq!(error, "no such device\nthe previous files are back");
        assert_eq!(files(&dir), before);

        let wrong = changes(&[("setup.toml", Some("start = 1\n"))]);
        let never = || -> Result<(), String> { panic!("it is not valid") };
        let error = apply(&dir, &wrong, &Seen::new(), never).unwrap_err();
        assert!(error.contains("setup.toml:1: "), "{error}");
        assert_eq!(files(&dir), before);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_changed_by_someone_else_is_not_replaced() {
        let dir = copy("03-chord", "store-seen");
        let new = valid(&dir);
        let seen = |file: &str, text: Option<&str>| changes(&[(file, text)]);
        let current = fs::read_to_string(dir.join("setup.toml")).unwrap();
        for (seen, is_accepted) in [
            (seen("setup.toml", Some("older")), false),
            (seen("setup.toml", None), false),
            (seen("patches/other.toml", Some("removed since")), false),
            (seen("hardware.toml", Some("not concerned")), true),
            (seen("setup.toml", Some(&current)), true),
        ] {
            let folder = Folder::lock(&dir).unwrap();
            assert_eq!(folder.check(&new, &seen).is_ok(), is_accepted, "{seen:?}");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_power_cut_leaves_the_old_or_the_new_files() {
        let dir = copy("03-chord", "store-power");
        let new: Files = valid(&dir)
            .into_iter()
            .map(|(file, text)| (file, text.map(String::into_bytes)))
            .collect();
        let before = files(&dir);
        let folder = Folder::lock(&dir).unwrap();
        folder.prepare(&new).unwrap();
        drop(folder);
        // The new files are not all there, for all that is known.
        recover(&dir).unwrap();
        let mut after = files(&dir);
        after.retain(|file, _| !file.starts_with("history/pending.tmp/"));
        assert_eq!(after, before);

        let mut expected = before.clone();
        expected.remove("patches/chord.toml");
        for (file, text) in &new {
            if let Some(text) = text {
                expected.insert(file.clone(), String::from_utf8(text.clone()).unwrap());
            }
        }
        let pending = dir.join("history/pending");
        let steps: [&dyn Fn(); 4] = [
            &|| fs::remove_file(dir.join("patches/chord.toml")).unwrap(),
            &|| fs::remove_file(pending.join(REMOVED)).unwrap(),
            &|| {
                let file = "patches/other.toml";
                fs::rename(pending.join(file), dir.join(file)).unwrap();
            },
            &|| fs::rename(pending.join("setup.toml"), dir.join("setup.toml")).unwrap(),
        ];
        for done in 0..=steps.len() {
            for file in files(&dir).keys() {
                fs::remove_file(dir.join(file)).unwrap();
            }
            for (file, text) in &before {
                fs::write(dir.join(file), text).unwrap();
            }
            let folder = Folder::lock(&dir).unwrap();
            folder.prepare(&new).unwrap();
            drop(folder);
            fs::rename(dir.join("history/pending.tmp"), &pending).unwrap();
            steps[..done].iter().for_each(|step| step());
            recover(&dir).unwrap();
            assert_eq!(files(&dir), expected, "after {done} steps");
            assert!(!pending.exists());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn versions_are_numbered_after_the_last_one() {
        let dir = copy("03-chord", "store-versions");
        for file in [
            "setup.toml.9",
            "setup.toml.12",
            "setup.toml.old",
            "other.13",
        ] {
            fs::create_dir_all(dir.join("history")).unwrap();
            fs::write(dir.join("history").join(file), "").unwrap();
        }
        let folder = Folder::lock(&dir).unwrap();
        let replaced = folder.replace(&changes(&[("setup.toml", Some("wrong"))]));
        assert_eq!(
            replaced.unwrap().lines(),
            ["setup.toml is replaced, its previous version is history/setup.toml.13"]
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_folder_that_cannot_be_written_is_left_alone() {
        let dir = copy("03-chord", "store-broken");
        // `patches` cannot be made.
        fs::remove_dir_all(dir.join("patches")).unwrap();
        fs::write(dir.join("patches"), "a file").unwrap();
        let before = files(&dir);
        let folder = Folder::lock(&dir).unwrap();
        let new = changes(&[("setup.toml", Some("new")), ("patches/a.toml", Some("new"))]);
        assert!(folder.replace(&new).is_err());
        drop(folder);
        recover(&dir).unwrap();
        let mut after = files(&dir);
        after.retain(|file, _| !file.starts_with("history/pending.tmp/"));
        assert_eq!(after, before);
        fs::remove_dir_all(dir).unwrap();
    }
}
