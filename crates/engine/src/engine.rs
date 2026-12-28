//! The real-time path: one thread that routes events and writes to the
//! outputs. It never waits on anything but its events.

use std::sync::mpsc::SyncSender;

use midiweaver_core::midi::Message;
use midiweaver_core::router::{PortId, Router};
use midiweaver_io::midi::Sink;

pub enum Event {
    Midi(PortId, Message),
    /// A potentiometer moved: its raw reading.
    Adc(PortId, u16),
    Unplugged(PortId),
    OutputConnected(PortId, Box<dyn Sink>),
    OutputDisconnected(PortId),
    Panic,
    Stop,
}

/// Printed by another thread.
#[derive(Debug, PartialEq, Eq)]
pub enum Log {
    Received(PortId, Message),
    Sent(PortId, Message),
    SendFailed(PortId, String),
}

struct Output {
    sink: Option<Box<dyn Sink>>,
    /// A failure is reported once, until a message goes through again.
    failed: bool,
}

pub struct Engine {
    router: Router,
    outputs: Vec<Output>,
    bytes: Vec<u8>,
    /// Entries are dropped rather than waiting for the printer.
    log: SyncSender<Log>,
    log_events: bool,
}

impl Engine {
    pub fn new(router: Router, outputs: usize, log: SyncSender<Log>, log_events: bool) -> Self {
        Self {
            router,
            outputs: (0..outputs)
                .map(|_| Output {
                    sink: None,
                    failed: false,
                })
                .collect(),
            bytes: Vec::with_capacity(1024),
            log,
            log_events,
        }
    }

    /// Returns `false` once the engine has to stop.
    pub fn handle(&mut self, event: Event) -> bool {
        let Self {
            router,
            outputs,
            bytes,
            log,
            log_events,
        } = self;
        let send = |to: PortId, message: &Message| {
            let output = &mut outputs[to.index()];
            // A missing device loses what is sent to it.
            let Some(sink) = &mut output.sink else {
                return;
            };
            message.write(bytes);
            match sink.send(bytes) {
                Ok(()) => {
                    output.failed = false;
                    if *log_events {
                        let _ = log.try_send(Log::Sent(to, message.clone()));
                    }
                }
                Err(error) => {
                    if !output.failed {
                        let _ = log.try_send(Log::SendFailed(to, error));
                    }
                    output.failed = true;
                }
            }
        };
        match event {
            Event::Midi(input, message) => {
                if *log_events {
                    let _ = log.try_send(Log::Received(input, message.clone()));
                }
                router.handle(input, &message, send);
            }
            Event::Adc(input, raw) => router.adc(input, raw, send),
            Event::Unplugged(input) => router.unplug(input, send),
            Event::OutputConnected(id, sink) => {
                outputs[id.index()] = Output {
                    sink: Some(sink),
                    failed: false,
                };
            }
            Event::OutputDisconnected(id) => outputs[id.index()].sink = None,
            Event::Panic => router.panic(send),
            Event::Stop => {
                router.panic(send);
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::sync_channel;

    use super::*;
    use crate::test_support::{FakeSink, config};

    #[test]
    fn stopping_releases_the_held_notes() {
        let router = Router::new(&config("03-chord"));
        let input = router.input("keyboard").unwrap();
        let output = router.output("synth").unwrap();
        let (log, logged) = sync_channel(64);
        let mut engine = Engine::new(router, 1, log, false);
        let sink = FakeSink::default();

        engine.handle(Event::OutputConnected(output, Box::new(sink.clone())));
        let note = Message::parse(&[0x90, 60, 100]).unwrap();
        assert!(engine.handle(Event::Midi(input, note)));
        assert_eq!(
            sink.take(),
            [[0x90, 60, 100], [0x90, 64, 100], [0x90, 67, 100]]
        );
        assert!(!engine.handle(Event::Stop));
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
    fn a_failing_output_is_reported_once() {
        let router = Router::new(&config("00-passthrough"));
        let input = router.input("keyboard").unwrap();
        let output = router.output("synth").unwrap();
        let (log, logged) = sync_channel(64);
        let mut engine = Engine::new(router, 1, log, false);
        let sink = FakeSink::default();
        sink.fail(true);

        let clock = Message::parse(&[0xF8]).unwrap();
        engine.handle(Event::Midi(input, clock.clone()));
        engine.handle(Event::OutputConnected(output, Box::new(sink.clone())));
        engine.handle(Event::Midi(input, clock.clone()));
        engine.handle(Event::Midi(input, clock));
        assert_eq!(
            logged.try_iter().collect::<Vec<_>>(),
            [Log::SendFailed(output, "broken".into())]
        );
    }
}
