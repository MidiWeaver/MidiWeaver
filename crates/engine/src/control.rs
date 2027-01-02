//! Control of an engine that runs, from another process of the same user.
//!
//! The engine listens on a Unix socket. Each line is a request in JSON, such as
//! `{"call": "scene", "name": "verse"}`, and gets one line back, with either
//! `ok` or `error`. Nothing is opened on the network.

use std::collections::BTreeMap;
use std::env;
use std::fs::{self, DirBuilder, Permissions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use midiweaver_core::config::{Config, Input, Output};
use midiweaver_core::value;
use serde_json::{Map, Value, json};

use crate::devices::Notice;
use crate::engine::{Event, Look, Reading, Tape, Traffic};
use crate::explorer::Explorer;
use crate::listen::described;
use crate::monitor::Movement;
use crate::record::{Line, Passage, Record, What};
use crate::state::SharedScene;

/// The longest request, in bytes.
const LONGEST: u64 = 64 * 1024;
/// More clients than this are turned away.
const CLIENTS: usize = 16;
/// How long the real-time thread may take to change the scene.
const CHANGE: Duration = Duration::from_secs(1);
const POLL: Duration = Duration::from_millis(2);
/// How much is kept between two calls of whoever listens.
const HEARD: usize = 256;
/// The same for whoever wants to see everything.
const LINES: usize = 1024;
/// How long a client waits for an answer.
const PATIENCE: Duration = Duration::from_secs(3);
/// The same when devices may have to be opened again.
const LONG_PATIENCE: Duration = Duration::from_secs(30);

const WAITING: &str = "nothing runs yet: the configuration has errors";

/// Whether each device is connected, and to which port. The names are those of
/// [`Notice`], such as `input keyboard`.
#[derive(Clone, Default)]
pub struct Links(Arc<Mutex<BTreeMap<String, Option<String>>>>);

impl Links {
    /// Begins again with the devices of this configuration.
    pub fn reset(&self, config: &Config) {
        let inputs = config.hardware.inputs.iter();
        let inputs = inputs
            .filter(|(_, input)| matches!(input, Input::Midi { .. } | Input::Din { .. }))
            .map(|(name, _)| format!("input {name}"));
        let outputs = config.hardware.outputs.keys();
        let names = inputs.chain(outputs.map(|name| format!("output {name}")));
        *self.lock() = names.map(|name| (name, None)).collect();
    }

    pub fn update(&self, notices: &[Notice]) {
        for notice in notices {
            let (name, port) = match notice {
                Notice::Connected(name, port) => (name, Some(port.clone())),
                Notice::Disconnected(name) => (name, None),
                _ => continue,
            };
            self.lock().insert(name.clone(), port);
        }
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Option<String>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What the main thread has to do.
pub enum Order {
    /// Read the configuration again. The answer comes once it is done.
    Reload(Sender<Result<Value, String>>),
    Stop,
}

/// What the clients see of the configuration.
#[derive(Debug, Default)]
pub struct View {
    pub scenes: Vec<String>,
    /// Why nothing runs yet.
    pub problem: Option<String>,
    /// In alphabetical order.
    inputs: Vec<(String, Kind)>,
    selectors: Vec<String>,
    /// With whether each one is a DIN socket.
    outputs: Vec<(String, bool)>,
    /// The switch that locks the web interface.
    live: Option<String>,
    /// For each input, what tells a movement from noise if it is a
    /// potentiometer.
    movements: Vec<Option<Movement>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// The explorer listens to all of them.
    Usb,
    Din,
    /// One of the messages of a device.
    Control,
    /// To the Pi.
    Wired,
}

impl View {
    pub fn show(&mut self, config: &Config) {
        self.scenes.clone_from(&config.setup.scenes);
        let kind = |input: &Input| match input {
            Input::Midi { .. } => Kind::Usb,
            Input::Din { .. } => Kind::Din,
            Input::Control { .. } => Kind::Control,
            Input::Adc { .. } | Input::Switch { .. } | Input::Encoder { .. } => Kind::Wired,
        };
        let inputs = config.hardware.inputs.iter();
        self.inputs = inputs
            .map(|(name, input)| (name.clone(), kind(input)))
            .collect();
        let inputs = config.hardware.inputs.values();
        self.movements = inputs.map(Movement::of).collect();
        let selectors = config.setup.selectors.iter();
        self.selectors = selectors.map(|group| group.name.clone()).collect();
        let outputs = config.hardware.outputs.iter();
        self.outputs = outputs
            .map(|(name, output)| (name.clone(), matches!(output, Output::Din { .. })))
            .collect();
        self.live.clone_from(&config.hardware.live);
    }
}

/// What the clients can see and do.
pub struct Control {
    /// The configuration that runs.
    pub folder: PathBuf,
    pub view: Arc<Mutex<View>>,
    /// Means nothing without scenes.
    pub active: SharedScene,
    pub links: Links,
    pub events: Sender<Event>,
    pub orders: Sender<Order>,
    /// Even if nothing runs yet.
    pub explorer: Explorer,
}

impl Control {
    fn answer(&self, line: &[u8]) -> Value {
        let result = serde_json::from_slice::<Value>(line)
            .map_err(|_| "this line is not JSON".to_owned())
            .and_then(|request| self.call(&request));
        match result {
            Ok(result) => json!({ "ok": result }),
            Err(error) => json!({ "error": error }),
        }
    }

    fn call(&self, request: &Value) -> Result<Value, String> {
        match request["call"].as_str() {
            Some("state") => Ok(self.state()),
            Some("scene") => {
                let name = request["name"].as_str().ok_or("`name` must be a text")?;
                self.scene(name)
            }
            Some("panic") => self.send(Event::Panic),
            Some("reload") => self.reload(),
            Some("live") => self.live(),
            Some("ports") => self.explorer.ports(),
            Some("listen") => self.listen(),
            Some("log") => self.log(),
            Some("pins") => self.explorer.pins(),
            Some(call) => Err(format!("unknown call `{call}`")),
            None => Err("`call` must be a text".into()),
        }
    }

    fn view(&self) -> MutexGuard<'_, View> {
        self.view.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn state(&self) -> Value {
        let view = self.view();
        let active = self.active.load(Ordering::Relaxed);
        json!({
            "folder": self.folder.to_string_lossy(),
            "problem": view.problem,
            "scene": view.scenes.get(active),
            "scenes": view.scenes,
            "devices": *self.links.lock(),
        })
    }

    fn reload(&self) -> Result<Value, String> {
        let stopping = "MidiWeaver is stopping";
        let (answer, answered) = mpsc::channel();
        let sent = self.orders.send(Order::Reload(answer));
        sent.map_err(|_| stopping.to_owned())?;
        answered.recv().unwrap_or_else(|_| Err(stopping.into()))
    }

    /// Answers once the scene has changed.
    fn scene(&self, name: &str) -> Result<Value, String> {
        // The places of the scenes must not change in the meantime.
        let view = self.view();
        if view.problem.is_some() {
            return Err(WAITING.into());
        }
        if view.scenes.is_empty() {
            return Err("this configuration has no scene".into());
        }
        let scene = view.scenes.iter().position(|scene| scene == name);
        let scene = scene.ok_or_else(|| {
            let all = view.scenes.join("`, `");
            format!("unknown scene `{name}`: there are `{all}`")
        })?;
        self.send(Event::Scene(scene))?;
        let start = Instant::now();
        while self.active.load(Ordering::Relaxed) != scene {
            if start.elapsed() > CHANGE {
                return Err("the scene has not changed".into());
            }
            thread::sleep(POLL);
        }
        Ok(Value::Null)
    }

    /// Where the controls are, and what goes through the devices.
    fn live(&self) -> Result<Value, String> {
        // The places of the names must not change in the meantime.
        let view = self.view();
        if view.problem.is_some() {
            return Err(WAITING.into());
        }
        let (done, filled) = sync_channel(1);
        self.send(Event::Look(Box::new(Look {
            scene: None,
            values: vec![None; view.inputs.len() + view.selectors.len()],
            heard: vec![0; view.inputs.len()],
            outputs: vec![Traffic::default(); view.outputs.len()],
            tempo: None,
            on_stage: false,
            done,
        })))?;
        let look = filled
            .recv_timeout(CHANGE)
            .map_err(|_| "MidiWeaver does not answer")?;
        let names = view.inputs.iter().map(|(name, _)| name);
        let values = names.chain(&view.selectors).zip(&look.values);
        let values = values.filter_map(|(name, value)| Some((name.clone(), shown((*value)?)?)));
        let heard = view.inputs.iter().zip(&look.heard);
        let heard = heard.filter(|((_, kind), _)| matches!(kind, Kind::Usb | Kind::Din));
        let outputs = view.outputs.iter().zip(&look.outputs);
        let outputs = outputs.map(|((name, is_din), traffic)| {
            let mut shown = json!({ "messages": traffic.messages });
            if *is_din {
                shown["late"] = rounded(traffic.late.as_secs_f64());
                shown["busy"] = rounded(traffic.busy.as_secs_f64());
            }
            (name.clone(), shown)
        });
        Ok(json!({
            "scene": look.scene.and_then(|scene| view.scenes.get(scene)),
            "tempo": look.tempo.map(|tempo| (tempo * 10.0).round() / 10.0),
            "stage": view.live.as_ref().filter(|_| look.on_stage),
            "values": values.collect::<Map<_, _>>(),
            "messages": heard.map(|((name, _), count)| (name.clone(), json!(count))).collect::<Map<_, _>>(),
            "outputs": outputs.collect::<Map<_, _>>(),
        }))
    }

    /// What has come since the last call from every MIDI port, and from the inputs
    /// that are not one: these need a configuration.
    fn listen(&self) -> Result<Value, String> {
        let mut heard = self.explorer.listen()?;
        if let Some(heard) = heard.as_array_mut() {
            heard.extend(self.heard()?);
        }
        Ok(heard)
    }

    /// What the DIN sockets and what is wired to the Pi have received.
    fn heard(&self) -> Result<Vec<Value>, String> {
        // The places of the names must not change in the meantime.
        let view = self.view();
        if view.problem.is_some() {
            return Ok(Vec::new());
        }
        let (done, noted) = sync_channel(1);
        let wanted = view.inputs.iter();
        self.send(Event::Listen(Box::new(Tape {
            inputs: wanted
                .map(|(_, kind)| matches!(kind, Kind::Din | Kind::Wired))
                .collect(),
            heard: Vec::with_capacity(HEARD),
            done: Some(done),
        })))?;
        let tape = noted
            .recv_timeout(CHANGE)
            .map_err(|_| "MidiWeaver does not answer")?;
        let heard = tape.heard.iter().filter_map(|(input, reading)| {
            let (name, _) = view.inputs.get(input.index())?;
            let mut heard = match reading {
                Reading::Message(message) => described(message)?,
                Reading::Raw(raw) => json!({ "type": "adc", "value": raw }),
                Reading::Closed(closed) => json!({ "type": "switch", "value": closed }),
                Reading::Clicks(clicks) => json!({ "type": "encoder", "value": clicks }),
            };
            heard["input"] = json!(name);
            Some(heard)
        });
        Ok(heard.collect())
    }

    /// What has gone through since the last call.
    fn log(&self) -> Result<Value, String> {
        // The places of the names must not change in the meantime.
        let mut view = self.view();
        if view.problem.is_some() {
            return Err(WAITING.into());
        }
        let (done, noted) = sync_channel(1);
        self.send(Event::Record(Box::new(Record {
            lines: Vec::with_capacity(LINES),
            missed: 0,
            done: Some(done),
        })))?;
        let record = noted
            .recv_timeout(CHANGE)
            .map_err(|_| "MidiWeaver does not answer")?;
        let View {
            inputs,
            outputs,
            movements,
            scenes,
            ..
        } = &mut *view;
        let next = record.lines.iter().skip(1).map(Some).chain([None]);
        let lines = record.lines.iter().zip(next);
        let lines = lines.filter(|(line, next)| match line.what {
            What::Received(id, Passage::Raw(raw)) => {
                let movement = movements.get_mut(id.index()).and_then(Option::as_mut);
                // Noise is only shown if something has followed from it.
                movement.is_some_and(|movement| movement.moved(raw))
                    || next.is_some_and(Line::follows)
            }
            _ => true,
        });
        let lines = lines.filter_map(|(line, _)| {
            line.shown(
                |id| inputs.get(id.index()).map(|(name, _)| name.as_str()),
                |id| outputs.get(id.index()).map(|(name, _)| name.as_str()),
                scenes,
            )
        });
        Ok(json!({ "lines": lines.collect::<Vec<_>>(), "missed": record.missed }))
    }

    fn send(&self, event: Event) -> Result<Value, String> {
        let sent = self.events.send(event);
        sent.map(|()| Value::Null)
            .map_err(|_| "MidiWeaver is stopping".into())
    }
}

/// To the thousandth, which is finer than what a page shows.
fn rounded(number: f64) -> Value {
    json!((number * 1000.0).round() / 1000.0)
}

fn shown(value: value::Value) -> Option<Value> {
    match value {
        value::Value::Number(number) | value::Value::Bipolar(number) => Some(rounded(number)),
        value::Value::OnOff(on) => Some(json!(on)),
        value::Value::Position(position) => Some(json!(position)),
        // No control gives one.
        value::Value::Duration(_) => None,
    }
}

/// The socket of this process, removed when it is dropped.
#[derive(Debug)]
pub struct Socket(PathBuf);

impl Drop for Socket {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Where the engine makes its socket: in the folder that the system service
/// receives, or else in that of the session of the user.
fn own_folder() -> Result<PathBuf, String> {
    if let Some(folder) = env::var_os("RUNTIME_DIRECTORY") {
        return Ok(folder.into());
    }
    session_folder().ok_or_else(|| "`XDG_RUNTIME_DIR` is not set".into())
}

fn session_folder() -> Option<PathBuf> {
    let folder = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    folder.is_absolute().then(|| folder.join("midiweaver"))
}

/// Serves `control` until the process ends.
pub fn open(control: Control) -> Result<Socket, String> {
    listen(&own_folder()?, control)
}

fn listen(folder: &Path, control: Control) -> Result<Socket, String> {
    let failed = |error: io::Error| format!("{}: {error}", folder.display());
    let mut builder = DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder.create(folder).map_err(failed)?;
    remove_old(folder);
    let file = folder.join(format!("{}.sock", std::process::id()));
    let listener = UnixListener::bind(&file).map_err(failed)?;
    let socket = Socket(file);
    fs::set_permissions(&socket.0, Permissions::from_mode(0o600)).map_err(failed)?;

    let control = Arc::new(control);
    let clients = Arc::new(AtomicUsize::new(0));
    thread::spawn(move || {
        for client in listener.incoming() {
            let Ok(client) = client else {
                // Too many open files, for example: it may get better.
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            if clients.fetch_add(1, Ordering::Relaxed) >= CLIENTS {
                clients.fetch_sub(1, Ordering::Relaxed);
                continue;
            }
            let (control, clients) = (Arc::clone(&control), Arc::clone(&clients));
            thread::spawn(move || {
                // A client that is gone is no problem.
                let _ = serve(&client, &control);
                clients.fetch_sub(1, Ordering::Relaxed);
            });
        }
    });
    Ok(socket)
}

/// Removes the sockets of processes that were killed, and that of a process
/// that had the same number.
fn remove_old(folder: &Path) {
    for file in sockets(folder).unwrap_or_default() {
        let process = file.file_stem().unwrap_or_default();
        let own = process.to_str() == Some(&std::process::id().to_string());
        if own || !Path::new("/proc").join(process).exists() {
            let _ = fs::remove_file(file);
        }
    }
}

fn sockets(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let file = entry?.path();
        if file
            .extension()
            .is_some_and(|extension| extension == "sock")
        {
            files.push(file);
        }
    }
    files.sort();
    Ok(files)
}

fn serve(client: &UnixStream, control: &Control) -> io::Result<()> {
    let mut reader = BufReader::new(client);
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = reader.by_ref().take(LONGEST).read_until(b'\n', &mut line)?;
        if read == 0 {
            return Ok(());
        }
        let too_long = read as u64 == LONGEST && !line.ends_with(b"\n");
        let answer = if too_long {
            json!({ "error": "this line is too long" })
        } else {
            control.answer(&line)
        };
        let mut client = client;
        client.write_all(format!("{answer}\n").as_bytes())?;
        if too_long {
            return Ok(());
        }
    }
}

/// An engine that runs.
pub struct Engine {
    stream: BufReader<UnixStream>,
    /// The number of its process.
    pub process: Option<u32>,
    /// It does not answer: what it says later would be taken for the answer to
    /// another question.
    pub is_lost: bool,
}

impl Engine {
    fn connect(file: &Path) -> io::Result<Self> {
        let stream = UnixStream::connect(file)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let process = file.file_stem().and_then(|name| name.to_str());
        Ok(Self {
            stream: BufReader::new(stream),
            process: process.and_then(|name| name.parse().ok()),
            is_lost: false,
        })
    }

    /// The one that runs the configuration in `dir`.
    pub fn find(folders: &[PathBuf], dir: &Path) -> Result<Option<Self>, String> {
        let (mut engines, _) = running(folders);
        let real = |dir: &Path| fs::canonicalize(dir).unwrap_or_else(|_| dir.into());
        let dir = real(dir);
        engines.retain_mut(|engine| {
            let state = engine.ask(&json!({ "call": "state" }));
            let folder = state
                .ok()
                .and_then(|state| Some(state["folder"].as_str()?.to_owned()));
            folder.is_some_and(|folder| real(Path::new(&folder)) == dir)
        });
        match (engines.pop(), engines.is_empty()) {
            (engine, true) => Ok(engine),
            _ => Err("several MidiWeavers are running this folder: stop all but one".into()),
        }
    }

    pub fn ask(&mut self, request: &Value) -> Result<Value, String> {
        let answer = self.exchange(request);
        self.is_lost |= answer.is_err();
        let mut answer = answer?;
        match answer["error"].as_str() {
            Some(error) => Err(error.into()),
            None => Ok(answer["ok"].take()),
        }
    }

    fn exchange(&mut self, request: &Value) -> Result<Value, String> {
        let failed = |error: io::Error| format!("MidiWeaver does not answer: {error}");
        let line = format!("{request}\n");
        self.stream
            .get_mut()
            .write_all(line.as_bytes())
            .map_err(failed)?;
        let mut line = String::new();
        self.stream.read_line(&mut line).map_err(failed)?;
        serde_json::from_str(&line).map_err(|_| "MidiWeaver does not answer".to_owned())
    }

    /// Returns the warnings.
    fn reload(&mut self) -> Result<Vec<String>, String> {
        let stream = self.stream.get_ref();
        let patient = stream.set_read_timeout(Some(LONG_PATIENCE));
        patient.map_err(|error| error.to_string())?;
        let answer = self.ask(&json!({ "call": "reload" }))?;
        let warnings = answer["warnings"].as_array().into_iter().flatten();
        Ok(warnings
            .filter_map(|warning| Some(warning.as_str()?.to_owned()))
            .collect())
    }
}

/// The folders where an engine may have its socket.
pub fn folders() -> Vec<PathBuf> {
    let services = fs::read_dir("/run").into_iter().flatten().flatten();
    let services = services
        .filter(|entry| {
            let name = entry.file_name();
            name.to_string_lossy().starts_with("midiweaver-")
        })
        .map(|entry| entry.path());
    services.chain(session_folder()).collect()
}

/// The engines that run, and what prevents finding others.
fn running(folders: &[PathBuf]) -> (Vec<Engine>, Vec<String>) {
    let mut engines = Vec::new();
    let mut problems = Vec::new();
    for folder in folders {
        let mut problem = |file: &Path, error: &io::Error| {
            // An engine that has just stopped, or that was killed.
            let gone = [io::ErrorKind::NotFound, io::ErrorKind::ConnectionRefused];
            if !gone.contains(&error.kind()) {
                problems.push(format!("{}: {error}", file.display()));
            }
        };
        match sockets(folder) {
            Err(error) => problem(folder, &error),
            Ok(files) => {
                for file in files {
                    match Engine::connect(&file) {
                        Ok(engine) => engines.push(engine),
                        Err(error) => problem(&file, &error),
                    }
                }
            }
        }
    }
    (engines, problems)
}

/// `midiweaver status`: what runs, for people.
pub fn status() -> Result<(), String> {
    println!("{}", describe_all(&folders())?);
    Ok(())
}

/// `midiweaver scene`.
pub fn scene(name: &str) -> Result<(), String> {
    change_scene(&folders(), name)
}

/// `midiweaver panic`.
pub fn panic() -> Result<(), String> {
    panic_all(&folders())
}

/// `midiweaver reload`.
pub fn reload() -> Result<(), String> {
    for warning in load_again(&folders())? {
        eprintln!("warning: {warning}");
    }
    println!("configuration reloaded");
    Ok(())
}

/// Reloads the engine that runs the configuration in `dir`, and returns its
/// warnings. `None` if there is none.
pub fn reload_folder(dir: &Path) -> Result<Option<Vec<String>>, String> {
    load_folder(&folders(), dir)
}

fn load_folder(folders: &[PathBuf], dir: &Path) -> Result<Option<Vec<String>>, String> {
    let engine = Engine::find(folders, dir)?;
    engine.map(|mut engine| engine.reload()).transpose()
}

fn describe_all(folders: &[PathBuf]) -> Result<String, String> {
    let (mut engines, problems) = running(folders);
    for problem in problems {
        eprintln!("{problem}");
    }
    if engines.is_empty() {
        return Ok("MidiWeaver is not running".into());
    }
    let states = engines.iter_mut().map(|engine| {
        let state = engine.ask(&json!({ "call": "state" }))?;
        Ok(describe(&state))
    });
    Ok(states.collect::<Result<Vec<_>, String>>()?.join("\n"))
}

fn describe(state: &Value) -> String {
    let text = |value: &Value| value.as_str().unwrap_or("?").to_owned();
    let folder = text(&state["folder"]);
    if let Some(problem) = state["problem"].as_str() {
        return format!("{folder} has errors, waiting for `midiweaver reload`:\n{problem}");
    }
    let mut lines = vec![format!("{folder} is running")];
    let scenes = state["scenes"].as_array().into_iter().flatten();
    for scene in scenes {
        let active = *scene == state["scene"];
        let mark = if active { ", active" } else { "" };
        lines.push(format!("scene {}{mark}", text(scene)));
    }
    let devices = state["devices"].as_object().into_iter().flatten();
    for (name, port) in devices {
        let link = match port.as_str() {
            Some(port) => format!("connected to `{port}`"),
            None => "not connected".into(),
        };
        lines.push(format!("{name}: {link}"));
    }
    lines.join("\n")
}

/// Those that run, if there is at least one.
fn some(folders: &[PathBuf]) -> Result<Vec<Engine>, String> {
    let (engines, mut problems) = running(folders);
    if engines.is_empty() {
        problems.push("MidiWeaver is not running".into());
        return Err(problems.join("\n"));
    }
    Ok(engines)
}

/// The one that runs, if it is alone.
fn only(folders: &[PathBuf]) -> Result<Engine, String> {
    let mut engines = some(folders)?;
    match (engines.pop(), engines.is_empty()) {
        (Some(engine), true) => Ok(engine),
        _ => Err("several MidiWeavers are running: stop all but one".into()),
    }
}

fn change_scene(folders: &[PathBuf], name: &str) -> Result<(), String> {
    let request = json!({ "call": "scene", "name": name });
    only(folders)?.ask(&request).map(drop)
}

/// Returns the warnings.
fn load_again(folders: &[PathBuf]) -> Result<Vec<String>, String> {
    only(folders)?.reload()
}

fn panic_all(folders: &[PathBuf]) -> Result<(), String> {
    let mut problems = Vec::new();
    // One that fails must not protect the others.
    for engine in &mut some(folders)? {
        problems.extend(engine.ask(&json!({ "call": "panic" })).err());
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

#[cfg(test)]
pub mod tests {
    use std::sync::mpsc::{self, sync_channel};

    use midiweaver_core::midi::Message;
    use midiweaver_core::router::Router;

    use super::*;
    use crate::engine;
    use crate::explorer::tests::one_keyboard;
    use crate::pins::tests::pins;
    use crate::test_support::config;

    /// `name` must be unique, because tests run in parallel.
    pub fn folder(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("midiweaver-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    /// Runs an example without devices. The socket is to be kept.
    pub fn run(folder: &Path, example: &str) -> (Socket, Links, thread::JoinHandle<usize>) {
        let (socket, links, engine, _) = run_config(folder, example, &config(example));
        (socket, links, engine)
    }

    /// The same with its own configuration, and a way to play with it.
    pub fn run_config(
        folder: &Path,
        example: &str,
        config: &Config,
    ) -> (Socket, Links, thread::JoinHandle<usize>, Sender<Event>) {
        let router = Router::new(config);
        let (events, received) = mpsc::channel();
        let play = events.clone();
        let active = SharedScene::default();
        let links = Links::default();
        links.reset(config);
        let (orders, ordered) = mpsc::channel();
        let mut view = View::default();
        view.show(config);
        let control = Control {
            folder: PathBuf::from("/x").join(example),
            view: Arc::new(Mutex::new(view)),
            active: Arc::clone(&active),
            links: links.clone(),
            events,
            orders,
            explorer: Explorer::start(one_keyboard, pins),
        };
        control.explorer.reserve(&config.hardware);
        thread::spawn(move || {
            let answers = [Ok(json!({ "warnings": ["a", "b"] })), Err("wrong".into())];
            for (order, answer) in ordered.iter().zip(answers) {
                if let Order::Reload(asked) = order {
                    asked.send(answer).unwrap();
                }
            }
        });
        let engine = thread::spawn(move || {
            let mut engine = engine::Engine::new(router, 1, sync_channel(1).0, false);
            engine.share_scene(active);
            let mut panics = 0;
            for event in received {
                panics += usize::from(matches!(event, Event::Panic));
                engine.handle(event, Duration::ZERO);
                if panics == 1 {
                    break;
                }
            }
            panics
        });
        (listen(folder, control).unwrap(), links, engine, play)
    }

    #[test]
    fn someone_can_listen_to_what_only_the_engine_reads() {
        let hears = |example: &str, send: &dyn Fn(&Router, &Sender<Event>)| {
            let config = config(example);
            let router = Router::new(&config);
            let names = Router::new(&config);
            let (events, received) = mpsc::channel();
            let mut view = View::default();
            view.show(&config);
            let control = Control {
                folder: PathBuf::from("/x").join(example),
                view: Arc::new(Mutex::new(view)),
                active: SharedScene::default(),
                links: Links::default(),
                events: events.clone(),
                orders: mpsc::channel().0,
                explorer: Explorer::start(one_keyboard, pins),
            };
            let outputs = config.hardware.outputs.len();
            thread::spawn(move || {
                let mut engine = engine::Engine::new(router, outputs, sync_channel(1).0, false);
                for event in received {
                    engine.handle(event, Duration::ZERO);
                }
            });
            assert_eq!(control.listen().unwrap(), json!([]));
            send(&names, &events);
            control.listen().unwrap()
        };
        let midi = |bytes: &[u8]| Message::parse(bytes).unwrap();
        let heard = hears("15-midi-din", &|router, events| {
            let keyboard = router.input("keyboard").unwrap();
            for bytes in [&[0xF8][..], &[0xB0, 7, 100]] {
                events.send(Event::Midi(keyboard, midi(bytes))).unwrap();
            }
        });
        let cc = json!({ "type": "cc", "channel": 1, "cc": 7, "value": 100, "input": "keyboard", "control": { "type": "cc", "channel": 1, "cc": 7 } });
        assert_eq!(heard, json!([cc]));
        let heard = hears("14-wired-encoder", &|router, events| {
            let [encoder, push] = ["encoder", "push"].map(|name| router.input(name).unwrap());
            events.send(Event::Turn(encoder, -1)).unwrap();
            events.send(Event::Switch(push, true)).unwrap();
        });
        let turned = json!({ "type": "encoder", "value": -1, "input": "encoder" });
        let pushed = json!({ "type": "switch", "value": true, "input": "push" });
        assert_eq!(heard, json!([turned, pushed]));
        // The explorer listens to the USB devices.
        let heard = hears("03-chord", &|router, events| {
            let keyboard = router.input("keyboard").unwrap();
            let cc = midi(&[0xB0, 7, 100]);
            events.send(Event::Midi(keyboard, cc)).unwrap();
        });
        assert_eq!(heard, json!([]));
    }

    #[test]
    fn everything_that_goes_through_can_be_seen() {
        let folder = folder("log");
        let config = config("02-gpio");
        let (socket, _, _, play) = run_config(&folder, "02-gpio", &config);
        let mut engine = Engine::connect(&socket.0).unwrap();
        let mut log = || engine.ask(&json!({ "call": "log" })).unwrap();
        assert_eq!(log(), json!({ "lines": [], "missed": 0 }));
        let names = Router::new(&config);
        let [pot, button] = ["pot", "button"].map(|name| names.input(name).unwrap());
        // The last one is noise.
        for raw in [500, 510, 511] {
            play.send(Event::Adc(pot, raw)).unwrap();
        }
        play.send(Event::Switch(button, true)).unwrap();
        let shown = log();
        let lines = shown["lines"].as_array().unwrap();
        let from = |name: &str| {
            let lines = lines.iter().filter(|line| line["from"] == name);
            lines
                .map(|line| (line["type"].clone(), line["value"].clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            from("pot"),
            [500, 510].map(|raw| (json!("adc"), json!(raw)))
        );
        assert_eq!(from("button"), [(json!("switch"), json!(true))]);
        assert!(lines.iter().any(|line| line["lost"] == true), "{shown}");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_devices_are_seen_even_if_nothing_runs() {
        let folder = folder("ports");
        let control = Control {
            folder: "/x".into(),
            view: Arc::new(Mutex::new(View {
                problem: Some("wrong".into()),
                ..View::default()
            })),
            active: SharedScene::default(),
            links: Links::default(),
            events: mpsc::channel().0,
            orders: mpsc::channel().0,
            explorer: Explorer::start(one_keyboard, pins),
        };
        let socket = listen(&folder, control).unwrap();
        let mut engine = only(std::slice::from_ref(&folder)).unwrap();
        let mut ask = |call: &str| engine.ask(&json!({ "call": call }));
        let ports = ask("ports").unwrap();
        assert_eq!(ports["midi"][0]["name"], "MPK mini");
        assert_eq!(ask("listen"), Ok(json!([])));
        assert!(ask("pins").unwrap_err().contains("has errors"));
        // It answers, even if it refuses.
        assert_eq!(ask("other").unwrap_err(), "unknown call `other`");
        assert!(!engine.is_lost);
        let stream = engine.stream.get_ref();
        stream.shutdown(std::net::Shutdown::Both).unwrap();
        assert!(engine.ask(&json!({ "call": "ports" })).is_err());
        assert!(engine.is_lost);
        drop(socket);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_engine_is_seen_and_controlled() {
        let folder = folder("control");
        let folders = [folder.clone(), folder.join("missing")];
        assert_eq!(describe_all(&folders).unwrap(), "MidiWeaver is not running");
        assert_eq!(
            change_scene(&folders, "chorus").unwrap_err(),
            "MidiWeaver is not running"
        );

        let (socket, links, engine) = run(&folder, "06-scenes");
        let mode = |file: &Path| fs::metadata(file).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&folder), mode(&socket.0)), (0o700, 0o600));
        let connected = |name: &str| Notice::Connected(name.into(), "KeyStep MIDI 1".into());
        links.update(&[connected("input keyboard"), connected("output synth")]);
        links.update(&[Notice::Disconnected("output synth".into())]);
        assert_eq!(
            describe_all(&folders).unwrap(),
            "/x/06-scenes is running\n\
             scene verse, active\n\
             scene chorus\n\
             input controller: not connected\n\
             input keyboard: connected to `KeyStep MIDI 1`\n\
             output synth: not connected"
        );

        assert_eq!(load_again(&folders).unwrap(), ["a", "b"]);
        assert_eq!(load_again(&folders).unwrap_err(), "wrong");
        // The answer comes once it is done.
        for (name, active) in [
            ("chorus", "scene chorus, active"),
            ("verse", "scene verse, active"),
        ] {
            for _ in 0..2 {
                assert_eq!(change_scene(&folders, name), Ok(()));
                assert!(describe_all(&folders).unwrap().contains(active));
            }
        }
        assert_eq!(
            change_scene(&folders, "bridge").unwrap_err(),
            "unknown scene `bridge`: there are `verse`, `chorus`"
        );
        assert_eq!(panic_all(&folders), Ok(()));
        assert_eq!(engine.join().unwrap(), 1);
        assert_eq!(
            change_scene(&folders, "chorus").unwrap_err(),
            "MidiWeaver is stopping"
        );

        drop(socket);
        assert!(sockets(&folder).unwrap().is_empty());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_live_values_have_names() {
        let folder = folder("live");
        let (socket, _, _) = run(&folder, "11-sounds");
        let mut engine = Engine::connect(&socket.0).unwrap();
        assert_eq!(
            engine.ask(&json!({ "call": "live" })).unwrap(),
            json!({
                "scene": null,
                "tempo": null,
                "stage": null,
                "values": {},
                "messages": { "controller": 0, "keyboard": 0 },
                "outputs": { "synth": { "messages": 0 } },
            })
        );
        fs::remove_dir_all(folder).unwrap();
    }

    /// An example with a clock, and the switch `push` that locks the page.
    pub fn on_stage() -> Config {
        let mut stage = config("14-wired-encoder");
        stage.hardware.live = Some("push".into());
        stage.setup.clock = config("19-clock").setup.clock;
        stage
    }

    #[test]
    fn the_switch_of_the_stage_and_the_tempo_are_told() {
        let folder = folder("stage");
        let config = on_stage();
        let (socket, _, _, play) = run_config(&folder, "stage", &config);
        let mut engine = Engine::connect(&socket.0).unwrap();
        let push = Router::new(&config).input("push").unwrap();
        for (closed, stage) in [(true, json!("push")), (false, Value::Null)] {
            play.send(Event::Initial(push, closed)).unwrap();
            let live = engine.ask(&json!({ "call": "live" })).unwrap();
            assert_eq!(live["stage"], stage);
            assert!(live["tempo"].as_f64().unwrap() > 20.0);
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn values_are_short() {
        for (value, expected) in [
            (value::Value::Number(1.0 / 3.0), json!(0.333)),
            (value::Value::Bipolar(-1.0), json!(-1.0)),
            (value::Value::OnOff(true), json!(true)),
            (value::Value::Position(3), json!(3)),
        ] {
            assert_eq!(shown(value), Some(expected));
        }
    }

    #[test]
    fn several_engines_only_share_a_panic() {
        let folders = ["several_a", "several_b"].map(folder);
        let (_a, _, first) = run(&folders[0], "06-scenes");
        let (_b, _, second) = run(&folders[1], "00-passthrough");
        let all = describe_all(&folders).unwrap();
        for example in ["/x/06-scenes is running", "/x/00-passthrough is running"] {
            assert!(all.contains(example), "{all}");
        }
        assert_eq!(
            change_scene(&folders, "chorus").unwrap_err(),
            "several MidiWeavers are running: stop all but one"
        );
        assert_eq!(
            change_scene(&folders[1..], "chorus").unwrap_err(),
            "this configuration has no scene"
        );
        // Only the one that has this folder.
        let load = |folders: &[PathBuf], dir: &str| load_folder(folders, Path::new(dir));
        assert_eq!(load(&folders, "/x/01-merge"), Ok(None));
        let warnings = Some(vec!["a".to_owned(), "b".into()]);
        assert_eq!(load(&folders, "/x/06-scenes"), Ok(warnings));
        assert_eq!(load(&folders, "/x/06-scenes"), Err("wrong".into()));
        let twice = [&folders[..], &folders[1..]].concat();
        assert_eq!(
            load(&twice, "/x/00-passthrough").unwrap_err(),
            "several MidiWeavers are running this folder: stop all but one"
        );
        assert_eq!(panic_all(&folders), Ok(()));
        assert_eq!((first.join().unwrap(), second.join().unwrap()), (1, 1));
        for folder in folders {
            fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn wrong_requests_are_explained() {
        let folder = folder("wrong_requests");
        let (socket, _, _) = run(&folder, "06-scenes");
        let ask = |lines: &str| {
            let mut stream = UnixStream::connect(&socket.0).unwrap();
            stream.set_read_timeout(Some(PATIENCE)).unwrap();
            stream.write_all(lines.as_bytes()).unwrap();
            stream.shutdown(std::net::Shutdown::Write).unwrap();
            let answers = BufReader::new(stream).lines().map_while(Result::ok);
            answers.collect::<Vec<_>>()
        };
        assert_eq!(
            ask("x\n[]\n{\"call\":\"stop\"}\n{\"call\":\"scene\"}\n{\"call\":\"panic\"}"),
            [
                r#"{"error":"this line is not JSON"}"#,
                r#"{"error":"`call` must be a text"}"#,
                r#"{"error":"unknown call `stop`"}"#,
                r#"{"error":"`name` must be a text"}"#,
                r#"{"ok":null}"#,
            ]
        );
        let long = "x".repeat(usize::try_from(LONGEST).unwrap());
        assert_eq!(ask(&long), [r#"{"error":"this line is too long"}"#]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn clients_that_wait_do_not_block_the_others() {
        let folder = folder("clients");
        let (socket, _, _) = run(&folder, "06-scenes");
        let mut idle: Vec<_> = (0..CLIENTS)
            .map(|_| Engine::connect(&socket.0).unwrap())
            .collect();
        let state = json!({ "call": "state" });
        for engine in &mut idle {
            assert_eq!(engine.ask(&state).unwrap()["scene"], "verse");
        }
        // There is no room for one more, until one leaves.
        assert!(Engine::connect(&socket.0).unwrap().ask(&state).is_err());
        idle.pop();
        let start = Instant::now();
        while Engine::connect(&socket.0).unwrap().ask(&state).is_err() {
            assert!(start.elapsed() < PATIENCE);
            thread::sleep(POLL);
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_a_killed_process_left_is_removed() {
        let folder = folder("killed");
        fs::create_dir_all(&folder).unwrap();
        // No process has this number.
        let old = folder.join("4194305.sock");
        drop(UnixListener::bind(&old).unwrap());
        let other = folder.join("1.sock");
        drop(UnixListener::bind(&other).unwrap());
        let folders = [folder.clone()];
        assert_eq!(describe_all(&folders).unwrap(), "MidiWeaver is not running");
        let (socket, _, _) = run(&folder, "06-scenes");
        assert_eq!(sockets(&folder).unwrap(), [other, socket.0.clone()]);
        fs::remove_dir_all(folder).unwrap();
    }
}
