//! Plays a patch alone, to see what goes through each of its flows. Nothing
//! reaches a device, and the engine that plays does not know of it.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::Serialize;

use crate::config::{Handle, Seen, Stage, Tap, Traffic, TrialReads, stage};
use crate::midi::Message;
use crate::node;
use crate::router::{PortId, Router};
use crate::value::Value;

/// What a point of a flow has received last.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shown {
    Unipolar(f64),
    Bipolar(f64),
    OnOff(bool),
    Selector(u8),
    /// In seconds.
    Duration(f64),
    Midi(Midi),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Midi {
    /// Those that sound, or have sounded since the last look.
    pub notes: Vec<u8>,
    /// The last one first.
    pub last: Vec<Said>,
}

/// A message that is not a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Said {
    /// As in a filter.
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub channel: u8,
    /// Of a CC, or of the note that is pressed.
    pub number: Option<u8>,
    /// For a program, its number.
    pub value: i16,
}

/// What a trial shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct View {
    /// For each flow, in the order of the file: what comes in, then what comes
    /// out of each node. `None` where nothing has come.
    pub flows: Vec<Vec<Option<Shown>>>,
    pub outputs: BTreeMap<String, Midi>,
}

/// A message to be heard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Played {
    /// Counted as for [`Trial::advance`].
    pub at: Duration,
    /// The one of the patch that gives it. `None` for a key that is played.
    pub output: Option<usize>,
    pub message: Message,
}

/// After a longer silence, such as that of a computer that slept, what is late
/// is left out.
const LATE: Duration = Duration::from_secs(1);

pub struct Trial {
    router: Router,
    handles: BTreeMap<String, Handle>,
    devices: Vec<PortId>,
    controls: PortId,
    /// By the name of the output in the patch.
    outputs: Vec<(String, PortId, Traffic)>,
    taps: Vec<Vec<Tap>>,
    beat: Duration,
    now: Duration,
    /// Only if it is to be heard.
    played: Option<Vec<Played>>,
}

impl Trial {
    /// `patch` is the text of a patch, and `tempo` that of a duration, such as
    /// `120bpm`. Everything is at rest.
    ///
    /// # Errors
    /// Returns what is wrong in the patch.
    pub fn new(patch: &str, tempo: &str) -> Result<Self, Vec<String>> {
        let Stage {
            config,
            handles,
            devices,
            controls,
            outputs,
            taps,
        } = stage(patch, tempo)?;
        let router = Router::new(&config);
        // The configuration has all of them.
        let input = |name: &str| router.input(name).ok_or_else(Vec::new);
        let output = |name: &str| router.output(name).ok_or_else(Vec::new);
        let devices: Result<_, _> = devices.iter().map(|name| input(name)).collect();
        let outputs = outputs.into_iter().map(|(own, name)| {
            let port = output(&name)?;
            Ok::<_, Vec<String>>((own, port, Traffic::default()))
        });
        let clock = config.setup.clock.as_ref();
        Ok(Self {
            handles: handles.into_iter().collect(),
            devices: devices?,
            controls: input(&controls)?,
            outputs: outputs.collect::<Result<_, _>>()?,
            beat: clock.map_or(Duration::from_millis(500), |clock| clock.beat),
            router,
            taps,
            now: Duration::ZERO,
            played: None,
        })
    }

    /// Plays what has to happen until `now`, counted from any fixed instant.
    pub fn advance(&mut self, now: Duration) {
        // One by one, to know when each message leaves.
        if self.played.is_some() && now.saturating_sub(self.now) < LATE {
            while let Some(next) = self.next().filter(|next| *next < now) {
                self.poll(next);
            }
        }
        self.poll(now);
    }

    fn poll(&mut self, now: Duration) {
        self.now = self.now.max(now);
        let mut kept = Kept {
            outputs: &mut self.outputs,
            played: &mut self.played,
            now: self.now,
        };
        self.router
            .poll(now, |port, message| kept.keep(port, message));
    }

    /// When something happens next by itself.
    #[must_use]
    pub fn next(&self) -> Option<Duration> {
        self.router.next_deadline()
    }

    /// From now on, [`Self::take_played`] gives the messages.
    pub fn record(&mut self) {
        self.played.get_or_insert_default();
    }

    /// The keys played and the messages of the outputs since the last call.
    pub fn take_played(&mut self) -> Vec<Played> {
        self.played.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// The name of [`Played::output`].
    #[must_use]
    pub fn output_name(&self, output: usize) -> &str {
        &self.outputs[output].0
    }

    /// Presses or releases a key of an input. Without `velocity`, releases it.
    pub fn play(&mut self, input: &str, note: u8, velocity: Option<u8>) {
        let Some(Handle::Keys(device)) = self.handles.get(input) else {
            return;
        };
        let (channel, note) = (1, note.min(127));
        let message = match velocity {
            Some(velocity) => Message::NoteOn {
                channel,
                note,
                velocity: velocity.clamp(1, 127),
            },
            None => Message::NoteOff {
                channel,
                note,
                velocity: 0,
            },
        };
        let device = self.devices[*device];
        if let Some(played) = &mut self.played {
            played.push(Played {
                at: self.now,
                output: None,
                message: message.clone(),
            });
        }
        self.handle(device, &message);
    }

    /// Moves an input that is a control, or a parameter named with a `$`: from 0
    /// to 1, from -1 to 1, or to a position.
    pub fn turn(&mut self, name: &str, value: f64) {
        let Some(Handle::Control { channel, cc, reads }) = self.handles.get(name) else {
            return;
        };
        let value = match reads {
            TrialReads::Unipolar => node::to_midi(value),
            TrialReads::Bipolar => node::bipolar_to_midi(value),
            TrialReads::OnOff => node::to_midi(value.round()),
            // The first value of the zone of this position.
            TrialReads::Selector { positions } => {
                let share = value.round() / f64::from(*positions);
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                {
                    (share * 128.0).ceil().clamp(0.0, 127.0) as u8
                }
            }
        };
        let message = Message::ControlChange {
            channel: *channel,
            number: *cc,
            value,
        };
        self.handle(self.controls, &message);
    }

    fn handle(&mut self, input: PortId, message: &Message) {
        let mut kept = Kept {
            outputs: &mut self.outputs,
            played: &mut self.played,
            now: self.now,
        };
        self.router
            .handle(input, message, |port, message| kept.keep(port, message));
    }

    /// What goes through now. The notes that were too short to be seen are only
    /// there once.
    pub fn view(&mut self) -> View {
        let shown = |tap: &Tap| {
            Some(match tap.lock().as_mut()? {
                Seen::Value(Value::Number(value)) => Shown::Unipolar(*value),
                Seen::Value(Value::Bipolar(value)) => Shown::Bipolar(*value),
                Seen::Value(Value::OnOff(on)) => Shown::OnOff(*on),
                Seen::Value(Value::Position(position)) => Shown::Selector(*position),
                Seen::Value(Value::Duration(time)) => {
                    Shown::Duration(time.at(self.beat).as_secs_f64())
                }
                Seen::Messages(traffic) => Shown::Midi(Midi::of(traffic)),
            })
        };
        let flows = self.taps.iter();
        let outputs = self.outputs.iter_mut();
        View {
            flows: flows.map(|taps| taps.iter().map(shown).collect()).collect(),
            outputs: outputs
                .map(|(name, _, traffic)| (name.clone(), Midi::of(traffic)))
                .collect(),
        }
    }
}

/// Where the messages of the outputs go.
struct Kept<'a> {
    outputs: &'a mut [(String, PortId, Traffic)],
    played: &'a mut Option<Vec<Played>>,
    now: Duration,
}

impl Kept<'_> {
    fn keep(&mut self, port: PortId, message: &Message) {
        let mut outputs = self.outputs.iter_mut().enumerate();
        let Some((place, (_, _, traffic))) = outputs.find(|(_, (_, output, _))| *output == port)
        else {
            return;
        };
        traffic.add(message);
        // The clock makes no sound.
        if let Some(played) = self.played
            && message.channel().is_some()
        {
            played.push(Played {
                at: self.now,
                output: Some(place),
                message: message.clone(),
            });
        }
    }
}

impl Midi {
    fn of(traffic: &mut Traffic) -> Self {
        let mut notes: Vec<u8> = traffic.take_notes().iter().map(|(_, note)| *note).collect();
        // The same on two channels.
        notes.sort_unstable();
        notes.dedup();
        Self {
            notes,
            last: traffic.last.iter().filter_map(Said::of).collect(),
        }
    }
}

impl Said {
    fn of(message: &Message) -> Option<Self> {
        let (kind, number, value) = match *message {
            Message::ControlChange { number, value, .. } => ("cc", Some(number), value.into()),
            Message::PolyPressure { note, value, .. } => ("aftertouch", Some(note), value.into()),
            Message::ChannelPressure { value, .. } => ("aftertouch", None, value.into()),
            Message::ProgramChange { number, .. } => ("program", None, number.into()),
            Message::PitchBend { value, .. } => ("pitchbend", None, value),
            _ => return None,
        };
        Some(Self {
            kind,
            channel: message.channel()?,
            number,
            value,
        })
    }
}
