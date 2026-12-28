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
}
