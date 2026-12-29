//! `midiweaver send`: sends one message, to try an output or to play the part
//! of a device.

use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use midiweaver_core::midi::Message;
use midiweaver_io::midi::{Alsa, Backend, Sink};
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::devices::find;

/// How long a note is held.
const HOLD: Duration = Duration::from_millis(500);

const MESSAGES: &str = "note <channel> <note> <velocity>, cc <channel> <number> <value>, program <channel> <number>, pitchbend <channel> <-8192..8191> or aftertouch <channel> <value>";

pub fn send(to: &str, message: &[String]) -> ExitCode {
    crate::exit(start(to, message))
}

fn start(to: &str, message: &[String]) -> Result<(), String> {
    let message = parse(message)?;
    let mut alsa = Alsa::new().map_err(|error| error.to_string())?;
    let (name, mut sink) = open(&mut alsa, to)?;
    // Ctrl-C must not cut a note before its end.
    let _signals = Signals::new([SIGINT, SIGTERM])
        .map_err(|error| format!("cannot handle signals: {error}"))?;
    println!("sending to `{name}`: {message}");
    play(sink.as_mut(), &message, HOLD)
}

/// A port of `midiweaver ports`, or a serial port such as `ttyAMA0`.
fn open(backend: &mut impl Backend, to: &str) -> Result<(String, Box<dyn Sink>), String> {
    if to.starts_with("tty") {
        let port = backend.serial(to).ok_or_else(|| {
            format!("/dev/{to} does not exist: check that the serial port is enabled")
        })?;
        return Ok((port.name.clone(), backend.open_serial(&port)?));
    }
    let port = find(&backend.outputs(), to)?;
    Ok((port.name.clone(), backend.open_output(&port)?))
}

/// A note is released after `hold`.
fn play(sink: &mut dyn Sink, message: &Message, hold: Duration) -> Result<(), String> {
    let mut bytes = Vec::new();
    message.write(&mut bytes);
    sink.send(&bytes)?;
    if let Message::NoteOn { channel, note, .. } = *message {
        thread::sleep(hold);
        let release = Message::NoteOff {
            channel,
            note,
            velocity: 0,
        };
        release.write(&mut bytes);
        sink.send(&bytes)?;
    }
    Ok(())
}

fn parse(words: &[String]) -> Result<Message, String> {
    let (kind, numbers) = words.split_first().ok_or_else(|| expected("nothing"))?;
    let numbers: Option<Vec<i16>> = numbers.iter().map(|word| word.parse().ok()).collect();
    let numbers = numbers.ok_or_else(|| expected(&words.join(" ")))?;
    let channel = |value| in_range("channel", value, 1, 16);
    let data = |name, value| in_range(name, value, 0, 127);
    Ok(match (kind.as_str(), numbers.as_slice()) {
        ("note", &[c, note, velocity]) => Message::NoteOn {
            channel: channel(c)?,
            note: data("note", note)?,
            // 0 would be a release.
            velocity: in_range("velocity", velocity, 1, 127)?,
        },
        ("cc", &[c, number, value]) => Message::ControlChange {
            channel: channel(c)?,
            number: data("number", number)?,
            value: data("value", value)?,
        },
        ("program", &[c, number]) => Message::ProgramChange {
            channel: channel(c)?,
            number: data("number", number)?,
        },
        ("aftertouch", &[c, value]) => Message::ChannelPressure {
            channel: channel(c)?,
            value: data("value", value)?,
        },
        ("pitchbend", &[c, value]) => Message::PitchBend {
            channel: channel(c)?,
            value: in_range("value", value, -8192, 8191)?,
        },
        _ => return Err(expected(&words.join(" "))),
    })
}

fn expected(found: &str) -> String {
    format!("wrong message `{found}`: expected {MESSAGES}")
}

fn in_range<T: TryFrom<i16>>(name: &str, value: i16, min: i16, max: i16) -> Result<T, String> {
    let wrong = || format!("{name} must be from {min} to {max}, not {value}");
    if !(min..=max).contains(&value) {
        return Err(wrong());
    }
    T::try_from(value).map_err(|_| wrong())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{FakeBackend, FakeSink};

    fn words(text: &str) -> Result<Message, String> {
        let words: Vec<String> = text.split_whitespace().map(Into::into).collect();
        parse(&words)
    }

    #[test]
    fn a_note_is_released() {
        let sink = FakeSink::default();
        let note = words("note 1 60 100").unwrap();
        play(&mut sink.clone(), &note, Duration::ZERO).unwrap();
        assert_eq!(sink.take(), [[0x90, 60, 100], [0x80, 60, 0]]);
    }

    #[test]
    fn the_other_messages_are_sent_alone() {
        for (text, bytes) in [
            ("cc 2 74 127", &[0xB1, 74, 127][..]),
            ("program 16 5", &[0xCF, 5]),
            ("aftertouch 1 90", &[0xD0, 90]),
            ("pitchbend 1 -8192", &[0xE0, 0, 0]),
        ] {
            let sink = FakeSink::default();
            play(&mut sink.clone(), &words(text).unwrap(), Duration::ZERO).unwrap();
            assert_eq!(sink.take(), [bytes], "{text}");
        }
    }

    #[test]
    fn mistakes_are_explained() {
        let error = |text| words(text).unwrap_err();
        assert_eq!(error("cc 0 1 2"), "channel must be from 1 to 16, not 0");
        assert_eq!(error("cc 1 1 128"), "value must be from 0 to 127, not 128");
        assert_eq!(
            error("note 1 60 0"),
            "velocity must be from 1 to 127, not 0"
        );
        for text in ["", "cc 1 1", "cc 1 1 x", "sysex 1"] {
            assert!(error(text).starts_with("wrong message `"), "{text}");
        }
    }

    #[test]
    fn a_port_is_found_by_a_part_of_its_name() {
        let mut fake = FakeBackend::default();
        fake.plug_output("1", "USB MIDI:USB MIDI MIDI 1");
        fake.plug_serial("ttyAMA0");
        let mut name = |to| open(&mut fake, to).map(|(name, _)| name);
        assert_eq!(name("usb midi"), Ok("USB MIDI:USB MIDI MIDI 1".into()));
        assert_eq!(name("ttyAMA0"), Ok("ttyAMA0".into()));
        assert!(
            name("ttyS0")
                .unwrap_err()
                .starts_with("/dev/ttyS0 does not")
        );
        assert!(name("piano").unwrap_err().starts_with("no port matches"));
    }
}
