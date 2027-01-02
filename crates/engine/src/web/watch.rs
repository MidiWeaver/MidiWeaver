//! Follows the engine and the files for all the pages at once, and only while
//! there is one.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use midiweaver_core::config;
use serde_json::{Value, json};
use tungstenite::Utf8Bytes;

use super::draft::shown;
use super::found::Devices;
use super::load::Load;
use crate::control::Engine;
use crate::explorer::Plugged;

/// How often the live values are read.
pub const TICK: Duration = Duration::from_millis(50);
/// The state of the engine changes less often.
const STATE: u32 = 5;
/// The files and the load.
const SLOW: u32 = 20;

/// How much of what comes from the devices is kept for a page that is slow.
const HEARD: usize = 256;
/// The same for what goes through the engine.
const LOGGED: usize = 4096;

/// What a page receives, each time that it changes. Each is a whole message.
#[derive(Clone, Copy)]
enum Topic {
    /// `stage`: whether nothing can be changed. First, so that a page never shows
    /// anything else in the meantime.
    Stage,
    /// `config`: what the files say, or their errors.
    Config,
    /// `engine`: whether it runs, and its devices.
    Engine,
    /// `live`: the scene and the values.
    Live,
    /// `load`: how busy the processor and the outputs are.
    Load,
}

const TOPICS: usize = 5;

#[derive(Clone, Default)]
struct Topical {
    text: Utf8Bytes,
    /// 0 before the first one.
    version: u64,
}

/// While someone plays on stage, nothing can be changed.
#[derive(Default)]
struct Stage {
    /// Somebody has asked for it in a page.
    asked: bool,
    /// The switch that is on.
    switch: Option<String>,
}

#[derive(Default)]
struct Shared {
    topics: [Topical; TOPICS],
    pages: usize,
    stage: Stage,
    /// `None` while no engine says it.
    plugged: Option<Arc<Plugged>>,
    /// How many of them listen.
    listening: Wanted,
    heard: Queue,
    /// What the engine received and sent.
    logged: Queue,
}

/// What came last.
#[derive(Default)]
struct Queue {
    items: VecDeque<Value>,
    /// The number of the first one.
    first: u64,
}

impl Queue {
    /// Keeps `room` of them.
    fn push(&mut self, item: Value, room: usize) {
        if self.items.len() == room {
            self.items.pop_front();
            self.first += 1;
        }
        self.items.push_back(item);
    }

    /// The number of the one that will come next.
    fn end(&self) -> u64 {
        self.first + self.items.len() as u64
    }

    /// Those that came from `next`, which goes to the end, and how many of them
    /// are gone.
    fn since(&self, next: &mut u64) -> (Vec<Value>, u64) {
        let missed = self.first.saturating_sub(*next);
        let old = usize::try_from(next.saturating_sub(self.first)).unwrap_or(usize::MAX);
        *next = self.end();
        (self.items.iter().skip(old).cloned().collect(), missed)
    }
}

/// What a page wants to hear, or how many pages want it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub controls: usize,
    /// The free pins of the Pi.
    pub pins: usize,
    /// All that goes through the engine.
    pub log: usize,
}

/// Cloning gives another handle on the same news.
#[derive(Clone, Default)]
pub struct Watch(Arc<(Mutex<Shared>, Condvar)>);

/// A page that is open. It knows what it has already received.
pub struct Page {
    watch: Watch,
    seen: [u64; TOPICS],
    wanted: Wanted,
    /// The number of the next thing to hear.
    next: u64,
    /// The same for the log.
    line: u64,
    /// Those of its draft. `None` until it has sent them.
    devices: Option<Devices>,
    /// What was last compared with them. `None` if they have changed.
    plugged: Option<Arc<Plugged>>,
    /// What it was last told of them.
    found: String,
}

impl Watch {
    /// `folders` gives those where an engine may have its socket. That of a
    /// service only exists while it runs.
    pub fn start(dir: &Path, folders: impl Fn() -> Vec<PathBuf> + Send + 'static) -> Self {
        let watch = Self::default();
        let (own, dir) = (watch.clone(), dir.to_owned());
        thread::spawn(move || {
            loop {
                own.wait();
                // Nothing of what was there before is still true.
                let mut follower = Follower::new(&own, &dir, &folders);
                let mut next = Instant::now();
                for tick in 0.. {
                    if own.lock().pages == 0 {
                        break;
                    }
                    follower.follow(tick);
                    // If it takes longer, the ticks that are missed are too.
                    next = (next + TICK).max(Instant::now());
                    thread::sleep(next.saturating_duration_since(Instant::now()));
                }
            }
        });
        watch
    }

    pub fn page(&self) -> Page {
        self.lock().pages += 1;
        self.0.1.notify_all();
        Page {
            watch: self.clone(),
            seen: [0; TOPICS],
            wanted: Wanted::default(),
            next: 0,
            line: 0,
            devices: None,
            plugged: None,
            found: String::new(),
        }
    }

    /// Until there is a page.
    fn wait(&self) {
        let mut shared = self.lock();
        while shared.pages == 0 {
            let waited = self.0.1.wait(shared);
            shared = waited.unwrap_or_else(PoisonError::into_inner);
        }
        // An old value would be shown until the first new one.
        for topic in &mut shared.topics {
            topic.text = Utf8Bytes::default();
        }
        shared.plugged = None;
    }

    fn tell(&self, topic: Topic, name: &str, content: &str) {
        self.lock().tell(topic, name, content);
    }

    pub fn is_on_stage(&self) -> bool {
        self.lock().stage.is_on()
    }

    /// For every page, until one of them asks for the contrary.
    pub fn set_stage(&self, on: bool) {
        self.change_stage(|stage| stage.asked = on);
    }

    fn change_stage(&self, change: impl FnOnce(&mut Stage)) {
        let mut shared = self.lock();
        change(&mut shared.stage);
        let Stage { switch, .. } = &shared.stage;
        let stage = json!({ "on": shared.stage.is_on(), "switch": switch });
        shared.tell(Topic::Stage, "stage", &stage.to_string());
    }

    fn plug(&self, plugged: Option<Plugged>) {
        let mut shared = self.lock();
        if shared.plugged.as_deref() != plugged.as_ref() {
            shared.plugged = plugged.map(Arc::new);
        }
    }

    fn hear(&self, heard: Vec<Value>) {
        let mut shared = self.lock();
        for one in heard {
            shared.heard.push(one, HEARD);
        }
    }

    fn log(&self, lines: Vec<Value>) {
        let mut shared = self.lock();
        for line in lines {
            shared.logged.push(line, LOGGED);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Stage {
    const fn is_on(&self) -> bool {
        self.asked || self.switch.is_some()
    }
}

/// Says that this many lines are missing, if there are any.
fn missed_line(missed: u64) -> Option<Value> {
    (missed > 0).then(|| json!({ "type": "missed", "value": missed }))
}

impl Shared {
    /// A page that wanted `last` now wants this.
    const fn change(&mut self, last: &mut Wanted, wanted: Wanted) {
        let all = &mut self.listening;
        all.controls = all.controls + wanted.controls - last.controls;
        all.pins = all.pins + wanted.pins - last.pins;
        all.log = all.log + wanted.log - last.log;
        *last = wanted;
    }

    fn tell(&mut self, topic: Topic, name: &str, content: &str) {
        let text = format!("{{\"{name}\":{content}}}");
        let topic = &mut self.topics[topic as usize];
        if topic.text.as_str() != text {
            topic.text = text.into();
            topic.version += 1;
        }
    }
}

impl Page {
    /// What has changed since the last call.
    pub fn news(&mut self) -> Vec<Utf8Bytes> {
        let shared = self.watch.lock();
        let topics = shared.topics.iter().zip(&mut self.seen);
        let news = topics.filter_map(|(topic, seen)| {
            let is_new = topic.version != *seen && !topic.text.is_empty();
            is_new.then(|| {
                *seen = topic.version;
                topic.text.clone()
            })
        });
        let mut news: Vec<Utf8Bytes> = news.collect();
        let plugged = shared.plugged.clone();
        let mut heard = Vec::new();
        if self.wanted.controls + self.wanted.pins > 0 {
            (heard, _) = shared.heard.since(&mut self.next);
        }
        let mut log = Vec::new();
        if self.wanted.log > 0 {
            let (lines, missed) = shared.logged.since(&mut self.line);
            log.extend(missed_line(missed));
            log.extend(lines);
        }
        // The other pages do not wait for this one.
        drop(shared);
        news.extend(self.find(plugged.as_ref()));
        if !heard.is_empty() {
            self.name(&mut heard, plugged.as_deref());
            news.push(json!({ "heard": heard }).to_string().into());
        }
        if !log.is_empty() {
            news.push(json!({ "log": log }).to_string().into());
        }
        news
    }

    /// The devices of its draft are now those of these tables `inputs` and
    /// `outputs`.
    pub fn look_for(&mut self, hardware: &Value) {
        let devices = Some(Devices::read(hardware));
        if self.devices != devices {
            self.devices = devices;
            self.plugged = None;
        }
    }

    /// `ports`: what is plugged in, and which device of the draft it is. `null`
    /// when nothing can tell.
    fn find(&mut self, plugged: Option<&Arc<Plugged>>) -> Option<Utf8Bytes> {
        let devices = self.devices.as_ref()?;
        let is_same = |last: &Arc<Plugged>| plugged.is_some_and(|now| Arc::ptr_eq(last, now));
        if self.plugged.as_ref().is_some_and(is_same) {
            return None;
        }
        self.plugged = plugged.cloned();
        let ports = plugged.map(|plugged| devices.shown(plugged));
        let text = json!({ "ports": ports }).to_string();
        (text != self.found).then(|| {
            self.found.clone_from(&text);
            text.into()
        })
    }

    /// Adds to what comes from a port the inputs of the draft that it is: `from`.
    fn name(&self, heard: &mut [Value], plugged: Option<&Plugged>) {
        let (Some(devices), Some(plugged)) = (&self.devices, plugged) else {
            return;
        };
        let mut known = BTreeMap::new();
        for one in heard {
            let Some(port) = one["port"].as_str() else {
                continue;
            };
            let from = known
                .entry(port.to_owned())
                .or_insert_with(|| json!(devices.of_port(plugged, port)));
            one["from"] = from.clone();
        }
    }

    /// Begins or stops to receive what comes from the devices.
    pub fn listen(&mut self, controls: bool, pins: bool) {
        let mut shared = self.watch.lock();
        let wanted = Wanted {
            controls: controls.into(),
            pins: pins.into(),
            ..self.wanted
        };
        shared.change(&mut self.wanted, wanted);
        self.next = shared.heard.end();
    }

    /// Begins or stops to receive what goes through the engine.
    pub fn log(&mut self, on: bool) {
        let mut shared = self.watch.lock();
        let wanted = Wanted {
            log: on.into(),
            ..self.wanted
        };
        shared.change(&mut self.wanted, wanted);
        self.line = shared.logged.end();
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        self.listen(false, false);
        self.log(false);
        self.watch.lock().pages -= 1;
    }
}

/// When the files were written, and their sizes.
type Marks = BTreeMap<PathBuf, (SystemTime, u64)>;

struct Follower<'a> {
    watch: &'a Watch,
    dir: &'a Path,
    folders: &'a dyn Fn() -> Vec<PathBuf>,
    engine: Option<Engine>,
    /// Without a configuration, the engine has no value to give.
    has_values: bool,
    /// The switch that locks the pages, while it is on.
    switch: Option<String>,
    marks: Option<Marks>,
    load: Load,
    outputs: Outputs,
    /// Whether the engine is already listening: what it noted before that is
    /// old.
    listens: bool,
    /// The same for the free pins.
    searches: bool,
    /// The same for the log.
    logs: bool,
    /// Not to say it again and again.
    problem: Option<String>,
}

impl<'a> Follower<'a> {
    fn new(watch: &'a Watch, dir: &'a Path, folders: &'a dyn Fn() -> Vec<PathBuf>) -> Self {
        Self {
            watch,
            dir,
            folders,
            engine: None,
            has_values: false,
            switch: None,
            marks: None,
            load: Load::default(),
            outputs: Outputs::default(),
            listens: false,
            searches: false,
            logs: false,
            problem: None,
        }
    }

    fn follow(&mut self, tick: u32) {
        if tick.is_multiple_of(STATE) {
            self.read_state();
        }
        self.read_values(tick.is_multiple_of(SLOW));
        // Once the page knows whether it is on stage.
        if tick.is_multiple_of(SLOW) {
            self.read_files();
        }
        self.listen();
        self.log();
        if tick.is_multiple_of(SLOW) {
            let engine = self.engine.as_ref().and_then(|engine| engine.process);
            let cpu = self.load.measure(engine);
            let load = json!({ "cpu": cpu, "outputs": self.outputs.shares });
            self.watch.tell(Topic::Load, "load", &load.to_string());
        }
        // An engine that has just started is asked at once.
        let is_new = self.engine.is_some() && self.watch.lock().plugged.is_none();
        if is_new || tick.is_multiple_of(SLOW) {
            let plugged = self.ask_more("ports");
            let plugged = plugged.and_then(Result::ok);
            self.watch.plug(plugged.as_ref().and_then(Plugged::read));
        }
    }

    fn read_files(&mut self) {
        let marks = marks(self.dir);
        if self.marks.as_ref() == Some(&marks) {
            return;
        }
        self.marks = Some(marks);
        let config = shown(self.dir, config::overview(self.dir));
        self.watch.tell(Topic::Config, "config", &config);
    }

    fn read_state(&mut self) {
        let mut problem = None;
        if self.engine.is_none() {
            match Engine::find(&(self.folders)(), self.dir) {
                Ok(engine) => self.engine = engine,
                Err(several) => problem = Some(several),
            }
        }
        let state = self.ask("state");
        self.has_values = state
            .as_ref()
            .is_some_and(|state| state["problem"].is_null());
        if !self.has_values {
            // Nobody could unlock the pages to see what is wrong.
            self.switch = None;
        }
        let engine = match &state {
            Some(state) => json!({
                "runs": true,
                "problem": state["problem"],
                "scenes": state["scenes"],
                "devices": state["devices"],
            }),
            None => json!({ "runs": false, "problem": problem }),
        };
        self.watch
            .tell(Topic::Engine, "engine", &engine.to_string());
    }

    fn read_values(&mut self, measured: bool) {
        let mut live = if self.has_values {
            self.ask("live")
        } else {
            None
        };
        // They change with each message: the page only needs their rate.
        let outputs = live.as_mut().map(|live| live["outputs"].take());
        if let Some(live) = live.as_mut().and_then(Value::as_object_mut) {
            live.remove("outputs");
            // An engine that is only late says nothing: the switch has not moved.
            self.switch = match live.remove("stage") {
                Some(Value::String(switch)) => Some(switch),
                _ => None,
            };
        }
        let switch = self.switch.clone();
        self.watch.change_stage(|stage| stage.switch = switch);
        if measured {
            self.outputs
                .measure(outputs.unwrap_or_default(), Instant::now());
        }
        let live = live.unwrap_or_default();
        self.watch.tell(Topic::Live, "live", &live.to_string());
    }

    fn listen(&mut self) {
        let wanted = self.watch.lock().listening;
        let mut ask = |call, is_wanted: bool| is_wanted.then(|| self.ask_more(call)).flatten();
        let controls = ask("listen", wanted.controls > 0).and_then(Result::ok);
        let (pins, problem) = match ask("pins", wanted.pins > 0) {
            Some(Ok(pins)) => (Some(pins), None),
            Some(Err(problem)) => (None, Some(problem)),
            None => (None, None),
        };
        let mut heard = Vec::new();
        for (answer, listens) in [(controls, &mut self.listens), (pins, &mut self.searches)] {
            let was_listening = std::mem::replace(listens, answer.is_some());
            if let Some(Value::Array(more)) = answer
                && was_listening
            {
                heard.extend(more);
            }
        }
        if self.problem != problem {
            heard.extend(problem.iter().map(|problem| json!({ "problem": problem })));
            self.problem = problem;
        }
        self.watch.hear(heard);
    }

    fn log(&mut self) {
        let is_wanted = self.watch.lock().listening.log > 0;
        // Without a configuration, nothing goes through.
        let is_wanted = is_wanted && self.has_values;
        let asked = is_wanted.then(|| self.ask_more("log")).flatten();
        let mut answer = asked.and_then(Result::ok);
        let was_logging = std::mem::replace(&mut self.logs, answer.is_some());
        if let Some(answer) = answer.as_mut().filter(|_| was_logging)
            && let Value::Array(mut lines) = answer["lines"].take()
        {
            // The last ones had no room.
            lines.extend(missed_line(answer["missed"].as_u64().unwrap_or(0)));
            self.watch.log(lines);
        }
    }

    /// What an engine may not know: it can be older than this program, until it is
    /// started again. It is only looked for again if it does not answer. `None`
    /// without an engine.
    fn ask_more(&mut self, call: &str) -> Option<Result<Value, String>> {
        let engine = self.engine.as_mut()?;
        let answer = engine.ask(&json!({ "call": call }));
        if engine.is_lost {
            self.engine = None;
            self.has_values = false;
        }
        Some(answer)
    }

    /// An engine that does not answer is looked for again.
    fn ask(&mut self, call: &str) -> Option<Value> {
        let answer = self.engine.as_mut()?.ask(&json!({ "call": call }));
        if answer.is_err() {
            self.engine = None;
            self.has_values = false;
        }
        answer.ok()
    }
}

/// How much goes through each output.
#[derive(Default)]
struct Outputs {
    last: Option<(Instant, Value)>,
    /// For each one, `rate`, in messages per second. For a DIN socket, `cable`
    /// is the part of the time when it is busy, and `late` is in seconds.
    shares: Value,
}

impl Outputs {
    fn measure(&mut self, outputs: Value, now: Instant) {
        let shares = outputs.as_object().map(|all| {
            let shares = all.iter().map(|(name, output)| {
                let last = self.last.as_ref();
                let since = |key: &str| {
                    let (then, last) = last?;
                    let passed = now.duration_since(*then).as_secs_f64();
                    let change = output[key].as_f64()? - last[name][key].as_f64()?;
                    // Less than before after a reload.
                    (passed > 0.0 && change >= 0.0).then_some(change / passed)
                };
                let rate = since("messages").map(f64::round);
                let cable = since("busy").map(|share| (share * 100.0).round() / 100.0);
                let share = json!({ "rate": rate, "cable": cable, "late": output["late"] });
                (name.clone(), share)
            });
            shares.collect::<serde_json::Map<_, _>>()
        });
        self.shares = shares.map_or(Value::Null, Value::Object);
        self.last = Some((now, outputs));
    }
}

fn marks(dir: &Path) -> Marks {
    let patches = fs::read_dir(dir.join("patches"));
    let patches = patches.into_iter().flatten().flatten();
    let patches = patches.map(|entry| entry.path());
    let patches = patches.filter(|file| file.extension().is_some_and(|end| end == "toml"));
    let files = ["hardware.toml", "setup.toml"].map(|name| dir.join(name));
    let marks = files.into_iter().chain(patches).filter_map(|file| {
        let about = fs::metadata(&file).ok()?;
        Some((file, (about.modified().ok()?, about.len())))
    });
    marks.collect()
}

#[cfg(test)]
mod tests {
    use midiweaver_core::midi::Message;
    use midiweaver_core::router::Router;
    use midiweaver_io::midi::Port;

    use crate::control::tests::{folder, on_stage, run, run_config};
    use crate::engine::Event;
    use crate::explorer::Plug;

    use super::*;

    #[test]
    fn the_stage_locks_every_page() {
        let folder = folder("watch-stage");
        let config = on_stage();
        let (socket, _, engine, play) = run_config(&folder, "stage", &config);
        let push = Router::new(&config).input("push").unwrap();
        play.send(Event::Initial(push, true)).unwrap();
        let watch = Watch::start(Path::new("/x/stage"), there(&folder));
        let mut page = watch.page();
        let mut names = Vec::new();
        let mut wait = |on: bool, switch: Value| {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(10) {
                let mut is_there = false;
                for text in page.news() {
                    let news: Value = serde_json::from_str(&text).unwrap();
                    names.extend(news.as_object().unwrap().keys().cloned());
                    is_there |= news["stage"] == json!({ "on": on, "switch": switch });
                }
                if is_there {
                    return;
                }
                thread::sleep(TICK);
            }
            panic!("never {on} by {switch}");
        };
        wait(true, json!("push"));
        // A page cannot unlock what the switch locks.
        watch.set_stage(true);
        watch.set_stage(false);
        assert!(watch.is_on_stage());
        play.send(Event::Initial(push, false)).unwrap();
        wait(false, Value::Null);
        // With a page, the switch being off.
        watch.set_stage(true);
        wait(true, Value::Null);
        watch.set_stage(false);
        wait(false, Value::Null);
        // An engine that is gone does not keep the pages locked.
        play.send(Event::Initial(push, true)).unwrap();
        wait(true, json!("push"));
        play.send(Event::Panic).unwrap();
        engine.join().unwrap();
        drop(socket);
        wait(false, Value::Null);
        let place = |name: &str| names.iter().position(|other| other == name).unwrap();
        assert!(place("stage") < place("config"));
        fs::remove_dir_all(folder).unwrap();
    }

    /// Like `/run/midiweaver-pi`, which comes and goes with the service.
    fn there(folder: &Path) -> impl Fn() -> Vec<PathBuf> + Send + 'static {
        let folder = folder.to_owned();
        move || {
            folder
                .exists()
                .then(|| folder.clone())
                .into_iter()
                .collect()
        }
    }

    #[test]
    fn a_page_follows_the_engine() {
        let folder = folder("watch");
        let folders = [folder.clone()];
        let watch = Watch::start(Path::new("/x/06-scenes"), there(&folder));
        let (mut page, finds_pins) = (watch.page(), std::cell::Cell::new(false));
        page.look_for(&json!({ "inputs": { "keys": { "type": "midi", "device": "MPK" } } }));
        // The last news of each kind: some only come once.
        let mut last = serde_json::Map::new();
        let mut wait = |name: &str, is_wanted: &dyn Fn(&Value) -> bool| {
            let start = Instant::now();
            page.listen(false, finds_pins.get());
            while start.elapsed() < Duration::from_secs(10) {
                for text in page.news() {
                    let news: Value = serde_json::from_str(&text).unwrap();
                    last.extend(news.as_object().unwrap().clone());
                }
                if let Some(news) = last.get(name).filter(|news| is_wanted(news)) {
                    return news.clone();
                }
                thread::sleep(TICK);
            }
            panic!("nothing about `{name}`");
        };
        wait("engine", &|engine| engine["runs"] == false);
        let (socket, _, _) = run(&folder, "06-scenes");
        let engine = wait("engine", &|engine| engine["runs"] == true);
        assert_eq!(engine["scenes"], json!(["verse", "chorus"]));
        assert_eq!(
            wait("live", &Value::is_object),
            json!({ "scene": "verse", "tempo": null, "values": {}, "messages": { "controller": 0, "keyboard": 0 } })
        );
        // Several times, since the first ones cannot be compared with anything.
        let load = wait("load", &|load| load["outputs"]["synth"]["rate"] == 0.0);
        assert!(load["cpu"]["engine"].is_number());
        let mut engine = Engine::find(&folders, Path::new("/x/06-scenes"))
            .unwrap()
            .unwrap();
        let chorus = json!({ "call": "scene", "name": "chorus" });
        engine.ask(&chorus).unwrap();
        wait("live", &|live| live["scene"] == "chorus");
        // It also says what is plugged in.
        wait("ports", &|ports| ports["inputs"]["keys"]["state"] == "here");
        // And it finds what is wired to a free pin.
        finds_pins.set(true);
        wait("heard", &|heard| {
            *heard == json!([{ "type": "pin", "pin": 17 }])
        });
        finds_pins.set(false);
        // This engine ends with a panic, and no longer has values.
        engine.ask(&json!({ "call": "panic" })).unwrap();
        wait("live", &Value::is_null);
        drop(socket);
        // Nobody can any more.
        wait("ports", &Value::is_null);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_page_receives_what_is_new() {
        let watch = Watch::default();
        let mut page = watch.page();
        assert_eq!(page.news(), Vec::<Utf8Bytes>::new());
        watch.tell(Topic::Live, "live", "1");
        watch.tell(Topic::Config, "config", "{}");
        assert_eq!(page.news(), ["{\"config\":{}}", "{\"live\":1}"]);
        watch.tell(Topic::Live, "live", "1");
        assert!(page.news().is_empty());
        watch.tell(Topic::Live, "live", "2");
        watch.tell(Topic::Live, "live", "3");
        // Only the last one: a slow page does not run late.
        assert_eq!(page.news(), ["{\"live\":3}"]);
        // Another one begins with everything.
        assert_eq!(watch.page().news().len(), 2);
        assert_eq!(watch.lock().pages, 1);
        drop(page);
        assert_eq!(watch.lock().pages, 0);
    }

    #[test]
    fn only_a_page_that_listens_hears() {
        let watch = Watch::default();
        let [mut page, mut other] = [watch.page(), watch.page()];
        watch.hear(vec![json!(1)]);
        page.listen(true, false);
        assert!(page.news().is_empty());
        watch.hear(vec![json!(2), json!(3)]);
        assert_eq!(page.news(), ["{\"heard\":[2,3]}"]);
        assert!(page.news().is_empty());
        assert!(other.news().is_empty());
        let one = |controls, pins| Wanted {
            controls,
            pins,
            log: 0,
        };
        assert_eq!(watch.lock().listening, one(1, 0));
        other.listen(false, true);
        page.listen(true, false);
        assert_eq!(watch.lock().listening, one(1, 1));
        // A page that is slow loses the oldest ones.
        watch.hear((0..1000).map(Value::from).collect());
        let news: Value = serde_json::from_str(&page.news()[0]).unwrap();
        let heard = news["heard"].as_array().unwrap();
        assert_eq!((heard.len(), &heard[0]), (HEARD, &json!(1000 - HEARD)));
        page.listen(false, false);
        drop(other);
        assert_eq!(watch.lock().listening, one(0, 0));
    }

    #[test]
    fn a_page_that_wants_the_log_receives_it_all_or_how_much_is_missing() {
        let watch = Watch::default();
        let [mut page, mut other] = [watch.page(), watch.page()];
        watch.log(vec![json!(1)]);
        page.log(true);
        other.listen(true, false);
        assert!(page.news().is_empty());
        watch.log(vec![json!(2), json!(3)]);
        assert_eq!(page.news(), ["{\"log\":[2,3]}"]);
        assert!(page.news().is_empty());
        assert!(other.news().is_empty());
        // One does not change the other.
        page.listen(true, false);
        watch.log((0..LOGGED + 5).map(Value::from).collect());
        let news: Value = serde_json::from_str(&page.news()[0]).unwrap();
        let lines = news["log"].as_array().unwrap();
        assert_eq!(lines.len(), LOGGED + 1);
        let first = [json!({ "type": "missed", "value": 5 }), json!(5)];
        assert_eq!(lines[..2], first);
        assert_eq!(watch.lock().listening.log, 1);
        drop(page);
        assert_eq!(watch.lock().listening.log, 0);
    }

    #[test]
    fn the_log_of_the_engine_reaches_the_pages() {
        let folder = folder("watch-log");
        let config = crate::test_support::config("00-passthrough");
        let (socket, _, _, play) = run_config(&folder, "00-passthrough", &config);
        let folders = || vec![folder.clone()];
        let watch = Watch::default();
        let mut page = watch.page();
        let mut follower = Follower::new(&watch, Path::new("/x/00-passthrough"), &folders);
        let keyboard = Router::new(&config).input("keyboard").unwrap();
        let note = |note| {
            let message = Message::parse(&[0x90, note, 100]).unwrap();
            play.send(Event::Midi(keyboard, message)).unwrap();
        };
        let notes = |page: &mut Page| -> Vec<u64> {
            let news = page.news().into_iter();
            let news = news.map(|text| serde_json::from_str::<Value>(&text).unwrap());
            let lines = news.filter_map(|news| news["log"].as_array().cloned());
            lines
                .flatten()
                .filter_map(|line| line["note"].as_u64())
                .collect()
        };
        follower.follow(0);
        note(1);
        follower.follow(1);
        assert!(notes(&mut page).is_empty());
        // The first answer makes room.
        page.log(true);
        follower.follow(2);
        note(2);
        follower.follow(3);
        assert_eq!(notes(&mut page), [2, 2]);
        // What came while nobody wanted it is old.
        page.log(false);
        follower.follow(4);
        note(3);
        page.log(true);
        follower.follow(5);
        note(4);
        follower.follow(6);
        assert_eq!(notes(&mut page), [4, 4]);
        drop(socket);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn each_page_finds_the_devices_of_its_draft() {
        let port = |name: &str| Plug {
            port: Port {
                id: name.into(),
                name: name.into(),
                usb: None,
            },
            sends: true,
            receives: false,
        };
        let plugged = |names: &[&str]| {
            Some(Plugged {
                midi: names.iter().map(|name| port(name)).collect(),
                ..Plugged::default()
            })
        };
        let keys =
            |device: &str| json!({ "inputs": { "keys": { "type": "midi", "device": device } } });
        let news = |page: &mut Page| -> Vec<Value> {
            let news = page.news();
            let read = |text: &Utf8Bytes| serde_json::from_str(text).unwrap();
            news.iter().map(read).collect()
        };
        let watch = Watch::default();
        let [mut page, mut other] = [watch.page(), watch.page()];
        page.look_for(&keys("MPK"));
        other.look_for(&keys("Pads"));
        // No engine has said anything yet.
        for page in [&mut page, &mut other] {
            assert_eq!(page.news(), ["{\"ports\":null}"]);
            assert!(page.news().is_empty());
        }
        watch.plug(plugged(&["MPK"]));
        let state = |news: &[Value]| news[0]["ports"]["inputs"]["keys"]["state"].clone();
        assert_eq!(state(&news(&mut page)), "here");
        assert_eq!(state(&news(&mut other)), "away");
        watch.plug(plugged(&["MPK"]));
        page.look_for(&keys("MPK"));
        assert!(page.news().is_empty());

        page.listen(true, false);
        other.listen(true, false);
        watch.hear(vec![
            json!({ "port": "MPK" }),
            json!({ "input": "pot" }),
            json!({ "port": "Pads" }),
        ]);
        assert_eq!(
            news(&mut page)[0]["heard"],
            json!([{ "port": "MPK", "from": ["keys"] }, { "input": "pot" }, { "port": "Pads", "from": [] }])
        );
        assert_eq!(news(&mut other)[0]["heard"][0]["from"], json!([]));
        // The draft changes, then what is plugged in.
        page.look_for(&keys("Pads"));
        assert_eq!(state(&news(&mut page)), "away");
        watch.plug(plugged(&["MPK", "Pads"]));
        assert_eq!(state(&news(&mut page)), "here");
        // The engine stops.
        watch.plug(None);
        assert_eq!(page.news(), ["{\"ports\":null}"]);
    }

    #[test]
    fn the_traffic_is_measured_between_two_looks() {
        let mut outputs = Outputs::default();
        let start = Instant::now();
        let look = |messages: u32, busy: f64, late: f64| json!({ "a": { "messages": messages, "busy": busy, "late": late }, "b": { "messages": messages } });
        outputs.measure(look(10, 1.0, 0.0), start);
        assert_eq!(
            outputs.shares["a"],
            json!({ "rate": null, "cable": null, "late": 0.0 })
        );
        outputs.measure(look(34, 1.62, 0.4), start + Duration::from_secs(2));
        assert_eq!(
            outputs.shares["a"],
            json!({ "rate": 12.0, "cable": 0.31, "late": 0.4 })
        );
        assert_eq!(
            outputs.shares["b"],
            json!({ "rate": 12.0, "cable": null, "late": null })
        );
        // The engine has begun again.
        outputs.measure(look(3, 0.1, 0.0), start + Duration::from_secs(3));
        assert_eq!(outputs.shares["b"]["rate"], Value::Null);
        outputs.measure(Value::Null, start + Duration::from_secs(4));
        assert_eq!(outputs.shares, Value::Null);
    }
}
