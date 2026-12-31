//! Follows the engine and the files for all the pages at once, and only while
//! there is one.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use midiweaver_core::config::{self, ConfigError};
use serde_json::{Value, json};
use tungstenite::Utf8Bytes;

use super::load::Load;
use crate::control::Engine;

/// How often the live values are read.
pub const TICK: Duration = Duration::from_millis(50);
/// The state of the engine changes less often.
const STATE: u32 = 5;
/// The files and the load.
const SLOW: u32 = 20;

/// What a page receives, each time that it changes. Each is a whole message.
#[derive(Clone, Copy)]
enum Topic {
    /// `config`: what the files say, or their errors.
    Config,
    /// `engine`: whether it runs, and its devices.
    Engine,
    /// `live`: the scene and the values.
    Live,
    /// `load`: how busy the processor and the outputs are.
    Load,
}

const TOPICS: usize = 4;

#[derive(Clone, Default)]
struct Topical {
    text: Utf8Bytes,
    /// 0 before the first one.
    version: u64,
}

#[derive(Default)]
struct Shared {
    topics: [Topical; TOPICS],
    pages: usize,
}

/// Cloning gives another handle on the same news.
#[derive(Clone, Default)]
pub struct Watch(Arc<(Mutex<Shared>, Condvar)>);

/// A page that is open. It knows what it has already received.
pub struct Page {
    watch: Watch,
    seen: [u64; TOPICS],
}

impl Watch {
    /// `folders` are those where an engine may have its socket.
    pub fn start(dir: &Path, folders: &[PathBuf]) -> Self {
        let watch = Self::default();
        let (own, dir, folders) = (watch.clone(), dir.to_owned(), folders.to_owned());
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
    }

    fn tell(&self, topic: Topic, name: &str, content: &str) {
        let text = format!("{{\"{name}\":{content}}}");
        let topic = &mut self.lock().topics[topic as usize];
        if topic.text.as_str() != text {
            topic.text = text.into();
            topic.version += 1;
        }
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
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
        news.collect()
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        self.watch.lock().pages -= 1;
    }
}

/// When the files were written, and their sizes.
type Marks = BTreeMap<PathBuf, (SystemTime, u64)>;

struct Follower<'a> {
    watch: &'a Watch,
    dir: &'a Path,
    folders: &'a [PathBuf],
    engine: Option<Engine>,
    /// Without a configuration, the engine has no value to give.
    has_values: bool,
    marks: Option<Marks>,
    load: Load,
    outputs: Outputs,
}

impl<'a> Follower<'a> {
    fn new(watch: &'a Watch, dir: &'a Path, folders: &'a [PathBuf]) -> Self {
        Self {
            watch,
            dir,
            folders,
            engine: None,
            has_values: false,
            marks: None,
            load: Load::default(),
            outputs: Outputs::default(),
        }
    }

    fn follow(&mut self, tick: u32) {
        if tick.is_multiple_of(SLOW) {
            self.read_files();
        }
        if tick.is_multiple_of(STATE) {
            self.read_state();
        }
        self.read_values(tick.is_multiple_of(SLOW));
        if tick.is_multiple_of(SLOW) {
            let engine = self.engine.as_ref().and_then(|engine| engine.process);
            let cpu = self.load.measure(engine);
            let load = json!({ "cpu": cpu, "outputs": self.outputs.shares });
            self.watch.tell(Topic::Load, "load", &load.to_string());
        }
    }

    fn read_files(&mut self) {
        let marks = marks(self.dir);
        if self.marks.as_ref() == Some(&marks) {
            return;
        }
        self.marks = Some(marks);
        let content = match config::overview(self.dir) {
            Ok(overview) => serde_json::to_string(&overview),
            Err(errors) => serde_json::to_string(&json!({ "errors": self.explain(&errors) })),
        };
        if let Ok(content) = content {
            self.watch.tell(Topic::Config, "config", &content);
        }
    }

    fn explain(&self, errors: &[ConfigError]) -> Vec<Value> {
        let errors = errors.iter().map(|error| {
            let file = error.file.strip_prefix(self.dir).unwrap_or(&error.file);
            json!({
                "file": file.to_string_lossy(),
                "line": error.line,
                "reason": error.reason,
            })
        });
        errors.collect()
    }

    fn read_state(&mut self) {
        let mut problem = None;
        if self.engine.is_none() {
            match Engine::find(self.folders, self.dir) {
                Ok(engine) => self.engine = engine,
                Err(several) => problem = Some(several),
            }
        }
        let state = self.ask("state");
        self.has_values = state
            .as_ref()
            .is_some_and(|state| state["problem"].is_null());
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
        }
        if measured {
            self.outputs
                .measure(outputs.unwrap_or_default(), Instant::now());
        }
        let live = live.unwrap_or_default();
        self.watch.tell(Topic::Live, "live", &live.to_string());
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
    use crate::control::tests::{folder, run};

    use super::*;

    #[test]
    fn a_page_follows_the_engine() {
        let folder = folder("watch");
        let folders = [folder.clone()];
        let watch = Watch::start(Path::new("/x/06-scenes"), &folders);
        let mut page = watch.page();
        let mut waiting = std::collections::VecDeque::new();
        let mut wait = |name: &str, is_wanted: &dyn Fn(&Value) -> bool| {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(10) {
                waiting.extend(page.news());
                while let Some(text) = waiting.pop_front() {
                    let mut news: Value = serde_json::from_str(&text).unwrap();
                    if news.get(name).is_some_and(is_wanted) {
                        return news[name].take();
                    }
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
            json!({ "scene": "verse", "values": {}, "messages": { "controller": 0, "keyboard": 0 } })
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
        // This engine ends with a panic, and no longer has values.
        engine.ask(&json!({ "call": "panic" })).unwrap();
        wait("live", &Value::is_null);
        drop(socket);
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
