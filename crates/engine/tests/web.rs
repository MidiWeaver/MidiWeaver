//! A browser of the local network, against the real programs.

use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use proptest::sample::{Index, select};
use proptest::test_runner::TestRunner;
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::{Message, WebSocket};

const PATIENCE: Duration = Duration::from_secs(10);

/// Stopped at the end of the test, even if it fails.
struct Program(Child);

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Site {
    folder: PathBuf,
    port: u16,
    web: Program,
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn midiweaver(folder: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_midiweaver"));
    command.args(args).current_dir(folder);
    for name in ["XDG_RUNTIME_DIR", "XDG_STATE_HOME"] {
        command.env(name, folder.join("system"));
    }
    command
}

/// `name` must be unique, because tests run in parallel.
fn site(name: &str) -> Site {
    let folder = std::env::temp_dir().join(format!("midiweaver-{}-web-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("page/assets")).unwrap();
    fs::create_dir_all(folder.join("system")).unwrap();
    fs::write(folder.join("page/index.html"), "<p>hello").unwrap();
    fs::write(folder.join("page/assets/a.js"), "1").unwrap();
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/06-scenes");
    fs::create_dir_all(folder.join("config/patches")).unwrap();
    for part in ["", "patches"] {
        for file in fs::read_dir(example.join(part)).into_iter().flatten() {
            let file = file.unwrap().path();
            if file.extension().is_some_and(|end| end == "toml") {
                let to = folder.join("config").join(part);
                fs::copy(&file, to.join(file.file_name().unwrap())).unwrap();
            }
        }
    }
    let args = ["web", "config", "--port", "0", "--page", "page"];
    let web = midiweaver(&folder, &args).stdout(Stdio::piped()).spawn();
    let mut web = Program(web.unwrap());
    let mut line = String::new();
    BufReader::new(web.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let port = line.trim().rsplit(':').next().unwrap().parse().unwrap();
    Site { folder, port, web }
}

impl Site {
    /// Runs the same folder.
    fn engine(&self) -> Program {
        let mut command = midiweaver(&self.folder, &["run", "config", "--wait"]);
        Program(command.stderr(Stdio::null()).spawn().unwrap())
    }

    fn code(&self, args: &[&str]) -> String {
        let args = [&["web-code"], args].concat();
        let output = midiweaver(&self.folder, &args).output().unwrap();
        String::from_utf8(output.stdout).unwrap().trim().into()
    }

    /// The status, and the whole answer.
    fn ask(&self, request: &str, headers: &str, body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let length = body.len();
        let text = format!(
            "{request} HTTP/1.1\r\nHost: pi.local\r\nContent-Length: {length}\r\n{headers}\r\n{body}"
        );
        stream.write_all(text.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        (answer[9..12].parse().unwrap(), answer)
    }

    /// Gives the code, and returns the header with the key.
    fn enter(&self) -> String {
        let code = self.code(&[]);
        let (status, answer) = self.ask("POST /api/session", OURS, &code);
        assert_eq!(status, 204);
        let line = answer.lines().find(|line| line.starts_with("Set-Cookie: "));
        let cookie = line.unwrap().strip_prefix("Set-Cookie: ").unwrap();
        assert!(cookie.ends_with("; HttpOnly; SameSite=Strict"), "{cookie}");
        format!("Cookie: {}\r\n", cookie.split(';').next().unwrap())
    }

    fn open(&self, key: &str) -> Live {
        let address = format!("ws://127.0.0.1:{}/api/live", self.port);
        let mut request = address.into_client_request().unwrap();
        let origin = format!("http://127.0.0.1:{}", self.port);
        let headers = request.headers_mut();
        headers.insert("Origin", origin.parse().unwrap());
        let key = key.trim().strip_prefix("Cookie: ").unwrap();
        headers.insert("Cookie", key.parse().unwrap());
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        Live(tungstenite::client(request, Steady(stream)).unwrap().0)
    }
}

/// The computer that runs the tests can freeze them too.
struct Steady(TcpStream);

impl Read for Steady {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.0.read(buffer) {
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                result => return result,
            }
        }
    }
}

impl Write for Steady {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

struct Live(WebSocket<Steady>);

impl Live {
    /// Waits for what `name` says to be as wanted.
    fn wait(&mut self, name: &str, is_wanted: impl Fn(&Value) -> bool) -> Value {
        let start = Instant::now();
        while start.elapsed() < PATIENCE {
            if let Message::Text(text) = self.0.read().unwrap() {
                let mut news: Value = serde_json::from_str(&text).unwrap();
                if news.get(name).is_some_and(&is_wanted) {
                    return news[name].take();
                }
            }
        }
        panic!("nothing about `{name}`");
    }

    fn call(&mut self, request: &Value) {
        self.0.send(Message::text(request.to_string())).unwrap();
    }
}

const OURS: &str = "Origin: http://pi.local\r\n";

#[test]
fn the_code_opens_the_page() {
    let site = site("code");
    // The page itself has nothing to hide.
    let (status, answer) = site.ask("GET /", "", "");
    assert_eq!(status, 200);
    assert!(answer.ends_with("\r\n\r\n<p>hello"));
    assert!(answer.contains("\r\nContent-Security-Policy: default-src 'self';"));
    let (status, answer) = site.ask("GET /assets/a.js", "", "");
    assert!(status == 200 && answer.contains("text/javascript"));
    for path in ["/config/setup.toml", "/../config/setup.toml", "/assets"] {
        assert_eq!(site.ask(&format!("GET {path}"), "", "").0, 404);
    }
    assert_eq!(site.ask("PUT /", "", "").0, 405);

    let session = |key: &str| site.ask("GET /api/session", key, "").0;
    assert_eq!(session(""), 401);
    let start = Instant::now();
    assert_eq!(site.ask("POST /api/session", OURS, "1234-5678").0, 401);
    assert!(start.elapsed() >= Duration::from_secs(1));
    let code = site.code(&[]);
    for headers in ["", "Origin: http://example.com\r\n"] {
        assert_eq!(site.ask("POST /api/session", headers, &code).0, 403);
    }
    let key = site.enter();
    assert_eq!(session(&key), 204);

    // Neither another site nor someone without the code.
    let live = |headers: &str| site.ask("GET /api/live", headers, "").0;
    assert_eq!(live(&key), 403);
    assert_eq!(live(&format!("{key}Origin: http://example.com\r\n")), 403);
    assert_eq!(live(OURS), 401);
    assert_eq!(live(&format!("{key}{OURS}")), 400);

    assert_ne!(site.code(&["--new"]), code);
    assert_eq!(session(&key), 401);
    assert_eq!(session(&site.enter()), 204);
}

#[test]
fn a_page_follows_the_files() {
    let site = site("live");
    let mut page = site.open(&site.enter());
    let config = page.wait("config", |_| true);
    assert_eq!(config["routes"][0]["scene"], "verse");
    page.wait("engine", |engine| engine["runs"] == false);
    page.call(&json!({ "call": "scene", "name": "chorus" }));
    page.wait("failed", |why| why == "MidiWeaver is not running");

    page.call(&json!({ "call": "reload" }));
    page.wait("failed", |why| why == "unknown call");
    page.wait("load", |load| load["cpu"]["web"].is_number());

    let din = json!({ "type": "midi_din", "port": "ttyAMA99" });
    page.call(&json!({ "call": "devices", "inputs": { "keys": din } }));
    page.wait("ports", Value::is_null);

    fs::write(site.folder.join("config/setup.toml"), "\n[[routes]]\nx = 1").unwrap();
    let config = page.wait("config", |config| config["errors"].is_array());
    assert_eq!(config["errors"][0]["file"], "setup.toml");
    assert_eq!(config["errors"][0]["line"], 3);

    // An engine that waits for a right configuration already sees the devices.
    let mut engine = site.engine();
    let ports = page.wait("ports", Value::is_object);
    assert_eq!(ports["inputs"]["keys"]["state"], "away");
    engine.0.kill().unwrap();
    page.wait("ports", Value::is_null);
}

/// As when the system freezes it for a while: what waits for the network is
/// then interrupted.
#[test]
fn a_pause_does_not_close_a_page() {
    let site = site("pause");
    let mut page = site.open(&site.enter());
    page.wait("config", |_| true);
    let id = site.web.0.id();
    for _ in 0..10 {
        for signal in ["STOP", "CONT"] {
            let kill = format!("kill -{signal} {id}");
            assert!(
                Command::new("sh")
                    .args(["-c", &kill])
                    .status()
                    .unwrap()
                    .success()
            );
            thread::sleep(Duration::from_millis(20));
        }
    }
    page.call(&json!({ "call": "reload" }));
    page.wait("failed", |why| why == "unknown call");
}

/// Values that are often forgotten.
fn odd() -> impl Strategy<Value = Value> {
    let long = "x".repeat(1000);
    let odd = json!([
        null, true, false, 0, -1, 1, 0.5, 127, 128, 65536, 9_007_199_254_740_993_i64, i64::MIN, u64::MAX,
        1e300, "", "é", "\u{0}", "0", "nan", "1bpm", "120bpm", "1/4", "keys", "../setup.toml",
        "patches/new.toml", "/etc/hostname", long, [], [[]], [0], {}, { "": null }, { "a": { "b": 1 } },
    ]);
    select(odd.as_array().unwrap().clone())
}

/// Every value in `value`, itself included.
fn count(value: &Value) -> usize {
    1 + match value {
        Value::Array(all) => all.iter().map(count).sum(),
        Value::Object(all) => all.values().map(count).sum::<usize>(),
        _ => 0,
    }
}

/// Puts `other` in the place of the value that has this number.
fn replace(value: &mut Value, place: &mut usize, other: &Value) {
    if *place == 0 {
        *value = other.clone();
    }
    // Once it is done, this number is never reached again.
    *place = place.wrapping_sub(1);
    match value {
        Value::Array(all) => all.iter_mut().for_each(|item| replace(item, place, other)),
        Value::Object(all) => all
            .values_mut()
            .for_each(|item| replace(item, place, other)),
        _ => {}
    }
}

/// One of `requests`, with a few other values in it.
fn damaged(requests: Vec<Value>) -> impl Strategy<Value = Value> {
    let changes = prop::collection::vec((any::<Index>(), odd()), 1..4);
    (select(requests), changes).prop_map(|(mut request, changes)| {
        for (place, other) in changes {
            let mut place = place.index(count(&request));
            replace(&mut request, &mut place, &other);
        }
        request
    })
}

fn runner(cases: u32) -> TestRunner {
    TestRunner::new(ProptestConfig {
        cases,
        failure_persistence: None,
        ..ProptestConfig::default()
    })
}

#[test]
fn any_draft_has_an_answer() {
    let site = site("noise");
    let key = site.enter();
    let config = site.open(&key).wait("config", |_| true);
    let files = &config["files"];
    let ours = format!("{key}{OURS}");
    let text = "[scenes.a]\n";
    let requests = vec![
        json!({ "from": files, "files": files }),
        json!({ "from": {}, "files": { "patches/new.toml": files["setup.toml"] }, "like": { "patches/new.toml": "setup.toml" } }),
        json!({ "from": {}, "files": {}, "texts": { "setup.toml": text }, "read": { "setup.toml": text } }),
    ];
    let before = fs::read_to_string(site.folder.join("config/setup.toml")).unwrap();
    let done = runner(300).run(&damaged(requests), |request| {
        let (status, answer) = site.ask("POST /api/check", &ours, &request.to_string());
        prop_assert!([200, 400].contains(&status), "{answer}");
        let (_, body) = answer.split_once("\r\n\r\n").unwrap();
        prop_assert!(serde_json::from_str::<Value>(body).is_ok(), "{body}");
        Ok(())
    });
    done.unwrap();
    let after = fs::read_to_string(site.folder.join("config/setup.toml")).unwrap();
    assert_eq!(after, before);
}

#[test]
fn any_call_leaves_the_page_open() {
    let site = site("calls");
    let key = site.enter();
    let through =
        json!([{ "node": "delay", "time": "1/8" }, { "node": "arpeggiator", "step": "1/16" }]);
    let patch = json!({
        "inputs": { "keys": "midi", "knob": "unipolar" },
        "outputs": { "out": "midi" },
        "flows": [
            { "from": "keys", "through": through, "to": "out" },
            { "from": "knob", "through": [{ "node": "to_cc", "cc": 7, "channel": 1 }], "to": "out" },
        ],
    });
    let begin = json!({ "call": "try", "id": 1, "patch": patch, "tempo": "120bpm", "sound": true });
    let requests = vec![
        begin.clone(),
        json!({ "call": "play", "input": "keys", "note": 60, "velocity": 100 }),
        json!({ "call": "turn", "name": "knob", "value": 0.5 }),
        json!({ "call": "listen", "controls": true, "pins": true }),
        json!({ "call": "log", "on": true }),
        json!({ "call": "devices", "inputs": { "keys": { "type": "midi", "device": "KeyStep", "usb_id": "1:1" } }, "outputs": { "synth": { "type": "midi_din", "port": "ttyAMA0" } } }),
        json!({ "call": "scene", "name": "verse" }),
    ];
    let calls = prop::collection::vec(damaged(requests), 20);
    let done = runner(20).run(&calls, |calls| {
        let mut page = site.open(&key);
        page.call(&begin);
        page.wait("trial", |trial| trial["flows"].is_array());
        for call in calls {
            page.call(&call);
        }
        page.call(&json!({ "call": "other" }));
        page.wait("failed", |why| why == "unknown call");
        Ok(())
    });
    done.unwrap();
}

#[test]
fn a_page_changes_the_files() {
    let site = site("draft");
    let key = site.enter();
    let config = site.open(&key).wait("config", |_| true);
    let from = json!({ "setup.toml": config["files"]["setup.toml"] });
    let mut files = from.clone();
    files["setup.toml"]["start"] = json!("chorus");
    let request = json!({ "from": from, "files": files }).to_string();
    let ask = |call: &str, headers: &str, body: &str| {
        let (status, answer) = site.ask(&format!("POST /api/{call}"), headers, body);
        let (_, body) = answer.split_once("\r\n\r\n").unwrap();
        (status, serde_json::from_str(body).unwrap_or(Value::Null))
    };
    // Neither another site nor someone without the code.
    let ours = format!("{key}{OURS}");
    for call in ["check", "apply"] {
        assert_eq!(ask(call, &key, &request).0, 403);
        assert_eq!(ask(call, OURS, "{}").0, 401);
        assert_eq!(ask(call, OURS, &" ".repeat(300)).0, 413);
        assert_eq!(ask(call, &ours, "x").0, 400);
    }
    assert_eq!(ask("texts", &key, "").0, 403);
    assert_eq!(ask("texts", OURS, "").0, 401);
    let (status, answer) = ask("texts", &ours, "");
    assert_eq!(status, 200);
    let text = answer["texts"]["setup.toml"].as_str().unwrap();
    assert!(text.contains("[scenes.chorus"), "{text}");
    let start = || {
        let text = fs::read_to_string(site.folder.join("config/setup.toml")).unwrap();
        text.contains("start = \"chorus\"")
    };
    let (status, answer) = ask("check", &ours, &request);
    assert_eq!((status, &answer["outdated"]), (200, &json!([])));
    assert_eq!(answer["config"]["files"]["setup.toml"]["start"], "chorus");
    assert!(!start());
    let (status, answer) = ask("apply", &ours, &request);
    assert_eq!((status, &answer["runs"]), (200, &json!(false)), "{answer}");
    assert!(start());
    // Someone else does the same from what it was.
    files["setup.toml"]["start"] = json!("verse");
    let late = json!({ "from": from, "files": files }).to_string();
    let answer = ask("apply", &ours, &late).1;
    assert_eq!(answer, json!({ "outdated": ["setup.toml"] }));
}

#[test]
fn a_page_tries_a_patch() {
    let site = site("trial");
    let mut page = site.open(&site.enter());
    let patch = |node: &str| {
        json!({
            "inputs": { "keys": "midi", "knob": "unipolar" },
            "outputs": { "out": "midi" },
            "flows": [
                { "from": "keys", "through": [{ "node": node, "semitones": 12 }], "to": "out" },
                { "from": "knob", "through": [{ "node": "to_cc", "cc": 7, "channel": 1 }], "to": "out" },
            ],
        })
    };
    let begin =
        |node: &str| json!({ "call": "try", "id": node, "patch": patch(node), "tempo": "120bpm" });
    page.call(&begin("transposed"));
    let wrong = page.wait("trial", |_| true);
    assert!(wrong["errors"][0].as_str().unwrap().contains("transposed"));
    page.call(&begin("transpose"));
    let rest = page.wait("trial", |_| true);
    assert_eq!(rest["id"], "transpose");
    assert_eq!(rest["flows"], json!([[null, null], [null, null]]));
    page.call(&json!({ "call": "turn", "name": "knob", "value": 1 }));
    page.call(&json!({ "call": "play", "input": "keys", "note": 60, "velocity": 100 }));
    let view = page.wait("trial", |trial| {
        trial["flows"][0][1]["midi"]["notes"] == json!([72])
    });
    assert_eq!(view["outputs"]["out"]["notes"], json!([72]));
    assert_eq!(view["flows"][1][0], json!({ "unipolar": 1.0 }));
    let cc = json!([{ "type": "cc", "channel": 1, "number": 7, "value": 127 }]);
    assert_eq!(view["outputs"]["out"]["last"], cc);
    page.call(&json!({ "call": "play", "input": "keys", "note": 60 }));
    page.wait("trial", |trial| {
        trial["outputs"]["out"]["notes"] == json!([])
    });
    // Neither the page nor the server stops for what makes no sense.
    for call in ["try", "play", "turn"] {
        page.call(&json!({ "call": call, "patch": null }));
    }
    page.call(&json!({ "call": "other" }));
    page.wait("failed", |reason| reason == "unknown call");
}

#[test]
fn nothing_can_be_changed_on_stage() {
    let site = site("stage");
    let key = site.enter();
    let mut page = site.open(&key);
    let mut other = site.open(&key);
    let config = page.wait("config", |_| true);
    let from = json!({ "setup.toml": config["files"]["setup.toml"] });
    let mut files = from.clone();
    files["setup.toml"]["start"] = json!("chorus");
    let request = json!({ "from": from, "files": files }).to_string();
    let apply = || {
        let (status, answer) = site.ask("POST /api/apply", &format!("{key}{OURS}"), &request);
        (status, answer.contains("nothing can be changed on stage"))
    };
    let attempt = json!({ "call": "try", "id": 1, "patch": { "inputs": {} }, "tempo": "" });
    let nothing = json!({ "call": "try", "id": 2, "patch": null });
    page.call(&attempt);
    page.wait("trial", |_| true);

    page.call(&json!({ "call": "stage", "on": true }));
    for page in [&mut page, &mut other] {
        let stage = page.wait("stage", |stage| stage["on"] == true);
        assert_eq!(stage, json!({ "on": true, "switch": null }));
    }
    assert_eq!(apply(), (400, true));
    page.call(&nothing);
    page.call(&attempt);
    page.wait("failed", |why| why == "nothing can be changed on stage");
    // A page that comes later is locked too, and any of them can unlock.
    let mut late = site.open(&key);
    late.wait("stage", |stage| stage["on"] == true);
    late.call(&json!({ "call": "stage", "on": false }));
    page.wait("stage", |stage| stage["on"] == false);

    // The switch, even if no page follows it.
    drop((page, other, late));
    let sockets = site.folder.join("system/midiweaver");
    fs::create_dir_all(&sockets).unwrap();
    let engine = UnixListener::bind(sockets.join("1.sock")).unwrap();
    let folder = site.folder.join("config");
    let on = Arc::new(AtomicBool::new(true));
    let is_on = Arc::clone(&on);
    thread::spawn(move || {
        for client in engine.incoming() {
            let mut client = BufReader::new(client.unwrap());
            let mut line = String::new();
            while client.read_line(&mut line).is_ok_and(|length| length > 0) {
                let call: Value = serde_json::from_str(&line).unwrap();
                let stage = is_on.load(Ordering::Relaxed).then_some("stage_switch");
                let answer = match call["call"].as_str().unwrap() {
                    "state" => json!({ "folder": folder, "problem": null }),
                    "live" => json!({ "stage": stage }),
                    _ => json!({ "warnings": [] }),
                };
                let answer = json!({ "ok": answer });
                writeln!(client.get_mut(), "{answer}").unwrap();
                line.clear();
            }
        }
    });
    assert_eq!(apply(), (400, true));
    on.store(false, Ordering::Relaxed);
    assert_eq!(apply(), (200, false));
}

#[test]
fn a_missing_page_is_explained() {
    let folder = std::env::temp_dir();
    let args = ["web", ".", "--port", "0", "--page", "/no/such/folder"];
    let output = midiweaver(&folder, &args).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("comes with the package"));
}
