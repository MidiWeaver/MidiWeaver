//! MIDI messages as they travel along a flow.

use std::fmt;

/// Channels are 1 to 16, data values 0 to 127.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    NoteOn {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    NoteOff {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    PolyPressure {
        channel: u8,
        note: u8,
        value: u8,
    },
    ControlChange {
        channel: u8,
        number: u8,
        value: u8,
    },
    ProgramChange {
        channel: u8,
        number: u8,
    },
    ChannelPressure {
        channel: u8,
        value: u8,
    },
    /// -8192 to 8191, 0 at rest.
    PitchBend {
        channel: u8,
        value: i16,
    },
    /// A quarter frame of MIDI time code.
    TimeCode {
        data: u8,
    },
    /// Position in the song, in sixteenth notes: 0 to 16383.
    SongPosition {
        beats: u16,
    },
    SongSelect {
        song: u8,
    },
    TuneRequest,
    /// The whole message, including `F0` and `F7`.
    SysEx(Vec<u8>),
    RealTime(RealTime),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RealTime {
    Clock,
    Start,
    Continue,
    Stop,
    Reset,
}

impl Message {
    /// `None` for system messages.
    #[must_use]
    pub const fn channel(&self) -> Option<u8> {
        match self {
            Self::NoteOn { channel, .. }
            | Self::NoteOff { channel, .. }
            | Self::PolyPressure { channel, .. }
            | Self::ControlChange { channel, .. }
            | Self::ProgramChange { channel, .. }
            | Self::ChannelPressure { channel, .. }
            | Self::PitchBend { channel, .. } => Some(*channel),
            Self::TimeCode { .. }
            | Self::SongPosition { .. }
            | Self::SongSelect { .. }
            | Self::TuneRequest
            | Self::SysEx(_)
            | Self::RealTime(_) => None,
        }
    }

    pub(crate) const fn channel_mut(&mut self) -> Option<&mut u8> {
        match self {
            Self::NoteOn { channel, .. }
            | Self::NoteOff { channel, .. }
            | Self::PolyPressure { channel, .. }
            | Self::ControlChange { channel, .. }
            | Self::ProgramChange { channel, .. }
            | Self::ChannelPressure { channel, .. }
            | Self::PitchBend { channel, .. } => Some(channel),
            Self::TimeCode { .. }
            | Self::SongPosition { .. }
            | Self::SongSelect { .. }
            | Self::TuneRequest
            | Self::SysEx(_)
            | Self::RealTime(_) => None,
        }
    }
}

impl Message {
    /// Reads one complete message. `None` for Active Sensing, which is never
    /// forwarded, and for anything malformed.
    #[must_use]
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let (&status, data) = bytes.split_first()?;
        if status == 0xF0 {
            let (&end, body) = data.split_last()?;
            return (end == 0xF7 && body.iter().all(|b| *b < 0x80))
                .then(|| Self::SysEx(bytes.to_vec()));
        }
        if data.iter().any(|b| *b >= 0x80) {
            return None;
        }
        let channel = (status & 0x0F) + 1;
        Some(match (status & 0xF0, data) {
            (0x80, &[note, velocity]) => Self::NoteOff {
                channel,
                note,
                velocity,
            },
            (0x90, &[note, velocity]) => Self::NoteOn {
                channel,
                note,
                velocity,
            },
            (0xA0, &[note, value]) => Self::PolyPressure {
                channel,
                note,
                value,
            },
            (0xB0, &[number, value]) => Self::ControlChange {
                channel,
                number,
                value,
            },
            (0xC0, &[number]) => Self::ProgramChange { channel, number },
            (0xD0, &[value]) => Self::ChannelPressure { channel, value },
            (0xE0, &[low, high]) => Self::PitchBend {
                channel,
                value: i16::from(high) * 128 + i16::from(low) - 8192,
            },
            (0xF0, _) => match (status, data) {
                (0xF1, &[data]) => Self::TimeCode { data },
                (0xF2, &[low, high]) => Self::SongPosition {
                    beats: u16::from(high) * 128 + u16::from(low),
                },
                (0xF3, &[song]) => Self::SongSelect { song },
                (0xF6, &[]) => Self::TuneRequest,
                (0xF8, &[]) => Self::RealTime(RealTime::Clock),
                (0xFA, &[]) => Self::RealTime(RealTime::Start),
                (0xFB, &[]) => Self::RealTime(RealTime::Continue),
                (0xFC, &[]) => Self::RealTime(RealTime::Stop),
                (0xFF, &[]) => Self::RealTime(RealTime::Reset),
                _ => return None,
            },
            _ => return None,
        })
    }

    /// Replaces the content of `bytes` with the message.
    pub fn write(&self, bytes: &mut Vec<u8>) {
        bytes.clear();
        let status = |kind: u8, channel: u8| kind | (channel.wrapping_sub(1) & 0x0F);
        // Both halves of a 14-bit value, low first.
        let split = |value: u16| [(value & 0x7F) as u8, ((value >> 7) & 0x7F) as u8];
        match *self {
            Self::NoteOff {
                channel,
                note,
                velocity,
            } => bytes.extend([status(0x80, channel), note, velocity]),
            Self::NoteOn {
                channel,
                note,
                velocity,
            } => bytes.extend([status(0x90, channel), note, velocity]),
            Self::PolyPressure {
                channel,
                note,
                value,
            } => bytes.extend([status(0xA0, channel), note, value]),
            Self::ControlChange {
                channel,
                number,
                value,
            } => bytes.extend([status(0xB0, channel), number, value]),
            Self::ProgramChange { channel, number } => {
                bytes.extend([status(0xC0, channel), number]);
            }
            Self::ChannelPressure { channel, value } => {
                bytes.extend([status(0xD0, channel), value]);
            }
            Self::PitchBend { channel, value } => {
                bytes.push(status(0xE0, channel));
                bytes.extend(split(value.saturating_add(8192).clamp(0, 16383) as u16));
            }
            Self::TimeCode { data } => bytes.extend([0xF1, data]),
            Self::SongPosition { beats } => {
                bytes.push(0xF2);
                bytes.extend(split(beats));
            }
            Self::SongSelect { song } => bytes.extend([0xF3, song]),
            Self::TuneRequest => bytes.push(0xF6),
            Self::SysEx(ref message) => bytes.extend_from_slice(message),
            Self::RealTime(message) => bytes.push(match message {
                RealTime::Clock => 0xF8,
                RealTime::Start => 0xFA,
                RealTime::Continue => 0xFB,
                RealTime::Stop => 0xFC,
                RealTime::Reset => 0xFF,
            }),
        }
    }
}

/// For people. The channel comes last: `cc 16 = 90, channel 1`.
impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoteOn { note, velocity, .. } => {
                write!(f, "note {note} on, velocity {velocity}")?;
            }
            Self::NoteOff { note, velocity, .. } => {
                write!(f, "note {note} off, velocity {velocity}")?;
            }
            Self::PolyPressure { note, value, .. } => {
                write!(f, "pressure of note {note} = {value}")?;
            }
            Self::ControlChange { number, value, .. } => write!(f, "cc {number} = {value}")?,
            Self::ProgramChange { number, .. } => write!(f, "program {number}")?,
            Self::ChannelPressure { value, .. } => write!(f, "aftertouch = {value}")?,
            Self::PitchBend { value, .. } => write!(f, "pitchbend = {value}")?,
            Self::TimeCode { data } => write!(f, "time code {data}")?,
            Self::SongPosition { beats } => write!(f, "song position {beats}")?,
            Self::SongSelect { song } => write!(f, "song {song}")?,
            Self::TuneRequest => write!(f, "tune request")?,
            Self::SysEx(bytes) => sysex(bytes, f)?,
            Self::RealTime(message) => f.write_str(match message {
                RealTime::Clock => "clock",
                RealTime::Start => "start",
                RealTime::Continue => "continue",
                RealTime::Stop => "stop",
                RealTime::Reset => "reset",
            })?,
        }
        match self.channel() {
            Some(channel) => write!(f, ", channel {channel}"),
            None => Ok(()),
        }
    }
}

/// The first bytes are enough to recognise a message, which can be very long.
fn sysex(bytes: &[u8], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    const SHOWN: usize = 16;
    f.write_str("sysex")?;
    for byte in bytes.iter().take(SHOWN) {
        write!(f, " {byte:02X}")?;
    }
    if bytes.len() > SHOWN {
        write!(f, " ... ({} bytes)", bytes.len())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_round_trip() {
        let messages: &[&[u8]] = &[
            &[0x80, 60, 0],
            &[0x9F, 0, 127],
            &[0xA1, 60, 5],
            &[0xB2, 64, 127],
            &[0xC3, 12],
            &[0xD4, 90],
            &[0xE5, 0, 0],
            &[0xE5, 0, 64],
            &[0xE5, 127, 127],
            &[0xF0, 0x7E, 1, 0xF7],
            &[0xF1, 0x35],
            &[0xF2, 1, 2],
            &[0xF3, 4],
            &[0xF6],
            &[0xF8],
            &[0xFA],
            &[0xFB],
            &[0xFC],
            &[0xFF],
        ];
        let mut written = Vec::new();
        for bytes in messages {
            Message::parse(bytes).unwrap().write(&mut written);
            assert_eq!(written, *bytes);
        }
    }

    #[test]
    fn values_are_decoded() {
        assert_eq!(
            Message::parse(&[0xE0, 0, 0]),
            Some(Message::PitchBend {
                channel: 1,
                value: -8192
            })
        );
        assert_eq!(
            Message::parse(&[0xF2, 1, 2]),
            Some(Message::SongPosition { beats: 257 })
        );
    }

    #[test]
    fn active_sensing_and_malformed_bytes_are_ignored() {
        for bytes in [
            &[][..],
            &[0xFE],
            &[60, 1],
            &[0x90, 60],
            &[0x90, 60, 1, 2],
            &[0x90, 0x80, 1],
            &[0xF0, 1],
            &[0xF0],
            &[0xF4],
            &[0xF7],
        ] {
            assert_eq!(Message::parse(bytes), None, "{bytes:?}");
        }
    }
    #[test]
    fn messages_are_shown_to_people() {
        let shown = |bytes: &[u8]| Message::parse(bytes).unwrap().to_string();
        assert_eq!(
            shown(&[0x99, 36, 101]),
            "note 36 on, velocity 101, channel 10"
        );
        assert_eq!(shown(&[0x89, 36, 0]), "note 36 off, velocity 0, channel 10");
        assert_eq!(shown(&[0xA0, 36, 5]), "pressure of note 36 = 5, channel 1");
        assert_eq!(shown(&[0xB0, 16, 90]), "cc 16 = 90, channel 1");
        assert_eq!(shown(&[0xC1, 4]), "program 4, channel 2");
        assert_eq!(shown(&[0xD0, 7]), "aftertouch = 7, channel 1");
        assert_eq!(shown(&[0xE0, 0, 0]), "pitchbend = -8192, channel 1");
        assert_eq!(shown(&[0xF8]), "clock");
        assert_eq!(shown(&[0xF0, 0x7E, 1, 0xF7]), "sysex F0 7E 01 F7");
        let long = [&[0xF0][..], &[0; 30], &[0xF7]].concat();
        assert!(shown(&long).ends_with(" 00 ... (32 bytes)"));
    }
}
