//! Cuts the bytes of a MIDI cable into messages.

/// A longer SysEx message is left out. Sending this much takes 5 minutes.
const LONGEST: usize = 1 << 20;

const SYSEX: u8 = 0xF0;
const END: u8 = 0xF7;

/// The message being received.
#[derive(Debug, Default)]
pub struct Stream {
    /// Empty between two messages, and after something that is not understood.
    message: Vec<u8>,
    /// The status that the next message may leave out, as only those with a
    /// channel can.
    running: Option<u8>,
}

impl Stream {
    /// Calls `receive` with the message that this byte completes, if any.
    pub fn push(&mut self, byte: u8, mut receive: impl FnMut(&[u8])) {
        match byte {
            // The clock, which may come in the middle of another message.
            0xF8.. => receive(&[byte]),
            END => {
                if self.message.first() == Some(&SYSEX) {
                    self.message.push(END);
                    receive(&self.message);
                }
                self.message.clear();
                self.running = None;
            }
            0x80.. => {
                // Whatever was not complete is lost.
                self.message.clear();
                self.message.push(byte);
                self.running = (byte < SYSEX).then_some(byte);
                self.complete(receive);
            }
            _ => {
                if self.message.is_empty() {
                    let Some(status) = self.running else {
                        return;
                    };
                    self.message.push(status);
                }
                if self.message.len() >= LONGEST {
                    self.message.clear();
                    return;
                }
                self.message.push(byte);
                self.complete(receive);
            }
        }
    }

    fn complete(&mut self, mut receive: impl FnMut(&[u8])) {
        let length = match self.message[0] {
            0x80..=0xBF | 0xE0..=0xEF | 0xF2 => 3,
            0xC0..=0xDF | 0xF1 | 0xF3 => 2,
            0xF6 => 1,
            // It ends with its own byte.
            SYSEX => return,
            // Not defined by the specification.
            _ => 0,
        };
        if self.message.len() >= length {
            if length > 0 {
                receive(&self.message);
            }
            self.message.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use midiweaver_core::midi::Message;
    use proptest::prelude::*;

    use super::*;

    fn cut(bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut stream = Stream::default();
        let mut messages = Vec::new();
        for byte in bytes {
            stream.push(*byte, |message| messages.push(message.to_vec()));
        }
        messages
    }

    #[test]
    fn each_message_has_its_length() {
        let messages: [&[u8]; 9] = [
            &[0x90, 60, 100],
            &[0xC0, 5],
            &[0xD1, 9],
            &[0xE0, 0, 64],
            &[0xF0, 1, 2, 3, 0xF7],
            &[0xF1, 3],
            &[0xF2, 1, 2],
            &[0xF3, 1],
            &[0xF6],
        ];
        assert_eq!(cut(&messages.concat()), messages);
    }

    #[test]
    fn a_status_can_be_left_out() {
        assert_eq!(
            cut(&[0x90, 60, 100, 64, 100, 60, 0]),
            [[0x90, 60, 100], [0x90, 64, 100], [0x90, 60, 0]]
        );
        assert_eq!(cut(&[0xC2, 5, 6]), [[0xC2, 5], [0xC2, 6]]);
        // Not after a message without a channel.
        assert_eq!(cut(&[0x90, 60, 100, 0xF6, 60, 100]).len(), 2);
        assert_eq!(cut(&[0x90, 60, 100, 0xF0, 1, 0xF7, 60, 100]).len(), 2);
    }

    #[test]
    fn a_clock_can_come_anywhere() {
        assert_eq!(
            cut(&[0x90, 0xF8, 60, 0xFE, 100, 64, 0xF8, 100]),
            [
                vec![0xF8],
                vec![0xFE],
                vec![0x90, 60, 100],
                vec![0xF8],
                vec![0x90, 64, 100]
            ]
        );
        assert_eq!(
            cut(&[0xF0, 1, 0xF8, 2, 0xF7]),
            [vec![0xF8], vec![0xF0, 1, 2, 0xF7]]
        );
    }

    #[test]
    fn what_is_not_complete_is_left_out() {
        // The end of a message that began before.
        assert_eq!(cut(&[100, 0xF7, 0x90, 60, 100]), [[0x90, 60, 100]]);
        assert_eq!(cut(&[0x90, 60, 0x80, 60, 0]), [[0x80, 60, 0]]);
        assert_eq!(cut(&[0xF0, 1, 2, 0x80, 60, 0]), [[0x80, 60, 0]]);
        assert_eq!(cut(&[0xF4, 1, 2, 0xF5, 0x80, 60, 0]), [[0x80, 60, 0]]);
    }

    #[test]
    fn an_endless_sysex_does_not_fill_the_memory() {
        let mut stream = Stream::default();
        stream.push(SYSEX, |_| panic!("not complete"));
        for _ in 0..LONGEST * 2 {
            stream.push(1, |_| panic!("not complete"));
        }
        assert!(stream.message.capacity() <= LONGEST * 2);
        stream.push(END, |_| panic!("too long"));
        let mut received = 0;
        for byte in [0x90, 60, 100] {
            stream.push(byte, |_| received += 1);
        }
        assert_eq!(received, 1);
    }

    proptest! {
        /// Noise gives nothing that is malformed, and does not last.
        #[test]
        fn noise_is_harmless(noise in prop::collection::vec(any::<u8>(), 0..300)) {
            let mut stream = Stream::default();
            for byte in noise {
                stream.push(byte, |message| {
                    let known = Message::parse(message).is_some();
                    assert!(known || matches!(message, [0xF9 | 0xFD | 0xFE]), "{message:?}");
                });
            }
            let mut last = Vec::new();
            for byte in [0x90, 60, 100] {
                stream.push(byte, |message| last = message.to_vec());
            }
            prop_assert_eq!(last, [0x90, 60, 100]);
        }
    }
}
