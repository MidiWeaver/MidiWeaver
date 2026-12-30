//! MIDI on a serial port, such as the UART of the Pi wired to a DIN socket.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rustix::fs::{Mode, OFlags, fcntl_getfl, fcntl_setfl};
use rustix::io::Errno;
use rustix::termios::{
    self, ControlModes, InputModes, OptionalActions, QueueSelector, SpecialCodeIndex,
};

use crate::midi::{Received, Receiver as Receive, Sink};
use crate::stream::Stream;

/// Fixed by the MIDI specification.
const BAUD: u32 = 31_250;
/// Reading gives up after this long without a byte.
const PAUSE: Duration = Duration::from_millis(100);
/// Sent all the time by some devices, at most 300 ms apart, so that the other
/// end notices when they are unplugged.
const ACTIVE_SENSING: u8 = 0xFE;
/// A device that sends it and is silent for this long is gone.
const SILENCE: Duration = Duration::from_millis(330);

/// The sending side of a port. Writing waits once the buffer of the port is
/// full, so it is done by a thread of its own.
///
/// The queue has no limit: dropping a message could leave a note sounding.
pub struct Output {
    /// `None` only while closing.
    queue: Option<Sender<Vec<u8>>>,
    writer: Option<JoinHandle<()>>,
    /// Why the writer stopped.
    error: Arc<OnceLock<String>>,
}

impl Sink for Output {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        let queue = self.queue.as_ref().ok_or("closed")?;
        queue.send(bytes.to_vec()).map_err(|_| {
            let error = self.error.get();
            error.map_or_else(|| "the writer stopped".into(), Clone::clone)
        })
    }
}

/// Waits until everything has been sent: it ends with the last note offs.
impl Drop for Output {
    fn drop(&mut self) {
        self.queue = None;
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

/// # Errors
/// Fails, with a message for the user, if the port cannot be used.
/// The input and the output of a DIN connection share one port.
pub fn open(path: &Path) -> Result<Arc<File>, String> {
    let port = configure(path).map_err(|error| {
        format!(
            "cannot use {} ({error}): check that your user is in the `dialout` group \
             and that nothing else uses this port, such as the serial console",
            path.display()
        )
    })?;
    Ok(Arc::new(port))
}

/// Starts to send.
#[must_use]
pub fn output(port: Arc<File>) -> Output {
    let (queue, messages) = mpsc::channel();
    let error = Arc::new(OnceLock::new());
    let reason = Arc::clone(&error);
    let writer = thread::spawn(move || {
        if let Err(error) = write(&port, &messages) {
            let _ = reason.set(error.to_string());
        }
    });
    Output {
        queue: Some(queue),
        writer: Some(writer),
        error,
    }
}

fn write(mut port: &File, messages: &Receiver<Vec<u8>>) -> std::io::Result<()> {
    for message in messages {
        port.write_all(&message)?;
    }
    Ok(termios::tcdrain(port)?)
}

/// The receiving side of a port, until it is dropped.
pub struct Input {
    stop: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
}

/// Nothing is received once this returns.
impl Drop for Input {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// Starts to receive.
#[must_use]
pub fn input(port: Arc<File>, receive: Receive) -> Input {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    // What came before is too old.
    let _ = termios::tcflush(&port, QueueSelector::IFlush);
    let reader = thread::spawn(move || read(&port, receive, &stopped));
    Input {
        stop,
        reader: Some(reader),
    }
}

/// Ends when asked to, or if the port breaks.
fn read(mut port: &File, mut receive: Receive, stop: &AtomicBool) {
    let mut stream = Stream::default();
    let mut watched = false;
    let mut last = Instant::now();
    let mut bytes = [0; 256];
    while !stop.load(Ordering::Relaxed) {
        let start = Instant::now();
        let Ok(count) = port.read(&mut bytes) else {
            return;
        };
        if count > 0 {
            last = Instant::now();
        } else if watched && last.elapsed() >= SILENCE {
            // Until it sends Active Sensing again.
            watched = false;
            receive(Received::Silence);
        } else if start.elapsed() < PAUSE / 2 {
            // A port that is gone does not wait.
            thread::sleep(PAUSE);
        }
        for byte in &bytes[..count] {
            watched |= *byte == ACTIVE_SENSING;
            stream.push(*byte, |message| receive(Received::Message(message)));
        }
    }
}

/// 31250 baud, 8 bits, no parity, 1 stop bit, no flow control.
fn configure(path: &Path) -> Result<File, Errno> {
    // Without NONBLOCK, opening could wait for a modem.
    let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let port = rustix::fs::open(path, flags, Mode::empty())?;
    let mut settings = termios::tcgetattr(&port)?;
    settings.make_raw();
    settings
        .control_modes
        .remove(ControlModes::CSTOPB | ControlModes::CRTSCTS);
    settings.control_modes.insert(ControlModes::CLOCAL);
    // Bytes that arrive damaged, and an unplugged cable, are not zeros.
    settings
        .input_modes
        .insert(InputModes::IGNBRK | InputModes::IGNPAR);
    // Reading waits for one byte, or for a pause given in tenths of a second.
    settings.special_codes[SpecialCodeIndex::VMIN] = 0;
    settings.special_codes[SpecialCodeIndex::VTIME] = (PAUSE.as_millis() / 100) as u8;
    settings.set_speed(BAUD)?;
    termios::tcsetattr(&port, OptionalActions::Now, &settings)?;
    // A port that cannot run at this speed takes another one without an error.
    if termios::tcgetattr(&port)?.output_speed() != BAUD {
        return Err(Errno::INVAL);
    }
    // A second program would mix its bytes with ours.
    termios::ioctl_tiocexcl(&port)?;
    fcntl_setfl(&port, fcntl_getfl(&port)? - OFlags::NONBLOCK)?;
    Ok(File::from(port))
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::os::unix::ffi::OsStrExt;
    use std::path::PathBuf;

    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    use rustix::termios::{LocalModes, OutputModes};

    use super::*;

    /// A pseudo-terminal stands for the port: the other end of the cable, and
    /// the path to open.
    fn cable() -> (File, PathBuf) {
        let end = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        grantpt(&end).unwrap();
        unlockpt(&end).unwrap();
        let name = ptsname(&end, Vec::new()).unwrap();
        let path = Path::new(std::ffi::OsStr::from_bytes(name.as_bytes())).to_owned();
        (File::from(end), path)
    }

    fn sender(path: &Path) -> Output {
        output(open(path).unwrap())
    }

    /// Everything that is received, as text.
    fn receiver(port: Arc<File>) -> (Input, Receiver<String>) {
        let (received, messages) = mpsc::channel();
        let receive = move |what: Received<'_>| {
            let _ = received.send(match what {
                Received::Message(bytes) => format!("{bytes:x?}"),
                Received::Silence => "silence".into(),
            });
        };
        (input(port, Box::new(receive)), messages)
    }

    fn next(messages: &Receiver<String>) -> String {
        messages.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    fn take(end: &mut File, length: usize) -> Vec<u8> {
        let mut bytes = vec![0; length];
        end.read_exact(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn bytes_arrive_unchanged_and_in_order() {
        let (mut end, path) = cable();
        let mut port = sender(&path);
        // Those that a terminal would change or act upon: newlines, Ctrl-C,
        // Ctrl-Q and Ctrl-S.
        let sent = [
            &[0x90, 60, 100][..],
            &[0xB0, 10, 13],
            &[0xB0, 3, 17],
            &[0xF0, 19, 0, 127, 0xF7],
            &[0xF8],
        ];
        for message in sent {
            port.send(message).unwrap();
        }
        let sent = sent.concat();
        assert_eq!(take(&mut end, sent.len()), sent);
    }

    #[test]
    fn the_port_has_the_midi_settings() {
        let (end, path) = cable();
        let _port = open(&path).unwrap();
        // Both ends of a pseudo-terminal share their settings.
        let settings = termios::tcgetattr(&end).unwrap();
        assert_eq!(settings.output_speed(), 31_250);
        let modes = settings.control_modes;
        assert!(modes.contains(ControlModes::CS8 | ControlModes::CLOCAL));
        assert!(
            !modes.intersects(ControlModes::CSTOPB | ControlModes::PARENB | ControlModes::CRTSCTS)
        );
        assert!(!settings.output_modes.contains(OutputModes::OPOST));
        assert!(!settings.input_modes.contains(InputModes::IXON));
        assert!(
            !settings
                .local_modes
                .intersects(LocalModes::ECHO | LocalModes::ISIG)
        );
    }

    #[test]
    fn sending_never_waits_and_closing_sends_what_is_left() {
        let (mut end, path) = cable();
        let mut port = sender(&path);
        // Far more than the buffer of the port, which nobody reads yet.
        let count = 100_000;
        for _ in 0..count {
            port.send(&[0x80, 60, 0]).unwrap();
        }
        let closing = thread::spawn(move || drop(port));
        let bytes = take(&mut end, count * 3);
        assert!(bytes.chunks(3).all(|message| message == [0x80, 60, 0]));
        closing.join().unwrap();
    }

    #[test]
    fn a_broken_port_is_reported() {
        let (end, path) = cable();
        let mut port = sender(&path);
        drop(end);
        // The writer notices at its first message.
        let error = loop {
            if let Err(error) = port.send(&[0xF8]) {
                break error;
            }
            thread::yield_now();
        };
        assert!(error.contains("Input/output error"), "{error}");
    }

    #[test]
    fn a_port_that_cannot_be_used_is_explained() {
        for path in ["/dev/ttyMissing0", "/dev/null"] {
            let error = open(Path::new(path)).err().unwrap();
            assert!(
                error.starts_with(&format!("cannot use {path} (")),
                "{error}"
            );
            assert!(error.contains("`dialout`"), "{error}");
        }
    }

    #[test]
    fn messages_are_received_while_others_are_sent() {
        let (mut end, path) = cable();
        let port = open(&path).unwrap();
        let mut sending = output(Arc::clone(&port));
        let (receiving, messages) = receiver(port);
        // In several parts, with a clock and a status left out.
        end.write_all(&[0x90, 60]).unwrap();
        end.write_all(&[0xF8, 100, 62, 100]).unwrap();
        assert_eq!(next(&messages), "[f8]");
        assert_eq!(next(&messages), "[90, 3c, 64]");
        assert_eq!(next(&messages), "[90, 3e, 64]");
        sending.send(&[0x80, 60, 0]).unwrap();
        assert_eq!(take(&mut end, 3), [0x80, 60, 0]);

        // The output still works once the input is closed.
        drop(receiving);
        assert!(messages.recv().is_err());
        sending.send(&[0x80, 62, 0]).unwrap();
        assert_eq!(take(&mut end, 3), [0x80, 62, 0]);
    }

    #[test]
    fn a_device_that_stops_its_active_sensing_is_gone() {
        let (mut end, path) = cable();
        let (_receiving, messages) = receiver(open(&path).unwrap());
        // Nothing is expected from the others.
        end.write_all(&[0x90, 60, 100]).unwrap();
        assert_eq!(next(&messages), "[90, 3c, 64]");
        thread::sleep(SILENCE + PAUSE * 2);
        assert!(messages.try_recv().is_err());

        for _ in 0..4 {
            end.write_all(&[ACTIVE_SENSING]).unwrap();
            assert_eq!(next(&messages), "[fe]");
            thread::sleep(PAUSE * 2);
        }
        let start = Instant::now();
        assert_eq!(next(&messages), "silence");
        assert!(start.elapsed() < Duration::from_secs(2));
        // Once only.
        thread::sleep(SILENCE + PAUSE * 2);
        assert!(messages.try_recv().is_err());
    }

    #[test]
    fn closing_an_input_that_is_gone_does_not_wait() {
        let (end, path) = cable();
        let (receiving, _messages) = receiver(open(&path).unwrap());
        drop(end);
        drop(receiving);
    }
}
