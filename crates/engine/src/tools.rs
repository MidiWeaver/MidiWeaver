//! What an assistant can do. Most tools run a command of this same program in
//! a process of its own, so that a failure does not stop the server.

use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use midiweaver_core::config::Changes;
use rustix::process::{Pid, Signal, kill_process};
use serde_json::{Map, Value, json};

use crate::control;
use crate::store::{self, Folder, Seen};

/// Where the package installs `docs` and `examples`.
const INSTALLED: &str = "/usr/share/doc/midiweaver";
const MAX_SECONDS: u64 = 60;
const DEFAULT_SECONDS: u64 = 10;
/// What a command may take in addition to the time it was given, before it is
/// killed.
const GRACE: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(20);
/// The time for `run` to connect the devices, before anything is sent to it.
const SETTLE: Duration = Duration::from_secs(1);
/// The lines kept from the beginning and from the end of an output.
const FIRST: usize = 100;
const LAST: usize = 200;

type Arguments = Map<String, Value>;

pub struct Tools {
    /// This program.
    program: PathBuf,
    /// The configuration.
    dir: PathBuf,
    installed: PathBuf,
    /// The files as the assistant knows them.
    seen: Mutex<Seen>,
}

impl Tools {
    pub fn new(program: PathBuf, dir: &Path) -> Self {
        Self {
            program,
            dir: dir.into(),
            installed: INSTALLED.into(),
            seen: Mutex::default(),
        }
    }

    pub fn has(name: &str) -> bool {
        let tools = Self::list();
        let mut tools = tools.as_array().into_iter().flatten();
        tools.any(|tool| tool["name"] == name)
    }

    pub fn list() -> Value {
        let seconds = json!({
            "type": "integer", "minimum": 1, "maximum": MAX_SECONDS,
            "description": format!("How long, {DEFAULT_SECONDS} by default."),
        });
        let to = json!({
            "type": "string",
            "description": "A part of the name of an output of `ports`, or a serial port such as ttyAMA0 for a DIN output. `Midi Through` is a virtual port: what is sent to it comes back as an input.",
        });
        let message = json!({
            "type": "string",
            "description": "`note <channel> <note> <velocity>` (released after half a second), `cc <channel> <number> <value>`, `program <channel> <number>`, `pitchbend <channel> <-8192..8191>` or `aftertouch <channel> <value>`. Channels are 1..16.",
        });
        let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
            json!({
                "name": name,
                "description": description,
                "inputSchema": {
                    "type": "object",
                    "properties": properties,
                    "required": required,
                    "additionalProperties": false,
                },
                "annotations": {
                    "readOnlyHint": !matches!(name, "send" | "write" | "apply" | "try" | "scene" | "panic" | "reload"),
                    "destructiveHint": false,
                    "openWorldHint": false,
                },
            })
        };
        json!([
            tool(
                "ports",
                "Lists the MIDI devices connected to the Pi, with the keys that identify them in hardware.toml.",
                json!({}),
                &[],
            ),
            tool(
                "monitor",
                "Listens, then returns what was received. Tell the person what to play, turn or press before calling it. Each control comes with the line that names it in hardware.toml. With `configured`, it ends with advice on `deadband`, for which the potentiometers must not be touched during the last 5 seconds, and on `debounce_ms`.",
                json!({
                    "seconds": seconds,
                    "configured": {
                        "type": "boolean",
                        "description": "true: the inputs of hardware.toml under their names, with the potentiometers and switches. false, the default: every MIDI device.",
                    },
                }),
                &[],
            ),
            tool(
                "send",
                "Sends one MIDI message to a device. It can make an instrument sound.",
                json!({ "to": to, "message": message }),
                &["to", "message"],
            ),
            tool(
                "status",
                "Shows whether MidiWeaver is running, with which configuration folder, the active scene and the devices that are connected.",
                json!({}),
                &[],
            ),
            tool(
                "scene",
                "Changes the scene of the MidiWeaver that is running, as its button would. `status` gives the names.",
                json!({ "name": { "type": "string" } }),
                &["name"],
            ),
            tool(
                "panic",
                "Releases every note of the MidiWeaver that is running, when one keeps sounding.",
                json!({}),
                &[],
            ),
            tool(
                "reload",
                "Makes the MidiWeaver that is running read its configuration folder again, without stopping. Held notes are released; the scene and the positions of the controls are kept. With errors in the files, it goes on as before and gives them.",
                json!({}),
                &[],
            ),
            tool(
                "read",
                "Reads a file: hardware.toml, setup.toml or patches/<name>.toml of the configuration, one of its previous versions in history/, or a page of docs/ or examples/. Without `file`, lists what can be read.",
                json!({ "file": { "type": "string" } }),
                &[],
            ),
            tool(
                "write",
                "Replaces hardware.toml, setup.toml or patches/<name>.toml of the configuration, or creates it, then checks the whole configuration. The previous version is kept in history/.",
                json!({
                    "file": { "type": "string" },
                    "content": { "type": "string", "description": "The whole new content." },
                }),
                &["file", "content"],
            ),
            tool(
                "apply",
                "Changes several files of the configuration at once, then makes the MidiWeaver that runs this folder use them. If the whole configuration is not valid, or if its devices cannot be opened, nothing changes. The previous versions are kept in history/.",
                json!({
                    "files": {
                        "type": "object",
                        "description": "The whole new content of each file, or null to remove it: hardware.toml, setup.toml or patches/<name>.toml.",
                        "additionalProperties": { "type": ["string", "null"] },
                    },
                }),
                &["files"],
            ),
            tool(
                "check",
                "Checks the configuration, and gives each problem with its file and line.",
                json!({}),
                &[],
            ),
            tool(
                "try",
                "Runs the configuration for a while, then stops it, releases every note and returns the log of what was received (`in`) and sent (`out`). Instruments can sound. It fails if the configuration is already running elsewhere and uses switches.",
                json!({
                    "seconds": seconds,
                    "send": {
                        "type": "array",
                        "description": "Messages to send one after the other once it runs, to test without a person. To replace a keyboard, its input must have device = \"Midi Through\".",
                        "items": {
                            "type": "object",
                            "properties": { "to": to, "message": message },
                            "required": ["to", "message"],
                            "additionalProperties": false,
                        },
                    },
                }),
                &[],
            ),
        ])
    }

    /// Runs a tool until it ends or until `cancel` is set. Both results are for
    /// the assistant to read.
    pub fn call(
        &self,
        name: &str,
        arguments: &Arguments,
        cancel: &AtomicBool,
    ) -> Result<String, String> {
        let seconds = seconds(arguments)?;
        let limit = Duration::from_secs(seconds);
        let time = seconds.to_string();
        match name {
            "ports" => run(self.command(&["ports"]), Duration::ZERO, cancel),
            "check" => self.check(cancel),
            "monitor" => {
                let mut command = self.command(&["monitor", "--for", &time]);
                if arguments.get("configured") == Some(&Value::Bool(true)) {
                    command.arg(&self.dir);
                }
                run(command, limit, cancel)
            }
            "send" => run(self.send(arguments)?, Duration::ZERO, cancel),
            "status" | "panic" | "reload" => run(self.command(&[name]), Duration::ZERO, cancel),
            "scene" => {
                let command = self.command(&[name, text(arguments, "name")?]);
                run(command, Duration::ZERO, cancel)
            }
            "try" => {
                let messages = match arguments.get("send") {
                    None => Vec::new(),
                    Some(messages) => {
                        let messages = messages.as_array().ok_or("`send` must be a list")?;
                        let commands = messages.iter().map(|message| {
                            self.send(message.as_object().ok_or("`send` must hold objects")?)
                        });
                        commands.collect::<Result<_, String>>()?
                    }
                };
                let mut command = self.command(&["run", "--log-events", "--for", &time]);
                command.arg(&self.dir);
                run_with(command, limit, cancel, messages)
            }
            "read" => match arguments.get("file") {
                None => Ok(self.files().join("\n")),
                Some(_) => {
                    let file = text(arguments, "file")?;
                    let path = self.readable(file).ok_or_else(|| {
                        format!("`{file}` cannot be read: call `read` without a file to list those that can")
                    })?;
                    let content = fs::read_to_string(path);
                    let content = content.map_err(|error| format!("{file}: {error}"))?;
                    if is_configuration(file) {
                        self.seen().insert(file.into(), Some(content.clone()));
                    }
                    Ok(content)
                }
            },
            "write" => {
                let file = text(arguments, "file")?;
                let saved = self.write(file, text(arguments, "content")?)?;
                let checked = self.check(cancel).unwrap_or_else(|problems| problems);
                Ok(format!("{saved}\n{checked}"))
            }
            "apply" => self.apply(arguments),
            _ => Err(format!("unknown tool `{name}`")),
        }
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(&self.program);
        command.args(arguments);
        command
    }

    fn check(&self, cancel: &AtomicBool) -> Result<String, String> {
        let mut command = self.command(&["check"]);
        command.arg(&self.dir);
        run(command, Duration::ZERO, cancel)
    }

    fn send(&self, arguments: &Arguments) -> Result<Command, String> {
        let mut command = self.command(&["send", text(arguments, "to")?]);
        command.args(text(arguments, "message")?.split_whitespace());
        Ok(command)
    }

    /// Everything that `read` accepts.
    fn files(&self) -> Vec<String> {
        let mut files = Vec::new();
        for (root, folders) in [
            (&self.dir, &["", "patches", "history"][..]),
            (&self.installed, &["docs", "examples"]),
        ] {
            for folder in folders {
                list(root, Path::new(folder), &mut files);
            }
        }
        files.retain(|file| self.readable(file).is_some());
        files.sort();
        files.dedup();
        files
    }

    /// Where the file is, if it is one that the assistant may read.
    fn readable(&self, file: &str) -> Option<PathBuf> {
        if is_configuration(file) {
            return Some(self.dir.join(file));
        }
        let path = Path::new(file);
        // Nothing such as `..` can lead out of the folder.
        if !path.components().all(|c| matches!(c, Component::Normal(_))) {
            return None;
        }
        let known = |kinds: &[&str]| {
            path.extension()
                .is_some_and(|e| kinds.iter().any(|k| e == *k))
        };
        if let Ok(version) = path.strip_prefix("history") {
            let original = version.to_str()?.rsplit_once('.')?.0;
            return is_configuration(original).then(|| self.dir.join(path));
        }
        let installed = path.starts_with("docs") || path.starts_with("examples");
        (installed && known(&["md", "toml"])).then(|| self.installed.join(path))
    }

    /// Returns what happened to the previous version.
    fn write(&self, file: &str, content: &str) -> Result<String, String> {
        let changes = Changes::from([(file.to_owned(), Some(content.to_owned()))]);
        check_names(&changes)?;
        let folder = Folder::lock(&self.dir)?;
        folder.check(&changes, &self.seen())?;
        let replaced = folder.replace(&changes)?;
        self.seen().extend(changes);
        let line = replaced.lines().pop();
        Ok(line.unwrap_or_else(|| format!("{file} is unchanged")))
    }

    fn apply(&self, arguments: &Arguments) -> Result<String, String> {
        let files = arguments.get("files").and_then(Value::as_object);
        let files = files.ok_or("`files` must be an object")?;
        let changes = files.iter().map(|(file, content)| {
            let content = match content {
                Value::Null => None,
                Value::String(text) => Some(text.clone()),
                _ => return Err(format!("{file}: expected a text, or null")),
            };
            Ok((file.clone(), content))
        });
        let changes: Changes = changes.collect::<Result<_, String>>()?;
        check_names(&changes)?;
        let seen = self.seen().clone();
        let reload = || control::reload_folder(&self.dir);
        let (replaced, config, reloaded) = store::apply(&self.dir, &changes, &seen, reload)?;
        self.seen().extend(changes);
        let mut lines = replaced.lines();
        if lines.is_empty() {
            lines.push("no file changes".into());
        }
        let warnings = config.warnings.iter();
        lines.extend(warnings.map(|warning| format!("warning: {warning}")));
        lines.push(match reloaded {
            Some(_) => "MidiWeaver runs this configuration now".into(),
            None => "MidiWeaver is not running this folder".into(),
        });
        Ok(lines.join("\n"))
    }

    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn check_names(changes: &Changes) -> Result<(), String> {
    match changes.keys().find(|file| !is_configuration(file)) {
        Some(file) => Err(format!(
            "`{file}` cannot be written: only hardware.toml, setup.toml and patches/<name>.toml"
        )),
        None => Ok(()),
    }
}

/// A file that the engine reads.
fn is_configuration(file: &str) -> bool {
    let patch = |file: &str| {
        let name = file.strip_prefix("patches/")?.strip_suffix(".toml")?;
        let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        (!name.is_empty() && name.chars().all(allowed)).then_some(())
    };
    matches!(file, "hardware.toml" | "setup.toml") || patch(file).is_some()
}

/// Adds the files of `root`/`folder`. The subfolders of the configuration
/// itself are not followed: they are listed by name.
fn list(root: &Path, folder: &Path, files: &mut Vec<String>) {
    for entry in fs::read_dir(root.join(folder))
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = folder.join(entry.file_name());
        let kind = entry.file_type();
        if kind.as_ref().is_ok_and(fs::FileType::is_dir) {
            if folder != Path::new("") {
                list(root, &name, files);
            }
        } else if let Some(name) = name.to_str() {
            files.push(name.into());
        }
    }
}

fn text<'a>(arguments: &'a Arguments, key: &str) -> Result<&'a str, String> {
    let value = arguments.get(key).and_then(Value::as_str);
    value.ok_or_else(|| format!("`{key}` must be a text"))
}

fn seconds(arguments: &Arguments) -> Result<u64, String> {
    match arguments.get("seconds") {
        None => Ok(DEFAULT_SECONDS),
        Some(value) => value
            .as_u64()
            .filter(|seconds| (1..=MAX_SECONDS).contains(seconds))
            .ok_or_else(|| format!("`seconds` must be from 1 to {MAX_SECONDS}")),
    }
}

/// The lines that a process prints. A long output loses its middle.
#[derive(Default)]
struct Output {
    first: Vec<String>,
    last: VecDeque<String>,
    lost: usize,
}

impl Output {
    fn push(&mut self, line: String) {
        if self.first.len() < FIRST {
            self.first.push(line);
            return;
        }
        if self.last.len() == LAST {
            self.last.pop_front();
            self.lost += 1;
        }
        self.last.push_back(line);
    }

    fn text(self) -> String {
        let lost = (self.lost > 0).then(|| format!("... {} lines left out ...", self.lost));
        let lines: Vec<String> = self
            .first
            .into_iter()
            .chain(lost)
            .chain(self.last)
            .collect();
        lines.join("\n")
    }
}

/// Runs a command that should not take longer than `limit`, and returns what it
/// printed: as an error if it failed.
fn run(command: Command, limit: Duration, cancel: &AtomicBool) -> Result<String, String> {
    run_with(command, limit, cancel, Vec::new())
}

/// Also runs `meanwhile`, one after the other, once the first command is ready.
fn run_with(
    mut command: Command,
    limit: Duration,
    cancel: &AtomicBool,
    meanwhile: Vec<Command>,
) -> Result<String, String> {
    let output = Mutex::default();
    let succeeded = thread::scope(|scope| {
        let mut main = start(&mut command, &output, scope)?;
        let begun = Instant::now();
        let mut meanwhile = meanwhile.into_iter();
        let mut other: Option<Child> = None;
        let mut interrupted = false;
        let status = loop {
            if let Some(status) = main.try_wait().map_err(|error| error.to_string())? {
                break status;
            }
            if cancel.load(Ordering::Relaxed) && !interrupted {
                interrupted = true;
                interrupt(&main);
            }
            if begun.elapsed() > limit + GRACE {
                let _ = main.kill();
            }
            // Once a message is sent, the next one.
            if let Some(child) = &mut other
                && !matches!(child.try_wait(), Ok(None))
            {
                other = None;
            }
            if other.is_none()
                && !interrupted
                && begun.elapsed() >= SETTLE
                && let Some(mut next) = meanwhile.next()
            {
                other = Some(start(&mut next, &output, scope)?);
            }
            thread::sleep(POLL);
        };
        if let Some(mut child) = other {
            let _ = child.wait();
        }
        Ok::<bool, String>(status.success())
    })?;
    let output: Output = output.into_inner().unwrap_or_else(PoisonError::into_inner);
    let text = output.text();
    if succeeded { Ok(text) } else { Err(text) }
}

/// Starts a command whose output goes to `output`, line by line.
fn start<'scope, 'env>(
    command: &mut Command,
    output: &'env Mutex<Output>,
    scope: &'scope thread::Scope<'scope, 'env>,
) -> Result<Child, String> {
    let mut child = command
        // The input and the output of the server belong to the protocol.
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run midiweaver: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>);
    let stderr = child
        .stderr
        .take()
        .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>);
    for pipe in [stdout, stderr].into_iter().flatten() {
        scope.spawn(move || {
            for line in BufReader::new(pipe).split(b'\n').map_while(Result::ok) {
                let line = String::from_utf8_lossy(&line).into_owned();
                let mut output = output.lock().unwrap_or_else(PoisonError::into_inner);
                output.push(line);
            }
        });
    }
    Ok(child)
}

/// Like Ctrl-C: the command releases its notes before it ends.
fn interrupt(child: &Child) {
    if let Ok(id) = child.id().try_into()
        && let Some(id) = Pid::from_raw(id)
    {
        let _ = kill_process(id, Signal::INT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static GO: AtomicBool = AtomicBool::new(false);

    fn shell(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    /// An empty folder with the documentation of the repository. `name` must be
    /// unique, because tests run in parallel.
    fn tools(name: &str) -> Tools {
        let dir = std::env::temp_dir().join(format!("midiweaver-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Tools {
            // Prints its arguments.
            program: "echo".into(),
            dir,
            installed: Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
            seen: Mutex::default(),
        }
    }

    fn call(tools: &Tools, name: &str, arguments: Value) -> Result<String, String> {
        tools.call(name, arguments.as_object().unwrap(), &GO)
    }

    #[test]
    fn tools_run_the_matching_command() {
        let tools = Tools {
            dir: "/x".into(),
            ..tools("commands")
        };
        let ok = |text: &str| Ok(text.to_owned());
        assert_eq!(call(&tools, "ports", json!({})), ok("ports"));
        assert_eq!(call(&tools, "check", json!({})), ok("check /x"));
        assert_eq!(call(&tools, "monitor", json!({})), ok("monitor --for 10"));
        assert_eq!(
            call(
                &tools,
                "monitor",
                json!({ "seconds": 5, "configured": true })
            ),
            ok("monitor --for 5 /x")
        );
        let note = json!({ "to": "USB MIDI", "message": "note 1 60 100" });
        assert_eq!(
            call(&tools, "send", note),
            ok("send USB MIDI note 1 60 100")
        );
        assert_eq!(call(&tools, "status", json!({})), ok("status"));
        assert_eq!(call(&tools, "panic", json!({})), ok("panic"));
        assert_eq!(call(&tools, "reload", json!({})), ok("reload"));
        let verse = json!({ "name": "verse 1" });
        assert_eq!(call(&tools, "scene", verse), ok("scene verse 1"));
        assert_eq!(
            call(&tools, "try", json!({ "seconds": 3 })),
            ok("run --log-events --for 3 /x")
        );
    }

    #[test]
    fn wrong_arguments_are_explained() {
        let tools = tools("arguments");
        let error = |name, arguments| call(&tools, name, arguments).unwrap_err();
        assert_eq!(
            error("monitor", json!({ "seconds": 61 })),
            "`seconds` must be from 1 to 60"
        );
        assert_eq!(error("send", json!({ "to": 1 })), "`to` must be a text");
        assert_eq!(error("scene", json!({})), "`name` must be a text");
        assert_eq!(error("try", json!({ "send": 1 })), "`send` must be a list");
    }

    #[test]
    fn a_failure_returns_what_was_printed() {
        let result = run(shell("echo a; echo b >&2; exit 1"), Duration::ZERO, &GO);
        let error = result.unwrap_err();
        let mut lines: Vec<&str> = error.lines().collect();
        lines.sort_unstable();
        assert_eq!(lines, ["a", "b"]);
    }

    #[test]
    fn cancelling_lets_the_command_end_properly() {
        let cancel = AtomicBool::new(false);
        let script = "trap 'echo released; exit' INT; echo ready; while :; do sleep 0.02; done";
        thread::scope(|scope| {
            let running = scope.spawn(|| run(shell(script), Duration::from_secs(5), &cancel));
            thread::sleep(Duration::from_millis(300));
            cancel.store(true, Ordering::Relaxed);
            assert_eq!(running.join().unwrap(), Ok("ready\nreleased".into()));
        });
    }

    #[test]
    fn messages_are_sent_in_order_while_it_runs() {
        let sends = vec![shell("sleep 0.1; echo first"), shell("echo second")];
        let result = run_with(shell("echo runs; sleep 1.6"), Duration::ZERO, &GO, sends);
        assert_eq!(result, Ok("runs\nfirst\nsecond".into()));
    }

    #[test]
    fn a_long_output_loses_its_middle() {
        let mut output = Output::default();
        for number in 0..FIRST + LAST + 5 {
            output.push(number.to_string());
        }
        let text = output.text();
        assert_eq!(text.lines().count(), FIRST + LAST + 1);
        assert!(text.starts_with("0\n1\n"));
        assert!(text.contains("\n99\n... 5 lines left out ...\n105\n"));
        assert!(text.ends_with("\n304"));
    }

    #[test]
    fn writing_keeps_every_previous_version() {
        let tools = tools("write");
        let write = |content: &str| {
            let arguments = json!({ "file": "patches/a.toml", "content": content });
            let result = call(&tools, "write", arguments).unwrap();
            result.lines().next().unwrap().to_owned()
        };
        assert_eq!(write("1"), "patches/a.toml is created");
        assert_eq!(write("1"), "patches/a.toml is unchanged");
        assert_eq!(
            write("2"),
            "patches/a.toml is replaced, its previous version is history/patches/a.toml.1"
        );
        write("3");
        let read = |file: &str| call(&tools, "read", json!({ "file": file }));
        assert_eq!(read("patches/a.toml"), Ok("3".into()));
        assert_eq!(read("history/patches/a.toml.1"), Ok("1".into()));
        assert_eq!(read("history/patches/a.toml.2"), Ok("2".into()));

        let all = call(&tools, "read", json!({})).unwrap();
        let all: Vec<&str> = all.lines().collect();
        for file in [
            "patches/a.toml",
            "history/patches/a.toml.2",
            "docs/concepts.md",
        ] {
            assert!(all.contains(&file), "{file}");
        }
        assert!(all.contains(&"examples/03-chord/patches/chord.toml"));
        assert!(read("docs/concepts.md").unwrap().starts_with("# "));
        fs::remove_dir_all(&tools.dir).unwrap();
    }

    #[test]
    fn several_files_change_together_or_not_at_all() {
        let mut tools = tools("apply");
        tools.dir = crate::test_support::copy("03-chord", "tools-apply");
        let read = |file: &str| call(&tools, "read", json!({ "file": file }));
        let apply = |files: Value| call(&tools, "apply", json!({ "files": files }));
        let setup = read("setup.toml").unwrap();
        let chord = read("patches/chord.toml").unwrap();

        let error = apply(json!({ "patches/chord.toml": null })).unwrap_err();
        assert!(error.contains("unknown patch `chord`"), "{error}");
        assert_eq!(read("patches/chord.toml"), Ok(chord.clone()));

        let new = setup.replace("\"chord\"", "\"triad\"");
        let result = apply(json!({
            "patches/chord.toml": null, "patches/triad.toml": chord, "setup.toml": new,
        }));
        assert_eq!(
            result.unwrap(),
            "patches/chord.toml is removed, its previous version is history/patches/chord.toml.1\n\
             patches/triad.toml is created\n\
             setup.toml is replaced, its previous version is history/setup.toml.1\n\
             MidiWeaver is not running this folder"
        );
        let all = call(&tools, "read", json!({})).unwrap();
        assert!(
            !all.contains("history/lock") && !all.contains("history/pending"),
            "{all}"
        );

        // Someone else changes it, then the assistant reads it again.
        fs::write(tools.dir.join("setup.toml"), &setup).unwrap();
        let write = || {
            let arguments = json!({ "file": "setup.toml", "content": "# mine" });
            call(&tools, "write", arguments)
        };
        let changed = "setup.toml has changed since it was read: read it again";
        assert_eq!(write().unwrap_err(), changed);
        let error = apply(json!({ "setup.toml": "# mine" })).unwrap_err();
        assert_eq!(error, changed);
        read("setup.toml").unwrap();
        assert!(write().unwrap().starts_with("setup.toml is replaced"));

        for files in [
            json!([]),
            json!({ "setup.toml": 1 }),
            json!({ "../a": null }),
        ] {
            assert!(apply(files).is_err());
        }
        fs::remove_dir_all(&tools.dir).unwrap();
    }

    #[test]
    fn other_files_are_out_of_reach() {
        let tools = tools("reach");
        for file in [
            "",
            "/etc/passwd",
            "../setup.toml",
            "patches/../../x.toml",
            "patches/.toml",
            "history/../../x.toml.1",
            "docs/../Cargo.toml",
            "Cargo.toml",
            "docs",
        ] {
            assert_eq!(tools.readable(file), None, "{file}");
            let arguments = json!({ "file": file, "content": "" });
            assert!(call(&tools, "write", arguments).is_err(), "{file}");
        }
        let arguments = json!({ "file": "docs/concepts.md", "content": "" });
        assert!(call(&tools, "write", arguments).is_err());
        assert!(!tools.dir.exists());
    }
}
