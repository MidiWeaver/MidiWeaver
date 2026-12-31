//! `midiweaver mcp`: the tools of [`crate::tools`] for an assistant, through
//! the Model Context Protocol on the standard input and output.
//!
//! Two generations of the protocol are served. Since 2026-07-28, each request
//! carries its version. Before, the client opened with `initialize`.

use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use serde_json::{Map, Value, json};

use crate::tools::Tools;

const VERSION: &str = "2026-07-28";
/// Those that open with `initialize`, the preferred one first.
const OLDER: [&str; 3] = ["2025-11-25", "2025-06-18", "2024-11-05"];

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

/// The list of tools never changes while the server runs.
const CACHE_MS: u32 = 3_600_000;

const INSTRUCTIONS: &str = "\
MidiWeaver routes and transforms MIDI on a Raspberry Pi. These tools run on that Pi, with \
the devices connected to it, on one configuration folder.
Before writing a configuration, call `read` without a file to list the documentation, then \
read docs/concepts.md and the reference pages you need: do not guess the format.
You cannot see or hear anything: ask the person to play, turn or press, call `monitor` or \
`try` at that moment, then ask what they hear.
`send` and `try` can make instruments sound: say so before using them, and not during a concert.
MidiWeaver may already run, which `status` tells. Before `try`, ask the person to stop it: if it \
is a system service, with `sudo systemctl stop midiweaver@<user>`, or notes are sent twice. If it \
already runs this folder, `reload` applies what you have written, and `apply` writes and reloads \
at once.";

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const UNKNOWN_METHOD: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;
const UNSUPPORTED_VERSION: i32 = -32022;

struct Refusal {
    code: i32,
    message: String,
    data: Option<Value>,
}

impl Refusal {
    fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
}

pub fn mcp(dir: &Path) -> ExitCode {
    let program = match std::env::current_exe() {
        Ok(program) => program,
        Err(error) => {
            eprintln!("cannot find the midiweaver program: {error}");
            return ExitCode::FAILURE;
        }
    };
    let tools = Tools::new(program, dir);
    serve(io::stdin().lock(), io::stdout(), &tools);
    ExitCode::SUCCESS
}

/// The calls that wait for an answer, by the text of their id, and how to
/// interrupt each.
type Calls = Mutex<HashMap<String, Arc<AtomicBool>>>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Answers until the client closes `input`. The calls still in progress are
/// then interrupted.
fn serve(input: impl BufRead, output: impl Write + Send, tools: &Tools) {
    let output = Mutex::new(output);
    let calls = Calls::default();
    let mut opened = false;
    thread::scope(|scope| {
        for line in input.split(b'\n') {
            // The client is gone.
            let Ok(line) = line else { break };
            if line.trim_ascii().is_empty() {
                continue;
            }
            let Ok(message) = serde_json::from_slice::<Value>(&line) else {
                let refusal = Refusal::new(PARSE_ERROR, "this line is not JSON");
                answer(&output, &Value::Null, Err(refusal));
                continue;
            };
            let id = message.get("id").cloned();
            let Some(method) = message.get("method").and_then(Value::as_str) else {
                // Neither a request nor a notification.
                let refusal = Refusal::new(INVALID_REQUEST, "`method` is missing");
                answer(&output, &id.unwrap_or(Value::Null), Err(refusal));
                continue;
            };
            let params = message.get("params").unwrap_or(&Value::Null);
            let Some(id) = id else {
                if method == "notifications/cancelled"
                    && let Some(id) = params.get("requestId")
                    && let Some(cancel) = lock(&calls).remove(&id.to_string())
                {
                    cancel.store(true, Ordering::Relaxed);
                }
                continue;
            };

            let request = Request {
                method,
                params,
                modern: match era(method, params, &mut opened) {
                    Ok(modern) => modern,
                    Err(refusal) => {
                        answer(&output, &id, Err(refusal));
                        continue;
                    }
                },
            };
            if method != "tools/call" {
                answer(&output, &id, request.answer());
                continue;
            }
            let (name, arguments) = match request.call() {
                Ok(call) => call,
                Err(refusal) => {
                    answer(&output, &id, Err(refusal));
                    continue;
                }
            };
            // A call can last: the next ones do not wait for it.
            let cancel = Arc::new(AtomicBool::new(false));
            let key = id.to_string();
            lock(&calls).insert(key.clone(), Arc::clone(&cancel));
            let (output, calls, modern) = (&output, &calls, request.modern);
            scope.spawn(move || {
                let (text, failed) = match tools.call(&name, &arguments, &cancel) {
                    Ok(text) => (text, false),
                    Err(text) => (text, true),
                };
                // A call that the client cancelled is no longer there, and has no
                // answer.
                if lock(calls).remove(&key).is_some() {
                    let content = json!([{ "type": "text", "text": text }]);
                    let result = json!({ "content": content, "isError": failed });
                    answer(output, &id, Ok(complete(result, modern)));
                }
            });
        }
        for cancel in lock(&calls).values() {
            cancel.store(true, Ordering::Relaxed);
        }
    });
}

fn answer(output: &Mutex<impl Write>, id: &Value, result: Result<Value, Refusal>) {
    let message = match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(Refusal {
            code,
            message,
            data,
        }) => {
            let mut error = json!({ "code": code, "message": message });
            if let Some(data) = data {
                error["data"] = data;
            }
            json!({ "jsonrpc": "2.0", "id": id, "error": error })
        }
    };
    let mut output = lock(output);
    // If the client is gone, reading ends too.
    let _ = writeln!(output, "{message}").and_then(|()| output.flush());
}

/// Whether the request is of the current generation. `opened` is set by
/// `initialize`, after which requests carry no version.
fn era(method: &str, params: &Value, opened: &mut bool) -> Result<bool, Refusal> {
    let meta = params.get("_meta");
    let version = meta.and_then(|meta| meta.get(VERSION_KEY));
    let Some(version) = version else {
        *opened |= method == "initialize";
        return if *opened || method == "ping" {
            Ok(false)
        } else {
            let message = format!("`_meta` must give `{VERSION_KEY}`, such as {VERSION}");
            Err(Refusal::new(INVALID_PARAMS, message))
        };
    };
    if *version != VERSION {
        return Err(Refusal {
            data: Some(json!({ "supported": [VERSION], "requested": version })),
            ..Refusal::new(UNSUPPORTED_VERSION, "Unsupported protocol version")
        });
    }
    if !meta.is_some_and(|meta| meta[CAPABILITIES_KEY].is_object()) {
        let message = format!("`_meta` must give `{CAPABILITIES_KEY}`");
        return Err(Refusal::new(INVALID_PARAMS, message));
    }
    Ok(true)
}

fn server() -> Value {
    json!({ "name": "midiweaver", "version": env!("CARGO_PKG_VERSION") })
}

/// Adds what the current generation expects in every result.
fn complete(mut result: Value, modern: bool) -> Value {
    if modern {
        result["resultType"] = json!("complete");
        result["_meta"] = json!({ SERVER_KEY: server() });
    }
    result
}

struct Request<'a> {
    method: &'a str,
    params: &'a Value,
    modern: bool,
}

impl Request<'_> {
    /// Answers anything but a call of a tool.
    fn answer(&self) -> Result<Value, Refusal> {
        let mut result = match (self.method, self.modern) {
            ("server/discover", true) => json!({
                "supportedVersions": [VERSION],
                "capabilities": { "tools": {} },
                "instructions": INSTRUCTIONS,
            }),
            ("tools/list", _) => json!({ "tools": Tools::list() }),
            ("initialize", false) => {
                let wanted = self.params.get("protocolVersion").and_then(Value::as_str);
                let version = OLDER.into_iter().find(|version| Some(*version) == wanted);
                return Ok(json!({
                    "protocolVersion": version.unwrap_or(OLDER[0]),
                    "capabilities": { "tools": {} },
                    "serverInfo": server(),
                    "instructions": INSTRUCTIONS,
                }));
            }
            ("ping", false) => return Ok(json!({})),
            (method, _) => {
                let message = format!("unknown method `{method}`");
                return Err(Refusal::new(UNKNOWN_METHOD, message));
            }
        };
        if self.modern {
            result["ttlMs"] = json!(CACHE_MS);
            result["cacheScope"] = json!("public");
        }
        Ok(complete(result, self.modern))
    }

    /// The name and the arguments of the tool to call.
    fn call(&self) -> Result<(String, Map<String, Value>), Refusal> {
        let wrong = |message: String| Refusal::new(INVALID_PARAMS, message);
        let name = self.params.get("name").and_then(Value::as_str);
        let name = name.ok_or_else(|| wrong("`name` is missing".into()))?;
        if !Tools::has(name) {
            return Err(wrong(format!("unknown tool `{name}`")));
        }
        let arguments = match self.params.get("arguments") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(arguments)) => arguments.clone(),
            Some(_) => return Err(wrong("`arguments` must be an object".into())),
        };
        Ok((name.into(), arguments))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answers to these messages, sorted by id.
    fn talk(messages: &[Value]) -> Vec<Value> {
        exchange("false", &lines(messages))
    }

    fn lines(messages: &[Value]) -> String {
        let lines: Vec<String> = messages.iter().map(ToString::to_string).collect();
        lines.join("\n")
    }

    /// `program` stands for this one.
    fn exchange(program: &str, input: &str) -> Vec<Value> {
        let mut output = Vec::new();
        let tools = Tools::new(program.into(), Path::new("/nowhere"));
        serve(input.as_bytes(), &mut output, &tools);
        let lines = output.split(|byte| *byte == b'\n');
        let mut answers: Vec<Value> = lines
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_slice(line).unwrap())
            .collect();
        answers.sort_by_key(|answer| answer["id"].as_u64());
        answers
    }

    fn modern(id: u32, method: &str, mut params: Value) -> Value {
        params["_meta"] = json!({ VERSION_KEY: VERSION, CAPABILITIES_KEY: {} });
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
    }

    fn older(id: u32, method: &str, params: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
    }

    #[test]
    fn a_current_client_needs_no_opening() {
        let answers = talk(&[
            modern(1, "server/discover", json!({})),
            modern(2, "tools/list", json!({})),
            modern(
                3,
                "tools/call",
                json!({ "name": "read", "arguments": { "file": "x" } }),
            ),
        ]);
        let results: Vec<&Value> = answers.iter().map(|answer| &answer["result"]).collect();
        assert_eq!(results[0]["supportedVersions"], json!([VERSION]));
        assert_eq!(results[0]["capabilities"], json!({ "tools": {} }));
        assert_eq!(results[1]["tools"].as_array().unwrap().len(), 12);
        for result in &results[..2] {
            assert_eq!(result["cacheScope"], "public");
            assert!(result["ttlMs"].is_u64());
        }
        // A tool that fails is an answer that the assistant can read.
        assert_eq!(results[2]["isError"], true);
        assert_eq!(results[2]["content"][0]["type"], "text");
        for result in results {
            assert_eq!(result["resultType"], "complete");
            assert_eq!(result["_meta"][SERVER_KEY]["name"], "midiweaver");
        }
    }

    #[test]
    fn an_older_client_opens_with_initialize() {
        let answers = talk(&[
            older(1, "initialize", json!({ "protocolVersion": "2025-06-18" })),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            older(2, "tools/list", json!({})),
            older(3, "ping", json!({})),
        ]);
        assert_eq!(answers.len(), 3);
        assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(answers[0]["result"]["serverInfo"]["name"], "midiweaver");
        assert_eq!(answers[1]["result"]["tools"][0]["name"], "ports");
        assert!(answers[1]["result"].get("resultType").is_none());
        assert_eq!(answers[2]["result"], json!({}));

        let answers = talk(&[older(1, "initialize", json!({ "protocolVersion": "1" }))]);
        assert_eq!(answers[0]["result"]["protocolVersion"], OLDER[0]);
    }

    #[test]
    fn a_cancelled_call_ends_without_an_answer() {
        let ports = json!({ "name": "ports" });
        let cancel = json!({
            "jsonrpc": "2.0",
            "method": "notifications/cancelled",
            "params": { "requestId": 1 },
        });
        let messages = [
            modern(1, "tools/call", ports.clone()),
            cancel,
            modern(2, "tools/list", json!({})),
            // Interrupted when the client closes the input, but not cancelled.
            modern(3, "tools/call", ports),
        ];
        // `yes ports` never ends by itself.
        let answers = exchange("yes", &lines(&messages));
        let ids: Vec<&Value> = answers.iter().map(|answer| &answer["id"]).collect();
        assert_eq!(ids, [2, 3]);
    }

    #[test]
    fn wrong_requests_are_refused() {
        let mut future = modern(1, "tools/list", json!({}));
        future["params"]["_meta"][VERSION_KEY] = json!("2099-01-01");
        let mut incomplete = modern(2, "tools/list", json!({}));
        incomplete["params"]["_meta"] = json!({ VERSION_KEY: VERSION });
        let answers = talk(&[
            future,
            incomplete,
            older(3, "server/discover", json!({})),
            modern(4, "resources/list", json!({})),
            modern(5, "tools/call", json!({ "name": "reboot" })),
            modern(6, "tools/call", json!({ "name": "ports", "arguments": [] })),
            json!({ "jsonrpc": "2.0", "id": 7 }),
        ]);
        let codes: Vec<i64> = answers
            .iter()
            .map(|answer| answer["error"]["code"].as_i64().unwrap())
            .collect();
        assert_eq!(
            codes,
            [-32022, -32602, -32602, -32601, -32602, -32602, -32600]
        );
        assert_eq!(
            answers[0]["error"]["data"],
            json!({ "supported": [VERSION], "requested": "2099-01-01" })
        );

        let answers = exchange("false", "{\n\n");
        assert_eq!(answers.len(), 1);
        assert_eq!(answers[0]["error"]["code"], -32700);
        assert_eq!(answers[0]["id"], Value::Null);
    }
}
