//! The real-time path: one thread that routes events and writes to the
//! outputs. It never waits on anything but its events.

use std::sync::atomic::Ordering;
use std::sync::mpsc::{Sender, SyncSender};
use std::time::Duration;

use midiweaver_core::midi::Message;
use midiweaver_core::router::{PortId, Router, Waiting};
use midiweaver_core::value::Value;
use midiweaver_io::midi::Sink;

use crate::listen::is_control;
use crate::record::{Record, Step};
use crate::state::SharedScene;

pub enum Event {
    /// The state of a switch at startup: whether it is closed.
    Initial(PortId, bool),
    Midi(PortId, Message),
    /// A potentiometer moved: its raw reading.
    Adc(PortId, u16),
    /// A switch changed: whether it is closed.
    Switch(PortId, bool),
    /// An encoder wired to the Pi turned by this many clicks, positive to the
    /// right.
    Turn(PortId, i16),
    Unplugged(PortId),
    /// Its port is still there, but the device no longer says that it is.
    Silent(PortId),
    OutputConnected(PortId, Box<dyn Sink>),
    OutputDisconnected(PortId),
    /// Selects a scene, by its position.
    Scene(usize),
    /// Goes on with another configuration.
    Load(Box<Load>),
    /// Fills in what somebody wants to see.
    Look(Box<Look>),
    /// Exchanges what was noted for room to note more.
    Listen(Box<Tape>),
    /// The same for everything that goes through.
    Record(Box<Record>),
    Panic,
    Stop,
}

/// Another configuration, prepared away from the real-time thread.
pub struct Load {
    pub router: Router,
    pub log: SyncSender<Log>,
    /// The events name the inputs as when they were opened: the place that each
    /// of these has in `router`. `None` for one that sends no event.
    pub inputs: Vec<Option<PortId>>,
    /// The new outputs, not connected yet. `None` if they are the same.
    pub outputs: Option<Vec<Output>>,
    /// Zeros, one for each input of `router`.
    pub heard: Vec<u64>,
    /// Receives what is no longer used, to drop it away from the real-time
    /// thread.
    pub done: Sender<Box<Self>>,
}

/// What the engine shows of itself. Whoever asks for it makes room for
/// everything, and nothing is stored while nobody asks.
#[derive(Debug)]
pub struct Look {
    pub scene: Option<usize>,
    /// Of the controls and the groups of buttons, as [`Router::values`] gives
    /// them.
    pub values: Vec<Option<Value>>,
    /// How many messages each MIDI input has received.
    pub heard: Vec<u64>,
    pub outputs: Vec<Traffic>,
    /// See [`Router::tempo`].
    pub tempo: Option<f64>,
    /// See [`Router::is_on_stage`].
    pub on_stage: bool,
    /// With room for the answer, so that the real-time thread never waits.
    pub done: SyncSender<Box<Self>>,
}

/// What some inputs receive, as it comes. Nothing is noted unless somebody makes
/// room for it, again and again.
#[derive(Debug, Default)]
pub struct Tape {
    /// For each input, whether it is wanted.
    pub inputs: Vec<bool>,
    /// What comes when it is full is lost.
    pub heard: Vec<(PortId, Reading)>,
    /// With room for the answer. `None` in the engine.
    pub done: Option<SyncSender<Box<Self>>>,
}

/// What an input gives, before it means anything.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    /// Only one that a control can have, so that nothing is allocated.
    Message(Message),
    /// Of a potentiometer.
    Raw(u16),
    /// Of a switch: whether it is closed.
    Closed(bool),
    /// Of an encoder wired to the Pi.
    Clicks(i16),
}

impl Tape {
    fn note(&mut self, event: &Event) {
        let (input, reading) = match event {
            Event::Midi(input, message) if is_control(message) => {
                (*input, Reading::Message(message.clone()))
            }
            Event::Adc(input, raw) => (*input, Reading::Raw(*raw)),
            Event::Switch(input, closed) => (*input, Reading::Closed(*closed)),
            Event::Turn(input, clicks) => (*input, Reading::Clicks(*clicks)),
            _ => return,
        };
        let is_wanted = self.inputs.get(input.index()) == Some(&true);
        if is_wanted && self.heard.len() < self.heard.capacity() {
            self.heard.push((input, reading));
        }
    }
}

/// What an output has received since it exists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    pub messages: u64,
    /// If it were a DIN cable, how late a message sent now would arrive.
    pub late: Duration,
    /// How long a DIN cable would have been busy.
    pub busy: Duration,
}

/// How long a byte lasts on a DIN cable: 10 bits at 31250 bits per second.
const BYTE: Duration = Duration::from_micros(320);

/// Printed by another thread.
#[derive(Debug, PartialEq)]
pub enum Log {
    Received(PortId, Message),
    /// A raw reading of a potentiometer, noise included.
    Read(PortId, u16),
    /// A switch closed or opened, bounces included.
    Switched(PortId, bool),
    /// An encoder wired to the Pi turned.
    Turned(PortId, i16),
    Sent(PortId, Message),
    /// A control with `pickup` does not send anything yet.
    Waiting(Waiting),
    SendFailed(PortId, String),
    /// See [`Event::Silent`].
    Silent(PortId),
    /// The active scene changed.
    Scene(usize),
    /// The tempo of the clock that is followed or that a control sets, in beats per minute.
    Tempo(f64),
    /// Too many notes wait in `delay` nodes.
    Full,
}

#[derive(Default)]
pub struct Output {
    sink: Option<Box<dyn Sink>>,
    /// A failure is reported once, until a message goes through again.
    failed: bool,
    messages: u64,
    busy: Duration,
    /// When a DIN cable would be free.
    free: Duration,
}

impl Output {
    fn count(&mut self, bytes: usize, now: Duration) {
        let time = BYTE * u32::try_from(bytes).unwrap_or(u32::MAX);
        self.messages += 1;
        self.busy += time;
        self.free = self.free.max(now) + time;
    }

    const fn traffic(&self, now: Duration) -> Traffic {
        Traffic {
            messages: self.messages,
            late: self.free.saturating_sub(now),
            busy: self.busy,
        }
    }
}

pub struct Engine {
    router: Router,
    /// See [`Load::inputs`]. Empty if they have not changed.
    inputs: Vec<Option<PortId>>,
    outputs: Vec<Output>,
    /// See [`Look::heard`].
    heard: Vec<u64>,
    tape: Tape,
    record: Record,
    step: Step,
    now: Duration,
    bytes: Vec<u8>,
    /// Entries are dropped rather than waiting for the printer.
    log: SyncSender<Log>,
    log_events: bool,
    /// Where the active scene is stored for another thread.
    active: Option<SharedScene>,
}

impl Engine {
    pub fn new(router: Router, outputs: usize, log: SyncSender<Log>, log_events: bool) -> Self {
        Self {
            heard: vec![0; router.inputs()],
            router,
            tape: Tape::default(),
            record: Record::default(),
            step: Step::default(),
            inputs: Vec::new(),
            outputs: (0..outputs).map(|_| Output::default()).collect(),
            now: Duration::ZERO,
            bytes: Vec::with_capacity(1024),
            log,
            log_events,
            active: None,
        }
    }

    /// Keeps `active` up to date from now on.
    pub fn share_scene(&mut self, active: SharedScene) {
        self.active = Some(active);
    }

    /// When [`Self::poll`] must next be called.
    pub fn next_deadline(&self) -> Option<Duration> {
        self.router.next_deadline()
    }

    /// Moves the time to `now`: sends what was held back until then, and reports
    /// the switches that changed while they were being debounced.
    pub fn poll(&mut self, now: Duration) {
        self.now = now;
        let (router, send) = self.split();
        let before = router.scene();
        router.poll(now, send);
        self.report(before);
    }

    /// What happened during an event.
    fn report(&mut self, scene: Option<usize>) {
        for waiting in self.router.take_waiting() {
            if self.log_events {
                let _ = self.log.try_send(Log::Waiting(waiting));
            }
        }
        if let Some(tempo) = self.router.take_tempo()
            && self.log_events
        {
            let _ = self.log.try_send(Log::Tempo(tempo));
        }
        if self.router.take_full() {
            let _ = self.log.try_send(Log::Full);
        }
        self.report_scene(scene);
    }

    fn report_scene(&self, before: Option<usize>) {
        if let Some(scene) = self.router.scene()
            && before != Some(scene)
        {
            if let Some(active) = &self.active {
                active.store(scene, Ordering::Relaxed);
            }
            let _ = self.log.try_send(Log::Scene(scene));
        }
    }

    /// The router, and what writes its messages to the outputs.
    fn split(&mut self) -> (&mut Router, impl FnMut(PortId, &Message)) {
        let Self {
            router,
            outputs,
            bytes,
            log,
            log_events,
            record,
            step,
            now,
            ..
        } = self;
        let causes = router.causes();
        let send = move |to: PortId, message: &Message| {
            let output = &mut outputs[to.index()];
            let mut note = |lost| record.send((to, message), (*step, causes.now()), lost, *now);
            // A missing device loses what is sent to it.
            let Some(sink) = &mut output.sink else {
                note(true);
                return;
            };
            message.write(bytes);
            match sink.send(bytes) {
                Ok(()) => {
                    note(false);
                    output.failed = false;
                    output.count(bytes.len(), *now);
                    if *log_events {
                        let _ = log.try_send(Log::Sent(to, message.clone()));
                    }
                }
                Err(error) => {
                    note(true);
                    if !output.failed {
                        let _ = log.try_send(Log::SendFailed(to, error));
                    }
                    output.failed = true;
                }
            }
        };
        (router, send)
    }

    /// The event with the place that its input has now. `None` if it is gone.
    fn translate(&self, mut event: Event) -> Option<Event> {
        if self.inputs.is_empty() {
            return Some(event);
        }
        if let Event::Initial(input, _)
        | Event::Midi(input, _)
        | Event::Adc(input, _)
        | Event::Switch(input, _)
        | Event::Turn(input, _)
        | Event::Unplugged(input)
        | Event::Silent(input) = &mut event
        {
            *input = (*self.inputs.get(input.index())?)?;
        }
        Some(event)
    }

    /// Goes on with another configuration.
    fn load(&mut self, mut load: Box<Load>) {
        // The outputs may change, and the places of their names with them: what
        // the last ones are told is then left out.
        let same_outputs = load.outputs.is_none();
        if same_outputs {
            self.record.load(self.now);
            self.step = Step::Loading;
        }
        let (router, send) = self.split();
        router.replace(&mut load.router, send);
        self.step = Step::Other;
        if !same_outputs {
            self.record.load(self.now);
        }
        std::mem::swap(&mut self.router, &mut load.router);
        std::mem::swap(&mut self.log, &mut load.log);
        std::mem::swap(&mut self.inputs, &mut load.inputs);
        std::mem::swap(&mut self.heard, &mut load.heard);
        // The inputs have other places now: whoever listens asks again.
        self.tape.inputs.clear();
        self.tape.heard.clear();
        if let Some(outputs) = &mut load.outputs {
            std::mem::swap(&mut self.outputs, outputs);
        }
        self.report(None);
        let done = load.done.clone();
        // If nobody waits for it any more, it is dropped here.
        let _ = done.send(load);
    }

    /// What has no room is left out.
    fn look(&mut self, mut look: Box<Look>) {
        look.scene = self.router.scene();
        look.tempo = self.router.tempo();
        look.on_stage = self.router.is_on_stage();
        self.router.values(|place, value| {
            if let Some(room) = look.values.get_mut(place) {
                *room = value;
            }
        });
        for (room, heard) in look.heard.iter_mut().zip(&self.heard) {
            *room = *heard;
        }
        for (room, output) in look.outputs.iter_mut().zip(&self.outputs) {
            *room = output.traffic(self.now);
        }
        let done = look.done.clone();
        let _ = done.try_send(look);
    }

    fn listen(&mut self, mut tape: Box<Tape>) {
        let done = tape.done.take();
        std::mem::swap(&mut self.tape, &mut tape);
        if let Some(done) = done {
            let _ = done.try_send(tape);
        }
    }

    #[cfg(test)]
    pub const fn record(&self) -> &Record {
        &self.record
    }

    fn exchange(&mut self, mut record: Box<Record>) {
        let done = record.done.take();
        std::mem::swap(&mut self.record, &mut record);
        if let Some(done) = done {
            let _ = done.try_send(record);
        }
    }

    /// Handles an event at time `now`. Returns `false` once the engine has to
    /// stop.
    pub fn handle(&mut self, event: Event, now: Duration) -> bool {
        self.poll(now);
        let Some(event) = self.translate(event) else {
            return true;
        };
        match event {
            Event::Load(load) => {
                self.load(load);
                return true;
            }
            Event::Look(look) => {
                self.look(look);
                return true;
            }
            Event::Listen(tape) => {
                self.listen(tape);
                return true;
            }
            Event::Record(record) => {
                self.exchange(record);
                return true;
            }
            Event::Midi(input, _) => {
                if let Some(heard) = self.heard.get_mut(input.index()) {
                    *heard += 1;
                }
            }
            Event::Initial(input, closed) => {
                // Nothing is sent.
                self.router.init_switch(input, closed);
                return true;
            }
            Event::OutputConnected(id, sink) => {
                let output = &mut self.outputs[id.index()];
                output.sink = Some(sink);
                output.failed = false;
                output.free = Duration::ZERO;
                let (router, send) = self.split();
                router.connected(id, send);
                return true;
            }
            Event::OutputDisconnected(id) => {
                self.outputs[id.index()].sink = None;
                return true;
            }
            _ => {}
        }
        self.tape.note(&event);
        self.step = self.record.receive(&event, now);
        let entry = match &event {
            Event::Silent(input) => Some(Log::Silent(*input)),
            _ if !self.log_events => None,
            Event::Midi(input, message) => Some(Log::Received(*input, message.clone())),
            Event::Adc(input, raw) => Some(Log::Read(*input, *raw)),
            Event::Switch(input, closed) => Some(Log::Switched(*input, *closed)),
            Event::Turn(input, clicks) => Some(Log::Turned(*input, *clicks)),
            _ => None,
        };
        if let Some(entry) = entry {
            let _ = self.log.try_send(entry);
        }
        let before = self.router.scene();
        let running = self.route(event, now);
        self.step = Step::Other;
        self.report(before);
        running
    }

    fn route(&mut self, event: Event, now: Duration) -> bool {
        let (router, send) = self.split();
        match event {
            Event::Midi(input, message) => router.handle(input, &message, send),
            Event::Adc(input, raw) => router.adc(input, raw, send),
            Event::Switch(input, closed) => router.switch(input, closed, now, send),
            Event::Turn(input, clicks) => router.turn(input, clicks, send),
            Event::Unplugged(input) | Event::Silent(input) => router.unplug(input, send),
            Event::Scene(scene) => router.select_scene(scene, send),
            Event::Panic => router.panic(send),
            Event::Stop => {
                router.stop(send);
                return false;
            }
            Event::Initial(..)
            | Event::OutputConnected(..)
            | Event::OutputDisconnected(..)
            | Event::Load(_)
            | Event::Look(_)
            | Event::Listen(_)
            | Event::Record(_) => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::sync_channel;

    use super::*;
    use crate::test_support::{FakeSink, config};

    const NOW: Duration = Duration::ZERO;

    #[test]
    fn stopping_releases_the_held_notes() {
        let router = Router::new(&config("03-chord"));
        let input = router.input("keyboard").unwrap();
        let output = router.output("synth").unwrap();
        let (log, logged) = sync_channel(64);
        let mut engine = Engine::new(router, 1, log, false);
        let sink = FakeSink::default();

        engine.handle(Event::OutputConnected(output, Box::new(sink.clone())), NOW);
        let note = Message::parse(&[0x90, 60, 100]).unwrap();
        assert!(engine.handle(Event::Midi(input, note), NOW));
        assert_eq!(
            sink.take(),
            [[0x90, 60, 100], [0x90, 64, 100], [0x90, 67, 100]]
        );
        assert!(!engine.handle(Event::Stop, NOW));
        assert_eq!(
            sink.take(),
            [
                [0x80, 60, 0],
                [0x80, 64, 0],
                [0x80, 67, 0],
                [0xB0, 64, 0],
                [0xB0, 123, 0]
            ]
        );
        assert!(logged.try_recv().is_err());
    }

    #[test]
    fn what_is_due_goes_out_before_the_next_event() {
        let ms = Duration::from_millis;
        let router = Router::new(&config("17-echo"));
        let input = router.input("keyboard").unwrap();
        let output = router.output("synth").unwrap();
        let (log, _logged) = sync_channel(64);
        let mut engine = Engine::new(router, 1, log, false);
        let sink = FakeSink::default();
        engine.handle(Event::OutputConnected(output, Box::new(sink.clone())), NOW);

        let note = |note| Event::Midi(input, Message::parse(&[0x90, note, 127]).unwrap());
        engine.handle(note(60), ms(10));
        assert_eq!(engine.next_deadline(), Some(ms(310)));
        engine.poll(ms(309));
        assert_eq!(sink.take(), [[0x90, 60, 127]]);
        // The thread wakes up a little late, with another event in the queue.
        engine.handle(note(62), ms(311));
        assert_eq!(sink.take(), [[0x90, 60, 76], [0x90, 62, 127]]);
        assert!(!engine.handle(Event::Stop, ms(320)));
        assert_eq!(engine.next_deadline(), None);
    }

    #[test]
    fn the_clock_ticks_on_time_and_stops_at_the_end() {
        let ms = Duration::from_millis;
        let router = Router::new(&config("19-clock"));
        let controller = router.input("controller").unwrap();
        let drums = router.output("drums").unwrap();
        let (log, _logged) = sync_channel(64);
        let mut engine = Engine::new(router, 2, log, false);
        let sink = FakeSink::default();
        engine.handle(Event::OutputConnected(drums, Box::new(sink.clone())), NOW);
        assert_eq!(engine.next_deadline(), Some(ms(25)));
        engine.poll(ms(25));
        assert_eq!(sink.take(), [[0xF8]]);
        let press = Message::parse(&[0xB0, 41, 127]).unwrap();
        // The tick that is due goes out first.
        engine.handle(Event::Midi(controller, press), ms(51));
        assert_eq!(sink.take(), [[0xF8], [0xFA]]);
        assert!(!engine.handle(Event::Stop, ms(60)));
        assert_eq!(sink.take(), [[0xFC]]);
    }

    #[test]
    fn the_tempo_is_reported_with_the_events() {
        for log_events in [true, false] {
            let router = Router::new(&config("18-synced-echo"));
            let drums = router.input("drums").unwrap();
            let (log, logged) = sync_channel(64);
            let mut engine = Engine::new(router, 1, log, log_events);
            for tick in 0..=24 {
                let clock = Message::parse(&[0xF8]).unwrap();
                engine.handle(Event::Midi(drums, clock), Duration::from_millis(25 * tick));
            }
            let found = logged.try_iter().any(|entry| entry == Log::Tempo(100.0));
            assert_eq!(found, log_events);
        }
    }

    #[test]
    fn notes_that_a_delay_ignores_are_reported_once() {
        let router = Router::new(&config("17-echo"));
        let input = router.input("keyboard").unwrap();
        let (log, logged) = sync_channel(64);
        let mut engine = Engine::new(router, 1, log, false);
        for note in (0..128).cycle().take(2000) {
            for status in [0x90, 0x80] {
                let message = Message::parse(&[status, note, 100]).unwrap();
                engine.handle(Event::Midi(input, message), NOW);
            }
        }
        assert_eq!(logged.try_iter().collect::<Vec<_>>(), [Log::Full]);
    }

    #[test]
    fn an_output_receives_its_settings_each_time_it_is_connected() {
        let router = Router::new(&config("10-settings"));
        let output = router.output("synth").unwrap();
        let (log, _logged) = sync_channel(64);
        let mut engine = Engine::new(router, 1, log, false);
        let sink = FakeSink::default();
        for _ in 0..2 {
            engine.handle(Event::OutputConnected(output, Box::new(sink.clone())), NOW);
            let sent = sink.take();
            assert_eq!(sent[0], [0xB0, 7, 102]);
            assert_eq!(sent[1], [0xC0, 4]);
            engine.handle(Event::OutputDisconnected(output), NOW);
        }
    }

    #[test]
    fn a_failing_output_is_reported_once() {
        let router = Router::new(&config("00-passthrough"));
        let input = router.input("keyboard").unwrap();
        let output = router.output("synth").unwrap();
        let (log, logged) = sync_channel(64);
        let mut engine = Engine::new(router, 1, log, false);
        let sink = FakeSink::default();
        sink.fail(true);

        let clock = Message::parse(&[0xF8]).unwrap();
        engine.handle(Event::Midi(input, clock.clone()), NOW);
        engine.handle(Event::OutputConnected(output, Box::new(sink.clone())), NOW);
        engine.handle(Event::Midi(input, clock.clone()), NOW);
        engine.handle(Event::Midi(input, clock), NOW);
        assert_eq!(
            logged.try_iter().collect::<Vec<_>>(),
            [Log::SendFailed(output, "broken".into())]
        );
    }

    #[test]
    fn a_control_that_waits_is_logged_on_demand() {
        for wanted in [true, false] {
            let router = Router::new(&config("12-pickup"));
            let controller = router.input("controller").unwrap();
            let knob = router.input("knob").unwrap();
            let (log, logged) = sync_channel(64);
            let mut engine = Engine::new(router, 1, log, wanted);
            // The knob at 10, the second scene, the knob at 20.
            for bytes in [[0xB0, 16, 10], [0xB0, 33, 127], [0xB0, 16, 20]] {
                let message = Message::parse(&bytes).unwrap();
                engine.handle(Event::Midi(controller, message), NOW);
            }
            let waiting = Log::Waiting(Waiting {
                input: knob,
                target: Message::parse(&[0xB0, 91, 64]).unwrap(),
                value: 20,
            });
            let last = logged.try_iter().last();
            assert_eq!(last == Some(waiting), wanted, "{last:?}");
        }
    }

    #[test]
    fn what_the_inputs_receive_is_logged_on_demand() {
        for wanted in [true, false] {
            let router = Router::new(&config("02-gpio"));
            let pot = router.input("pot").unwrap();
            let button = router.input("button").unwrap();
            let (log, logged) = sync_channel(64);
            let mut engine = Engine::new(router, 1, log, wanted);
            engine.handle(Event::Adc(pot, 512), NOW);
            engine.handle(Event::Switch(button, true), NOW);
            let all = [Log::Read(pot, 512), Log::Switched(button, true)];
            let expected = if wanted { &all[..] } else { &[] };
            assert_eq!(logged.try_iter().collect::<Vec<_>>(), expected);
        }
    }

    #[test]
    fn a_scene_that_is_asked_for_is_reported() {
        let router = Router::new(&config("06-scenes"));
        let (log, logged) = sync_channel(64);
        let mut engine = Engine::new(router, 1, log, false);
        let active = SharedScene::default();
        engine.share_scene(active.clone());
        assert!(engine.handle(Event::Scene(1), NOW));
        assert_eq!(logged.try_iter().collect::<Vec<_>>(), [Log::Scene(1)]);
        assert_eq!(active.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_scene_change_is_reported_once() {
        let router = Router::new(&config("06-scenes"));
        let input = router.input("controller").unwrap();
        let (log, logged) = sync_channel(64);
        let mut engine = Engine::new(router, 1, log, false);
        let active = SharedScene::default();
        engine.share_scene(active.clone());
        for value in [127, 0, 127] {
            let press = Message::parse(&[0xB0, 33, value]).unwrap();
            engine.handle(Event::Midi(input, press), NOW);
        }
        assert_eq!(logged.try_iter().collect::<Vec<_>>(), [Log::Scene(1)]);
        assert_eq!(active.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_look_shows_what_goes_through() {
        let router = Router::new(&config("03-chord"));
        let input = router.input("keyboard").unwrap();
        let output = router.output("synth").unwrap();
        let mut engine = Engine::new(router, 1, sync_channel(1).0, false);
        let sink = Box::new(FakeSink::default());
        engine.handle(Event::OutputConnected(output, sink), NOW);
        let mut look = |now| {
            let (done, filled) = sync_channel(1);
            let look = Look {
                scene: Some(5),
                values: Vec::new(),
                heard: vec![0],
                outputs: vec![Traffic::default()],
                tempo: None,
                on_stage: false,
                done,
            };
            engine.handle(Event::Look(Box::new(look)), now);
            let look = filled.try_recv().unwrap();
            assert_eq!(look.scene, None);
            let note = Message::parse(&[0x90, 60, 100]).unwrap();
            engine.handle(Event::Midi(input, note), now);
            (look.heard[0], look.outputs[0])
        };
        assert_eq!(look(NOW), (0, Traffic::default()));
        // Three notes of three bytes.
        let time = |bytes: u32| BYTE * bytes;
        let traffic = |messages, late, busy| Traffic {
            messages,
            late,
            busy,
        };
        assert_eq!(look(NOW), (1, traffic(3, time(9), time(9))));
        // Releases of the same notes come before they sound again.
        let (heard, second) = look(time(4));
        assert_eq!((heard, second.late), (2, second.busy - time(4)));
        let (heard, third) = look(Duration::from_secs(1));
        assert_eq!((heard, third.late), (3, NOW));
        assert!(third.busy > second.busy);
    }

    #[test]
    fn what_is_wanted_is_noted_until_there_is_no_room() {
        let router = Router::new(&config("02-gpio"));
        let [pot, button] = ["pot", "button"].map(|name| router.input(name).unwrap());
        let mut engine = Engine::new(router, 1, sync_channel(1).0, false);
        let (done, noted) = sync_channel(1);
        let listen = |engine: &mut Engine, inputs: [bool; 2]| {
            let tape = Tape {
                inputs: inputs.to_vec(),
                heard: Vec::with_capacity(2),
                done: Some(done.clone()),
            };
            engine.handle(Event::Listen(Box::new(tape)), NOW);
            noted.try_recv().unwrap().heard
        };
        // Nobody listened yet.
        engine.handle(Event::Adc(pot, 1), NOW);
        assert_eq!(listen(&mut engine, [true, true]), []);
        engine.handle(Event::Adc(pot, 2), NOW);
        engine.handle(Event::Switch(button, true), NOW);
        engine.handle(Event::Adc(pot, 3), NOW);
        assert_eq!(
            listen(&mut engine, [pot.index() == 0, pot.index() == 1]),
            [(pot, Reading::Raw(2)), (button, Reading::Closed(true))]
        );
        engine.handle(Event::Switch(button, false), NOW);
        assert_eq!(listen(&mut engine, [true, true]), []);
    }
}
