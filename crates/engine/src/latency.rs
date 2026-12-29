//! `midiweaver latency`: how long a message takes to come back through a
//! loopback, with or without the engine in between.

use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use midiweaver_core::config::UsbKeys;
use midiweaver_io::midi::{Alsa, Backend, Port};

use crate::devices::matching;

const PROBES: usize = 1000;
const INTERVAL: Duration = Duration::from_millis(5);
/// A probe that takes longer is lost.
const TIMEOUT: Duration = Duration::from_millis(500);

pub fn latency(send_to: &str, receive_from: &str) -> ExitCode {
    let times = Alsa::new()
        .map_err(|error| error.to_string())
        .and_then(|mut alsa| {
            let to = find(alsa.outputs(), send_to)?;
            let from = find(alsa.inputs(), receive_from)?;
            println!("sending to `{}`, receiving from `{}`", to.name, from.name);
            measure(&mut alsa, &to, &from, PROBES, INTERVAL, TIMEOUT)
        });
    match times {
        Ok(times) => {
            println!("{}", summary(&times, PROBES));
            if times.len() == PROBES {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn find(ports: Vec<Port>, name: &str) -> Result<Port, String> {
    match matching(&ports, name, &UsbKeys::default()).as_slice() {
        [port] => Ok((*port).clone()),
        [] => Err(format!("no port matches `{name}`: see `midiweaver ports`")),
        _ => Err(format!("several ports match `{name}`")),
    }
}

/// The round trip of each probe that came back.
fn measure(
    backend: &mut impl Backend,
    to: &Port,
    from: &Port,
    probes: usize,
    interval: Duration,
    timeout: Duration,
) -> Result<Vec<Duration>, String> {
    let (arrivals, arrived) = mpsc::channel();
    let _input = backend.open_input(
        from,
        Box::new(move |bytes| {
            let _ = arrivals.send((Instant::now(), bytes.to_vec()));
        }),
    )?;
    let mut output = backend.open_output(to)?;

    let mut times = Vec::with_capacity(probes);
    for number in 0..probes {
        // Controller 119 of channel 16 is rarely used. The value tells a
        // probe from a late one.
        let probe = [0xBF, 119, (number % 128) as u8];
        arrived.try_iter().for_each(drop);
        let sent = Instant::now();
        output.send(&probe)?;
        while let Ok((at, bytes)) = arrived.recv_timeout(timeout.saturating_sub(sent.elapsed())) {
            if bytes == probe {
                times.push(at.duration_since(sent));
                break;
            }
        }
        thread::sleep(interval);
    }
    Ok(times)
}

fn summary(times: &[Duration], probes: usize) -> String {
    let mut sorted = times.to_vec();
    sorted.sort_unstable();
    let mut text = format!("{} of {probes} messages came back", sorted.len());
    if sorted.is_empty() {
        text.push_str(": is something connecting the two ports?");
        return text;
    }
    // The smallest time that at least `percent` of the messages did not exceed.
    let at = |percent: usize| {
        let rank = (sorted.len() * percent).div_ceil(100).max(1);
        sorted[rank - 1].as_secs_f64() * 1000.0
    };
    text.push_str(&format!(
        "\nmin {:.3} ms, median {:.3} ms, p99 {:.3} ms, max {:.3} ms",
        at(0),
        at(50),
        at(99),
        at(100)
    ));
    text
}

#[cfg(test)]
mod tests {
    use std::any::Any;
    use std::sync::{Arc, Mutex};

    use midiweaver_io::midi::{Receiver, Sink};

    use super::*;

    type Wire = Arc<Mutex<Option<Receiver>>>;

    /// What is sent comes back at once, unless its value is in `lost`.
    struct Loopback {
        wire: Wire,
        lost: u8,
    }

    struct LoopSink(Wire, u8);

    impl Sink for LoopSink {
        fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
            if bytes[2] != self.1 {
                let mut wire = self.0.lock().unwrap();
                let receive = wire.as_mut().ok_or("no input")?;
                // Something else on the port is not taken for the probe.
                receive(&[0xF8]);
                receive(bytes);
            }
            Ok(())
        }
    }

    impl Backend for Loopback {
        fn inputs(&mut self) -> Vec<Port> {
            Vec::new()
        }

        fn outputs(&mut self) -> Vec<Port> {
            Vec::new()
        }

        fn open_input(&mut self, _: &Port, receive: Receiver) -> Result<Box<dyn Any>, String> {
            *self.wire.lock().unwrap() = Some(receive);
            Ok(Box::new(()))
        }

        fn open_output(&mut self, _: &Port) -> Result<Box<dyn Sink>, String> {
            Ok(Box::new(LoopSink(Arc::clone(&self.wire), self.lost)))
        }

        fn serial(&mut self, _: &str) -> Option<Port> {
            None
        }

        fn open_serial(&mut self, port: &Port) -> Result<Box<dyn Sink>, String> {
            self.open_output(port)
        }
    }

    #[test]
    fn returning_probes_are_timed_and_lost_ones_counted() {
        let mut backend = Loopback {
            wire: Wire::default(),
            lost: 3,
        };
        let port = Port {
            id: "loop".into(),
            name: "loop".into(),
            usb: None,
        };
        let times = measure(
            &mut backend,
            &port,
            &port,
            5,
            Duration::ZERO,
            Duration::ZERO,
        );
        assert_eq!(times.unwrap().len(), 4);
    }

    #[test]
    fn the_summary_gives_percentiles() {
        let times: Vec<Duration> = (1..=100).rev().map(Duration::from_millis).collect();
        assert_eq!(
            summary(&times, 101),
            "100 of 101 messages came back\n\
             min 1.000 ms, median 50.000 ms, p99 99.000 ms, max 100.000 ms"
        );
        assert!(summary(&[], 3).starts_with("0 of 3 messages came back: "));
    }
}
