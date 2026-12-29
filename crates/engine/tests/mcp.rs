//! `midiweaver mcp` as an assistant uses it: the real program, a line for each
//! message.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

struct Server {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    id: u32,
}

impl Server {
    fn start(dir: &Path) -> Self {
        let mut process = Command::new(env!("CARGO_BIN_EXE_midiweaver"))
            .arg("mcp")
            .arg(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            input: process.stdin.take().unwrap(),
            output: BufReader::new(process.stdout.take().unwrap()),
            process,
            id: 0,
        }
    }

    /// Returns the text of the result, and whether the tool failed.
    fn call(&mut self, tool: &str, arguments: &Value) -> (String, bool) {
        self.id += 1;
        let request = json!({
            "jsonrpc": "2.0",
            "id": self.id,
            "method": "tools/call",
            "params": {
                "name": tool,
                "arguments": arguments,
                "_meta": {
                    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                    "io.modelcontextprotocol/clientCapabilities": {},
                },
            },
        });
        writeln!(self.input, "{request}").unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let answer: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(answer["id"], self.id);
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str().unwrap().to_owned();
        (text, result["isError"].as_bool().unwrap())
    }

    fn write(&mut self, file: &str, content: &str) -> String {
        let (text, failed) = self.call("write", &json!({ "file": file, "content": content }));
        assert!(!failed, "{text}");
        text
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn an_assistant_writes_a_configuration_and_checks_it() {
    let dir = folder("mcp");
    let mut server = Server::start(&dir);

    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/00-passthrough");
    let hardware = fs::read_to_string(example.join("hardware.toml")).unwrap();
    let setup = fs::read_to_string(example.join("setup.toml")).unwrap();

    let text = server.write("hardware.toml", &hardware);
    assert!(text.starts_with("hardware.toml is created\n"), "{text}");
    assert!(text.contains("setup.toml: cannot read the file"), "{text}");
    let text = server.write("setup.toml", &setup);
    assert!(text.ends_with(": configuration is valid"), "{text}");

    server.write(
        "setup.toml",
        "[[routes]]\nfrom = \"piano\"\nto = \"synth\"\n",
    );
    let (text, failed) = server.call("check", &json!({}));
    assert!(failed);
    assert!(text.contains("setup.toml:2: "), "{text}");
    let (text, _) = server.call("read", &json!({ "file": "history/setup.toml.1" }));
    assert_eq!(text, setup);

    // It ends with the client.
    drop(server.input);
    assert!(server.process.wait().unwrap().success());
}
