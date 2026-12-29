//! MIDI on a serial port, such as the UART of the Pi wired to a DIN socket.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};

use rustix::fs::{Mode, OFlags, fcntl_getfl, fcntl_setfl};
use rustix::io::Errno;
use rustix::termios::{self, ControlModes, OptionalActions};

use crate::midi::Sink;

/// Fixed by the MIDI specification.
const BAUD: u32 = 31_250;

/// An open port. Writing waits once the buffer of the port is full, so it is
/// done by a thread of its own.
///
/// The queue has no limit: dropping a message could leave a note sounding.
pub struct Serial {
    /// `None` only while closing.
    queue: Option<Sender<Vec<u8>>>,
    writer: Option<JoinHandle<()>>,
    /// Why the writer stopped.
    error: Arc<OnceLock<String>>,
}

impl Sink for Serial {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        let queue = self.queue.as_ref().ok_or("closed")?;
        queue.send(bytes.to_vec()).map_err(|_| {
            let error = self.error.get();
            error.map_or_else(|| "the writer stopped".into(), Clone::clone)
        })
    }
}

/// Waits until everything has been sent: it ends with the last note offs.
impl Drop for Serial {
    fn drop(&mut self) {
        self.queue = None;
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

/// # Errors
/// Fails, with a message for the user, if the port cannot be used.
pub fn open(path: &Path) -> Result<Serial, String> {
    let port = configure(path).map_err(|error| {
        format!(
            "cannot use {} ({error}): check that your user is in the `dialout` group \
             and that nothing else uses this port, such as the serial console",
            path.display()
        )
    })?;
    let (queue, messages) = mpsc::channel();
    let error = Arc::new(OnceLock::new());
    let reason = Arc::clone(&error);
    let writer = thread::spawn(move || {
        if let Err(error) = write(port, &messages) {
            let _ = reason.set(error.to_string());
        }
    });
    Ok(Serial {
        queue: Some(queue),
        writer: Some(writer),
        error,
    })
}

fn write(mut port: File, messages: &Receiver<Vec<u8>>) -> std::io::Result<()> {
    for message in messages {
        port.write_all(&message)?;
    }
    Ok(termios::tcdrain(&port)?)
}

/// 31250 baud, 8 bits, no parity, 1 stop bit, no flow control.
fn configure(path: &Path) -> Result<File, Errno> {
    // Without NONBLOCK, opening could wait for a modem.
    let flags = OFlags::WRONLY | OFlags::NOCTTY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let port = rustix::fs::open(path, flags, Mode::empty())?;
    let mut settings = termios::tcgetattr(&port)?;
    settings.make_raw();
    settings
        .control_modes
        .remove(ControlModes::CSTOPB | ControlModes::CRTSCTS);
    settings.control_modes.insert(ControlModes::CLOCAL);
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
    use rustix::termios::{InputModes, LocalModes, OutputModes};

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

    fn read(end: &mut File, length: usize) -> Vec<u8> {
        let mut bytes = vec![0; length];
        end.read_exact(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn bytes_arrive_unchanged_and_in_order() {
        let (mut end, path) = cable();
        let mut port = open(&path).unwrap();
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
        assert_eq!(read(&mut end, sent.len()), sent);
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
        let mut port = open(&path).unwrap();
        // Far more than the buffer of the port, which nobody reads yet.
        let count = 100_000;
        for _ in 0..count {
            port.send(&[0x80, 60, 0]).unwrap();
        }
        let closing = thread::spawn(move || drop(port));
        let bytes = read(&mut end, count * 3);
        assert!(bytes.chunks(3).all(|message| message == [0x80, 60, 0]));
        closing.join().unwrap();
    }

    #[test]
    fn a_broken_port_is_reported() {
        let (end, path) = cable();
        let mut port = open(&path).unwrap();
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
}
