//! MIDI messages as they travel along a route.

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
}
