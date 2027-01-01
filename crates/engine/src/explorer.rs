//! What is plugged in, and what comes from it while someone wants to find a
//! control: every device, whether the configuration uses it or not, and the pins
//! of the Pi that it does not use.
//!
//! The thread does nothing until a client of the socket asks, and the music goes
//! first.

use std::fs;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use midiweaver_core::config::Hardware;
use midiweaver_io::midi::{Alsa, Backend, Port};
use midiweaver_io::usb::Usb;
use serde_json::{Value, json};

use crate::listen::{Heard, Listener, described};
use crate::pins::{self, Search};

/// Who looks at the ports asks each second, and who listens much more often:
/// after this long, nobody does any more.
const REST: Duration = Duration::from_secs(3);
/// How long a client waits.
const PATIENCE: Duration = Duration::from_secs(1);
/// As low as it can be.
const NICE: i32 = 19;

/// Opens the MIDI ports, or says why it cannot.
pub type Open<B> = fn() -> Result<B, String>;

pub fn alsa() -> Result<Alsa, String> {
    Alsa::new().map_err(|error| error.to_string())
}

/// A MIDI port, with what it can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plug {
    pub port: Port,
    pub sends: bool,
    pub receives: bool,
}

/// What is plugged in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plugged {
    /// Each port once.
    pub midi: Vec<Plug>,
    /// Where a DIN socket can be wired.
    pub serial: Vec<String>,
    /// Why there is no MIDI.
    pub problem: Option<String>,
}

impl Plugged {
    /// As it goes through the socket.
    pub fn write(&self) -> Value {
        let midi = self.midi.iter().map(|plug| {
            let Port { id, name, usb } = &plug.port;
            let usb = usb.as_ref();
            let usb =
                usb.map(|usb| json!({ "id": usb.id, "serial": usb.serial, "path": usb.path }));
            json!({ "id": id, "name": name, "usb": usb, "sends": plug.sends, "receives": plug.receives })
        });
        json!({
            "midi": midi.collect::<Vec<_>>(),
            "serial": self.serial,
            "problem": self.problem,
        })
    }

    /// `None` if this is not what [`Self::write`] gives.
    pub fn read(value: &Value) -> Option<Self> {
        let text = |value: &Value| value.as_str().map(str::to_owned);
        let usb = |usb: &Value| {
            Some(Usb {
                id: text(&usb["id"])?,
                serial: text(&usb["serial"]),
                path: text(&usb["path"])?,
            })
        };
        let plug = |plug: &Value| {
            Some(Plug {
                port: Port {
                    id: text(&plug["id"])?,
                    name: text(&plug["name"])?,
                    usb: usb(&plug["usb"]),
                },
                sends: plug["sends"].as_bool()?,
                receives: plug["receives"].as_bool()?,
            })
        };
        Some(Self {
            midi: value["midi"]
                .as_array()?
                .iter()
                .map(plug)
                .collect::<Option<_>>()?,
            serial: value["serial"]
                .as_array()?
                .iter()
                .map(text)
                .collect::<Option<_>>()?,
            problem: text(&value["problem"]),
        })
    }
}

type Answer = Sender<Result<Value, String>>;

enum Request {
    Ports(Answer),
    Listen(Answer),
    Pins(Answer),
}

/// Cloning gives another handle on the same thread, which ends with the last one.
#[derive(Clone)]
pub struct Explorer {
    requests: Sender<Request>,
    pins: Arc<Mutex<Search>>,
}

impl Explorer {
    pub fn start<B: Backend + 'static>(open: Open<B>, open_pins: pins::Open) -> Self {
        let (requests, received) = mpsc::channel();
        let pins = Arc::new(Mutex::new(Search::new(open_pins)));
        let searched = Arc::clone(&pins);
        thread::spawn(move || {
            // For Linux, only of this thread and of those that it starts, which
            // read the ports.
            let _ = rustix::process::nice(NICE);
            serve(&mut Ears::new(open), &searched, &received);
        });
        Self { requests, pins }
    }

    /// To be called before the pins of `hardware` are opened. Those that were
    /// watched are free when it returns.
    pub fn reserve(&self, hardware: &Hardware) {
        lock(&self.pins).reserve(hardware);
    }

    /// What is plugged in, as [`Plugged::write`] gives it.
    pub fn ports(&self) -> Result<Value, String> {
        self.ask(Request::Ports)
    }

    /// What the MIDI ports have sent since the last call, as a list. The first
    /// one only begins to listen.
    pub fn listen(&self) -> Result<Value, String> {
        self.ask(Request::Listen)
    }

    /// The pins that have closed since the last call, among those that nothing
    /// uses, as a list. The first one only begins to watch them.
    pub fn pins(&self) -> Result<Value, String> {
        self.ask(Request::Pins)
    }

    fn ask(&self, request: fn(Answer) -> Request) -> Result<Value, String> {
        let (answer, answered) = mpsc::channel();
        let sent = self.requests.send(request(answer)).ok();
        let answer = sent.and_then(|()| answered.recv_timeout(PATIENCE).ok());
        answer.unwrap_or_else(|| Err("the devices cannot be looked for".into()))
    }
}

fn lock(pins: &Mutex<Search>) -> MutexGuard<'_, Search> {
    pins.lock().unwrap_or_else(PoisonError::into_inner)
}

fn serve<B: Backend>(ears: &mut Ears<B>, pins: &Mutex<Search>, requests: &Receiver<Request>) {
    // When someone last asked for the pins.
    let mut asked = Instant::now();
    loop {
        let request = if ears.is_resting() && lock(pins).is_resting() {
            requests.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            requests.recv_timeout(REST)
        };
        // A client that no longer waits is no problem.
        match request {
            Ok(Request::Ports(answer)) => drop(answer.send(Ok(ears.ports().write()))),
            Ok(Request::Listen(answer)) => {
                let _ = answer.send(Ok(ears.heard(Instant::now()).into()));
            }
            Ok(Request::Pins(answer)) => {
                asked = Instant::now();
                let closed = lock(pins).closed().map(|closed| {
                    let closed = closed.iter();
                    closed
                        .map(|pin| json!({ "type": "pin", "pin": pin }))
                        .collect()
                });
                let _ = answer.send(closed);
            }
            Err(RecvTimeoutError::Timeout) => ears.close(),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        ears.rest(Instant::now());
        if asked.elapsed() >= REST {
            lock(pins).close();
        }
    }
}

struct Ears<B> {
    /// With why it cannot be opened, not to try again and again.
    backend: Option<Result<B, String>>,
    open: Open<B>,
    listening: Option<Listening<B>>,
}

struct Listening<B> {
    listener: Listener<B>,
    received: Receiver<Heard>,
    /// When someone last asked.
    asked: Instant,
}

impl<B: Backend> Ears<B> {
    const fn new(open: Open<B>) -> Self {
        Self {
            backend: None,
            open,
            listening: None,
        }
    }

    fn ports(&mut self) -> Plugged {
        let (midi, problem) = match self.backend.get_or_insert_with(self.open) {
            Ok(backend) => (plugs(backend), None),
            Err(error) => (Vec::new(), Some(error.clone())),
        };
        // Those that have just been plugged in are heard too.
        if let Some(listening) = &mut self.listening {
            listening.listener.scan();
        }
        Plugged {
            midi,
            serial: serial_ports(Path::new("/dev")),
            problem,
        }
    }

    /// What has come since the last call. The first one begins to listen.
    fn heard(&mut self, now: Instant) -> Vec<Value> {
        if let Some(listening) = &mut self.listening {
            listening.asked = now;
            let heard = listening.received.try_iter();
            let said = heard.filter_map(|heard| {
                let mut said = described(&heard.message)?;
                said["port"] = json!(heard.port);
                Some(said)
            });
            return said.collect();
        }
        if !matches!(self.backend, Some(Err(_)))
            && let Ok(backend) = (self.open)()
        {
            let (heard, received) = mpsc::channel();
            let mut listener = Listener::new(backend, heard);
            listener.scan();
            self.listening = Some(Listening {
                listener,
                received,
                asked: now,
            });
        }
        Vec::new()
    }

    /// Stops listening once nobody does.
    fn rest(&mut self, now: Instant) {
        let is_over = |listening: &mut Listening<B>| now.duration_since(listening.asked) >= REST;
        self.listening.take_if(is_over);
    }

    const fn is_resting(&self) -> bool {
        self.backend.is_none() && self.listening.is_none()
    }

    fn close(&mut self) {
        self.backend = None;
        self.listening = None;
    }
}

fn plugs(backend: &mut impl Backend) -> Vec<Plug> {
    let plug = |port: Port, sends| Plug {
        port,
        sends,
        receives: !sends,
    };
    let inputs = backend.inputs().into_iter();
    let mut plugs: Vec<Plug> = inputs.map(|port| plug(port, true)).collect();
    for output in backend.outputs() {
        match plugs.iter_mut().find(|plug| plug.port.id == output.id) {
            Some(plug) => plug.receives = true,
            None => plugs.push(plug(output, false)),
        }
    }
    plugs
}

/// Those where a DIN socket can be wired.
fn serial_ports(dev: &Path) -> Vec<String> {
    let files = fs::read_dir(dev).into_iter().flatten().flatten();
    let names = files.filter_map(|file| file.file_name().into_string().ok());
    let mut names: Vec<_> = names
        .filter(|name| name.starts_with("ttyAMA") || name.starts_with("ttyS"))
        .collect();
    names.sort();
    names
}

#[cfg(test)]
pub mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::test_support::{FakeBackend, config};

    thread_local! {
        static PLUGGED: RefCell<Option<FakeBackend>> = const { RefCell::new(None) };
    }

    fn open() -> Result<FakeBackend, String> {
        PLUGGED.with_borrow(|plugged| plugged.clone().ok_or_else(|| "no sequencer".into()))
    }

    /// One keyboard, for a thread that the test cannot reach.
    pub fn one_keyboard() -> Result<FakeBackend, String> {
        let fake = FakeBackend::default();
        fake.plug_input("1", "MPK mini");
        Ok(fake)
    }

    #[test]
    fn devices_are_shown_and_heard() {
        let now = Instant::now();
        let mut ears = Ears::new(open);
        assert!(ears.is_resting());
        assert_eq!(ears.ports().problem.as_deref(), Some("no sequencer"));
        assert!(ears.heard(now).is_empty() && ears.listening.is_none());
        // It is tried again once nobody has asked for a while.
        ears.close();

        let fake = FakeBackend::default();
        PLUGGED.set(Some(fake.clone()));
        fake.plug_input("1", "MPK mini");
        fake.plug_output("1", "MPK mini");
        fake.plug_input("2", "Pads");
        fake.plug_output("3", "Synth");
        let ports = ears.ports();
        assert_eq!(ports.problem, None);
        let ports: Vec<_> = ports
            .midi
            .iter()
            .map(|plug| (plug.port.name.as_str(), plug.sends, plug.receives))
            .collect();
        let expected = [
            ("MPK mini", true, true),
            ("Pads", true, false),
            ("Synth", false, true),
        ];
        assert_eq!(ports, expected);
        // Looking is not listening.
        assert!(!fake.is_open("1"));

        assert!(ears.heard(now).is_empty());
        fake.receive("1", &[0xF8]);
        fake.receive("1", &[0xB0, 16, 90]);
        fake.receive("2", &[0x99, 36, 0]);
        assert_eq!(
            ears.heard(now),
            [
                json!({ "type": "cc", "channel": 1, "cc": 16, "value": 90, "control": { "type": "cc", "channel": 1, "cc": 16 }, "port": "MPK mini" }),
                json!({ "type": "note", "channel": 10, "note": 36, "value": 0, "port": "Pads" }),
            ]
        );
        // Someone who only looks at the ports does not keep them open.
        ears.rest(now + REST / 2);
        assert!(fake.is_open("1"));
        ears.ports();
        ears.rest(now + REST);
        assert!(!fake.is_open("1") && !ears.is_resting());
        ears.close();
        assert!(ears.is_resting());
    }

    #[test]
    fn a_client_receives_what_is_plugged_in() {
        let explorer = Explorer::start(one_keyboard, pins::tests::pins);
        let ports = Plugged::read(&explorer.ports().unwrap()).unwrap();
        assert_eq!(ports.midi.len(), 1);
        assert_eq!(ports.midi[0].port.name, "MPK mini");
        assert_eq!(explorer.listen().unwrap(), json!([]));
        // Not before the configuration is known.
        assert!(explorer.pins().is_err());
        explorer.reserve(&config("03-chord").hardware);
        assert_eq!(explorer.pins().unwrap(), json!([]));
        assert_eq!(
            explorer.pins().unwrap(),
            json!([{ "type": "pin", "pin": 17 }])
        );
    }

    #[test]
    fn what_goes_through_the_socket_comes_out_the_same() {
        let plug = |usb| Plug {
            port: Port {
                id: "Pads:Pads MIDI 1 24:0".into(),
                name: "Pads:Pads MIDI 1".into(),
                usb,
            },
            sends: true,
            receives: false,
        };
        let usb = |serial: Option<&str>| {
            Some(Usb {
                id: "1c75:0288".into(),
                serial: serial.map(Into::into),
                path: "1-1.3".into(),
            })
        };
        let plugged = Plugged {
            midi: vec![plug(None), plug(usb(None)), plug(usb(Some("A 1")))],
            serial: vec!["ttyAMA0".into()],
            problem: Some("why".into()),
        };
        assert_eq!(Plugged::read(&plugged.write()), Some(plugged));
        assert_eq!(Plugged::read(&json!({ "midi": [{}] })), None);
        assert_eq!(Plugged::read(&Value::Null), None);
    }

    #[test]
    fn serial_ports_are_those_of_the_header() {
        let dev = std::env::temp_dir().join(format!("midiweaver-{}-dev", std::process::id()));
        fs::create_dir_all(&dev).unwrap();
        for name in ["ttyS0", "ttyAMA0", "tty1", "null"] {
            fs::write(dev.join(name), "").unwrap();
        }
        assert_eq!(serial_ports(&dev), ["ttyAMA0", "ttyS0"]);
        fs::remove_dir_all(dev).unwrap();
    }
}
