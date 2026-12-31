//! Fake MIDI devices.

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use midiweaver_core::config::{self, Config};
use midiweaver_io::midi::{Backend, Port, Received, Receiver, Sink};

pub fn config(example: &str) -> Config {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    config::load(&examples.join(example)).unwrap()
}

/// A copy of an example, to change it. `name` must be unique, because tests run
/// in parallel.
pub fn copy(example: &str, name: &str) -> PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(example);
    let to = std::env::temp_dir().join(format!("midiweaver-{}-copy-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&to);
    for folder in ["", "patches"] {
        fs::create_dir_all(to.join(folder)).unwrap();
        let files = fs::read_dir(from.join(folder)).into_iter().flatten();
        for file in files.map(|file| file.unwrap()) {
            if file.path().is_file() {
                fs::copy(file.path(), to.join(folder).join(file.file_name())).unwrap();
            }
        }
    }
    to
}

#[derive(Clone, Default)]
pub struct FakeSink(Arc<Mutex<(Vec<Vec<u8>>, bool)>>);

impl FakeSink {
    /// The messages sent since the last call.
    pub fn take(&self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.0.lock().unwrap().0)
    }

    pub fn fail(&self, fail: bool) {
        self.0.lock().unwrap().1 = fail;
    }
}

impl Sink for FakeSink {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        if state.1 {
            return Err("broken".into());
        }
        state.0.push(bytes.to_vec());
        Ok(())
    }
}

type Open = Rc<RefCell<BTreeMap<String, Receiver>>>;

#[derive(Default)]
struct Plugged {
    inputs: Vec<Port>,
    outputs: Vec<(Port, FakeSink)>,
    serial: Vec<(Port, FakeSink)>,
}

/// Cloning gives another handle on the same devices.
#[derive(Clone, Default)]
pub struct FakeBackend {
    plugged: Rc<RefCell<Plugged>>,
    open: Open,
}

struct OpenInput {
    id: String,
    open: Open,
}

impl Drop for OpenInput {
    fn drop(&mut self) {
        self.open.borrow_mut().remove(&self.id);
    }
}

fn port(id: &str, name: &str) -> Port {
    Port {
        id: id.into(),
        name: name.into(),
        usb: None,
    }
}

impl FakeBackend {
    pub fn plug_input(&self, id: &str, name: &str) {
        self.plugged.borrow_mut().inputs.push(port(id, name));
    }

    pub fn plug_output(&self, id: &str, name: &str) -> FakeSink {
        let sink = FakeSink::default();
        let output = (port(id, name), sink.clone());
        self.plugged.borrow_mut().outputs.push(output);
        sink
    }

    pub fn plug_serial(&self, name: &str) -> FakeSink {
        let sink = FakeSink::default();
        let output = (port(name, name), sink.clone());
        self.plugged.borrow_mut().serial.push(output);
        sink
    }

    pub fn unplug(&self, id: &str) {
        let mut plugged = self.plugged.borrow_mut();
        plugged.inputs.retain(|port| port.id != id);
        plugged.outputs.retain(|(port, _)| port.id != id);
        plugged.serial.retain(|(port, _)| port.id != id);
    }

    pub fn is_open(&self, id: &str) -> bool {
        self.open.borrow().contains_key(id)
    }

    pub fn receive(&self, id: &str, bytes: &[u8]) {
        self.open.borrow_mut().get_mut(id).expect("not open")(Received::Message(bytes));
    }

    pub fn silence(&self, id: &str) {
        self.open.borrow_mut().get_mut(id).expect("not open")(Received::Silence);
    }
}

fn open(ports: &[(Port, FakeSink)], port: &Port) -> Result<Box<dyn Sink>, String> {
    let found = ports.iter().find(|(p, _)| p.id == port.id);
    let (_, sink) = found.ok_or("no such port")?;
    Ok(Box::new(sink.clone()))
}

impl Backend for FakeBackend {
    fn inputs(&mut self) -> Vec<Port> {
        self.plugged.borrow().inputs.clone()
    }

    fn outputs(&mut self) -> Vec<Port> {
        let plugged = self.plugged.borrow();
        plugged
            .outputs
            .iter()
            .map(|(port, _)| port.clone())
            .collect()
    }

    fn open_input(&mut self, port: &Port, receive: Receiver) -> Result<Box<dyn Any>, String> {
        self.open.borrow_mut().insert(port.id.clone(), receive);
        Ok(Box::new(OpenInput {
            id: port.id.clone(),
            open: Rc::clone(&self.open),
        }))
    }

    fn open_output(&mut self, port: &Port) -> Result<Box<dyn Sink>, String> {
        let plugged = self.plugged.borrow();
        open(&plugged.outputs, port).or_else(|_| open(&plugged.serial, port))
    }

    fn serial(&mut self, name: &str) -> Option<Port> {
        let plugged = self.plugged.borrow();
        let mut ports = plugged.serial.iter().map(|(port, _)| port);
        ports.find(|port| port.id == name).cloned()
    }
}
