//! Everything that the engine receives and sends, for someone who wants to see
//! what becomes of each message.

use std::sync::mpsc::SyncSender;
use std::time::Duration;

use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::{Cause, PortId};
use serde_json::{Value, json};

use crate::engine::Event;
use crate::listen::plain;

/// What the engine notes, in the order in which it happens. Nothing is noted
/// unless somebody makes room for it, again and again.
#[derive(Debug, Default)]
pub struct Record {
    pub lines: Vec<Line>,
    /// What came when it was full.
    pub missed: u64,
    /// With room for the answer. `None` in the engine.
    pub done: Option<SyncSender<Box<Self>>>,
}

/// What the engine is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    /// What comes with time, or from something that is not in the record.
    #[default]
    Other,
    /// It handles the last thing received.
    Received,
    Loading,
}

#[derive(Debug, PartialEq)]
pub struct Line {
    pub at: Duration,
    pub what: What,
}

#[derive(Debug, PartialEq)]
pub enum What {
    Received(PortId, Passage),
    Sent {
        to: PortId,
        passage: Passage,
        cause: Cause,
        /// It went out while the last line that is not one of these was being
        /// handled.
        follows: bool,
        /// Its device is not there, or has refused it.
        lost: bool,
    },
    /// Another configuration begins. What the last one held is released.
    Loaded,
}

/// What goes through. Nothing in it is allocated.
#[derive(Debug, PartialEq)]
pub enum Passage {
    /// Never a `SysEx`.
    Message(Message),
    /// The size of a `SysEx`.
    SysEx(usize),
    /// The raw reading of a potentiometer.
    Raw(u16),
    /// Of a switch: whether it is closed.
    Closed(bool),
    /// Of an encoder wired to the Pi.
    Clicks(i16),
}

impl Passage {
    /// `None` for what never stops, and would hide everything else.
    fn of(message: &Message) -> Option<Self> {
        match message {
            Message::RealTime(RealTime::Clock) | Message::TimeCode { .. } => None,
            Message::SysEx(bytes) => Some(Self::SysEx(bytes.len())),
            message => Some(Self::Message(message.clone())),
        }
    }

    fn shown(&self) -> Value {
        match self {
            Self::Message(message) => named(message),
            Self::SysEx(size) => json!({ "type": "sysex", "value": size }),
            Self::Raw(raw) => json!({ "type": "adc", "value": raw }),
            Self::Closed(closed) => json!({ "type": "switch", "value": closed }),
            Self::Clicks(clicks) => json!({ "type": "encoder", "value": clicks }),
        }
    }
}

impl Record {
    const fn is_on(&self) -> bool {
        self.lines.capacity() > 0
    }

    fn add(&mut self, at: Duration, what: What) {
        if self.lines.len() < self.lines.capacity() {
            self.lines.push(Line { at, what });
        } else {
            self.missed += 1;
        }
    }

    /// Returns what the engine does next.
    pub fn receive(&mut self, event: &Event, now: Duration) -> Step {
        if !self.is_on() {
            return Step::Other;
        }
        let (input, passage) = match event {
            Event::Midi(input, message) => (*input, Passage::of(message)),
            Event::Adc(input, raw) => (*input, Some(Passage::Raw(*raw))),
            Event::Switch(input, closed) => (*input, Some(Passage::Closed(*closed))),
            Event::Turn(input, clicks) => (*input, Some(Passage::Clicks(*clicks))),
            _ => return Step::Other,
        };
        let Some(passage) = passage else {
            return Step::Other;
        };
        self.add(now, What::Received(input, passage));
        Step::Received
    }

    pub fn send(
        &mut self,
        (to, message): (PortId, &Message),
        (step, cause): (Step, Cause),
        lost: bool,
        now: Duration,
    ) {
        if self.is_on()
            && let Some(passage) = Passage::of(message)
        {
            let what = What::Sent {
                to,
                passage,
                // What a reload releases is not a panic.
                cause: match step {
                    Step::Loading => Cause::Event,
                    _ => cause,
                },
                follows: step != Step::Other,
                lost,
            };
            self.add(now, what);
        }
    }

    /// The inputs and the outputs have other places now.
    pub fn load(&mut self, now: Duration) {
        if self.is_on() {
            self.missed += self.lines.len() as u64;
            self.lines.clear();
            self.add(now, What::Loaded);
        }
    }
}

impl Line {
    pub const fn follows(&self) -> bool {
        matches!(self.what, What::Sent { follows: true, .. })
    }

    /// `None` if the name of its device is not known.
    pub fn shown<'a>(
        &self,
        input: impl FnOnce(PortId) -> Option<&'a str>,
        output: impl FnOnce(PortId) -> Option<&'a str>,
        scenes: &[String],
    ) -> Option<Value> {
        let mut shown = match &self.what {
            What::Received(id, passage) => {
                let mut shown = passage.shown();
                shown["from"] = json!(input(*id)?);
                shown
            }
            What::Sent {
                to,
                passage,
                cause,
                follows,
                lost,
            } => {
                let mut shown = passage.shown();
                shown["to"] = json!(output(*to)?);
                if let Some(by) = name(*cause) {
                    shown["by"] = json!(by);
                }
                if let Cause::Scene(scene) = cause {
                    shown["scene"] = json!(scenes.get(*scene));
                }
                if *follows {
                    shown["follows"] = json!(true);
                }
                if *lost {
                    shown["lost"] = json!(true);
                }
                shown
            }
            What::Loaded => json!({ "type": "loaded" }),
        };
        // To the tenth of a millisecond.
        shown["at"] = json!((self.at.as_secs_f64() * 10_000.0).round() / 10_000.0);
        Some(shown)
    }
}

/// For the nodes, their names in a patch.
const fn name(cause: Cause) -> Option<&'static str> {
    Some(match cause {
        Cause::Event => return None,
        Cause::Switch => "switch",
        Cause::Delay => "delay",
        Cause::Arpeggiator => "arpeggiator",
        Cause::Envelope => "envelope",
        Cause::Lfo => "lfo",
        Cause::Smooth => "smooth",
        Cause::Connected => "connected",
        Cause::Unplugged => "unplugged",
        Cause::Panic => "panic",
        Cause::Scene(_) => "scene",
    })
}

fn named(message: &Message) -> Value {
    if let Some(plain) = plain(message) {
        return plain;
    }
    match *message {
        Message::PolyPressure {
            channel,
            note,
            value,
        } => json!({ "type": "pressure", "channel": channel, "note": note, "value": value }),
        Message::SongPosition { beats } => json!({ "type": "position", "value": beats }),
        Message::SongSelect { song } => json!({ "type": "song", "value": song }),
        Message::RealTime(RealTime::Start) => json!({ "type": "start" }),
        Message::RealTime(RealTime::Continue) => json!({ "type": "continue" }),
        Message::RealTime(RealTime::Stop) => json!({ "type": "stop" }),
        Message::RealTime(RealTime::Reset) => json!({ "type": "reset" }),
        Message::TuneRequest => json!({ "type": "tune" }),
        _ => json!({ "type": "other" }),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::sync_channel;

    use midiweaver_core::config::Config;
    use midiweaver_core::router::Router;
    use midiweaver_io::midi::Sink;

    use crate::engine::{Engine, Load};
    use crate::test_support::{FakeSink, config};

    use super::*;

    struct Rig {
        engine: Engine,
        names: Router,
        scenes: Vec<String>,
        now: Duration,
    }

    impl Rig {
        /// Somebody has just asked for room for `room` lines.
        fn new(config: &Config, room: usize) -> Self {
            let outputs = config.hardware.outputs.len();
            let engine = Engine::new(Router::new(config), outputs, sync_channel(64).0, false);
            let mut rig = Self {
                engine,
                names: Router::new(config),
                scenes: config.setup.scenes.clone(),
                now: Duration::ZERO,
            };
            rig.take(room);
            rig
        }

        fn handle(&mut self, event: Event) {
            self.engine.handle(event, self.now);
        }

        fn midi(&mut self, input: &str, bytes: &[u8]) {
            let input = self.names.input(input).unwrap();
            self.handle(Event::Midi(input, Message::parse(bytes).unwrap()));
        }

        fn plug(&mut self, output: &str) -> FakeSink {
            let sink = FakeSink::default();
            let output = self.names.output(output).unwrap();
            let boxed: Box<dyn Sink> = Box::new(sink.clone());
            self.handle(Event::OutputConnected(output, boxed));
            sink
        }

        fn take(&mut self, room: usize) -> Record {
            let (done, noted) = sync_channel(1);
            self.handle(Event::Record(Box::new(Record {
                lines: Vec::with_capacity(room),
                missed: 0,
                done: Some(done),
            })));
            *noted.try_recv().unwrap()
        }

        /// What was noted, without the time.
        fn shown(&mut self) -> Vec<Value> {
            let record = self.take(64);
            assert_eq!(record.missed, 0);
            let lines = record.lines.iter().map(|line| {
                let mut shown = line
                    .shown(
                        |id| Some(self.names.input_name(id)),
                        |id| Some(self.names.output_name(id)),
                        &self.scenes,
                    )
                    .unwrap();
                shown.as_object_mut().unwrap().remove("at");
                shown
            });
            lines.collect()
        }
    }

    #[test]
    fn what_is_sent_follows_what_is_received() {
        let mut rig = Rig::new(&config("17-echo"), 64);
        rig.midi("keyboard", &[0x90, 60, 100]);
        let received =
            json!({ "type": "note", "channel": 1, "note": 60, "value": 100, "from": "keyboard" });
        let sent = json!({ "type": "note", "channel": 1, "note": 60, "value": 100, "to": "synth", "follows": true, "lost": true });
        assert_eq!(rig.shown(), [received, sent]);
        // The echo, once the synth is there.
        rig.plug("synth");
        rig.now = Duration::from_millis(300);
        rig.midi("keyboard", &[0xF8]);
        let lines = rig.take(64).lines;
        assert_eq!(lines.len(), 1);
        assert!(matches!(
            lines[0],
            Line {
                what: What::Sent {
                    cause: Cause::Delay,
                    follows: false,
                    lost: false,
                    ..
                },
                ..
            }
        ));
    }

    #[test]
    fn an_output_that_refuses_a_message_loses_it() {
        let mut rig = Rig::new(&config("00-passthrough"), 64);
        rig.plug("synth").fail(true);
        rig.midi("keyboard", &[0xB0, 1, 2]);
        assert_eq!(rig.shown()[1]["lost"], true);
    }

    #[test]
    fn what_never_stops_is_left_out_and_what_is_long_is_measured() {
        let mut rig = Rig::new(&config("00-passthrough"), 64);
        for bytes in [
            &[0xF8][..],
            &[0xF1, 3],
            &[0xFA],
            &[0xF0, 1, 2, 0xF7],
            &[0xA0, 60, 5],
            &[0xF2, 4, 0],
        ] {
            rig.midi("keyboard", bytes);
        }
        let shown = rig.shown();
        let received = shown.iter().filter(|line| line["from"] == "keyboard");
        let kinds: Vec<_> = received.map(|line| line["type"].clone()).collect();
        assert_eq!(kinds, ["start", "sysex", "pressure", "position"]);
        let sysex = shown.iter().find(|line| line["type"] == "sysex").unwrap();
        assert_eq!(sysex["value"], 4);
    }

    #[test]
    fn a_scene_has_its_name() {
        let mut rig = Rig::new(&config("10-settings"), 64);
        let scenes = rig.scenes.clone();
        rig.handle(Event::Scene(1));
        let shown = rig.shown();
        assert!(!shown.is_empty());
        for line in shown {
            assert_eq!(
                (&line["by"], &line["scene"]),
                (&json!("scene"), &json!(scenes[1]))
            );
            assert_eq!(line["follows"], Value::Null);
        }
    }

    #[test]
    fn nothing_is_noted_without_room() {
        let config = config("00-passthrough");
        let mut rig = Rig::new(&config, 0);
        rig.midi("keyboard", &[0xB0, 1, 2]);
        assert_eq!(rig.take(3).lines, []);
        // Room is never made while playing.
        let room = rig.engine_room();
        assert_eq!(room.1, 3);
        for value in 0..4 {
            rig.midi("keyboard", &[0xB0, 1, value]);
        }
        assert_eq!(rig.engine_room(), room);
        let record = rig.take(0);
        assert_eq!((record.lines.len(), record.missed), (3, 5));
    }

    impl Rig {
        /// Where the lines are, and how many can be there.
        fn engine_room(&self) -> (*const Line, usize) {
            let lines = &self.engine.record().lines;
            (lines.as_ptr(), lines.capacity())
        }
    }

    #[test]
    fn a_reload_releases_without_a_panic() {
        let config = config("00-passthrough");
        for closed in [false, true] {
            let mut rig = Rig::new(&config, 64);
            rig.midi("keyboard", &[0x90, 60, 100]);
            let (done, finished) = std::sync::mpsc::channel();
            let router = Router::new(&config);
            rig.handle(Event::Load(Box::new(Load {
                inputs: Vec::new(),
                outputs: closed.then(|| vec![crate::engine::Output::default()]),
                heard: vec![0; router.inputs()],
                router,
                log: sync_channel(64).0,
                done,
            })));
            drop(finished.recv().unwrap());
            let record = rig.take(64);
            let at = Duration::ZERO;
            assert_eq!(
                record.lines[0],
                Line {
                    at,
                    what: What::Loaded
                }
            );
            assert_eq!(record.lines.len() > 1, !closed);
            assert!(record.missed >= 2);
            for line in &record.lines[1..] {
                assert!(line.follows());
                let What::Sent { cause, .. } = line.what else {
                    panic!("{line:?}");
                };
                assert_eq!(cause, Cause::Event);
            }
        }
    }
}
