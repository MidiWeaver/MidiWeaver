//! What an `arpeggiator` node remembers: the keys that are down, the note that
//! sounds, and when the next one comes.
//!
//! While the clock plays, a step that is a note value falls on a multiple of its
//! length since Start. Otherwise, the steps are counted from the first key. With
//! swing, every second step comes later than its place. A rhythm leaves some of
//! them silent.

use std::ops::Range;
use std::time::Duration;

use crate::config::{Arpeggio, Order};
use crate::midi::Message;
use crate::notes::Source;
use crate::router::PortId;
use crate::tempo::{TICKS, Tempo};
use crate::value::Time;

/// How many notes an arpeggiator can hold.
const KEYS: usize = 128;
/// The longest sequence: every key in each of the 4 octaves.
pub(crate) const NOTES: usize = KEYS * 4;
/// Shares of a tick that are only errors of rounding.
const SAME: f64 = 1e-6;

/// A note that a key holds. A key has several after a `chord`.
#[derive(Debug)]
struct Key {
    source: Source,
    channel: u8,
    note: u8,
    velocity: u8,
    /// In which order the keys were pressed.
    press: u32,
    /// `false` when only `hold` keeps the note.
    down: bool,
    /// `false` when it was down before the scene changed: it plays nothing more,
    /// but its release belongs here.
    awake: bool,
}

/// A note of the sequence.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Note {
    channel: u8,
    note: u8,
    velocity: u8,
    octave: u8,
    press: u32,
}

impl Note {
    pub const fn message(self) -> Message {
        Message::NoteOn {
            channel: self.channel,
            note: self.note,
            velocity: self.velocity,
        }
    }

    fn is_same(self, other: Self) -> bool {
        (self.channel, self.note) == (other.channel, other.note)
    }

    /// Its place in the sequence.
    fn rank(self, order: Order) -> (u32, u32) {
        match order {
            Order::Played => (self.octave.into(), self.press),
            _ => (self.note.into(), self.channel.into()),
        }
    }
}

/// When the next step comes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Next {
    /// To be calculated: a first key was pressed.
    Soon,
    At(Step<Duration>),
    /// At a position of the clock, in ticks since Start.
    Tick(Step<f64>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Step<T> {
    /// Its place without swing.
    place: T,
    /// How much later it comes.
    late: T,
    /// How many steps come before it, since Start or the first key.
    number: u64,
}

/// Swing takes the steps by pairs.
const fn is_second(number: u64) -> bool {
    number % 2 == 1
}

impl Step<Duration> {
    fn new(place: Duration, number: u64, settings: &Arpeggio, tempo: &Tempo) -> Self {
        let length = settings.length(tempo.beat);
        Self {
            place,
            late: length.mul_f64(settings.lateness(is_second(number))),
            number,
        }
    }

    const fn now(place: Duration, number: u64) -> Self {
        Self {
            place,
            late: Duration::ZERO,
            number,
        }
    }

    /// The step that follows one whose place is `last`.
    fn after(last: (Duration, u64), settings: &Arpeggio, tempo: &Tempo) -> Self {
        let place = last.0.saturating_add(settings.length(tempo.beat));
        Self::new(place, last.1.wrapping_add(1), settings, tempo)
    }

    const fn due(self) -> Duration {
        self.place.saturating_add(self.late)
    }
}

impl Step<f64> {
    /// The step after `count` others, each of which lasts `length` ticks.
    fn new(count: f64, length: f64, settings: &Arpeggio) -> Self {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let number = count.round() as u64;
        Self {
            place: count * length,
            late: length * settings.lateness(is_second(number)),
            number,
        }
    }

    /// The first one from `now` on, if the steps follow the clock.
    fn first(settings: &Arpeggio, tempo: &Tempo, now: Duration) -> Option<Self> {
        let (length, position) = grid(settings.step, tempo, now)?;
        let count = ((position - SAME) / length).ceil();
        let next = Self::new(count, length, settings);
        // Swing may leave the one before still to come.
        let before = Self::new(count - 1.0, length, settings);
        let is_left = count > 0.0 && before.due() >= position - SAME;
        Some(if is_left { before } else { next })
    }

    fn due(self) -> f64 {
        self.place + self.late
    }
}

#[derive(Debug)]
pub(crate) struct Arpeggiator {
    /// The flow that gives the settings and that the notes go on along. Others
    /// may bring keys.
    pub flow: usize,
    /// The position of the node in this flow.
    pub node: usize,
    /// Stands for the input of its notes, which have no single key.
    pub port: PortId,
    keys: Vec<Key>,
    presses: u32,
    /// `None` when no key is down.
    next: Option<Next>,
    /// The place without swing and the number of the last step, since the first
    /// key.
    last_step: Option<(Duration, u64)>,
    /// What sounds, and until when.
    sounding: Option<(Source, Duration)>,
    /// The last note played, since the first key.
    last: Option<Note>,
    /// Which way `up_down` goes.
    rising: bool,
    random: u64,
    /// The keys that go up leave their notes.
    hold: bool,
}

impl Arpeggiator {
    /// Two arpeggiators with the same `seed` give the same random notes.
    pub fn new(flow: usize, node: usize, port: PortId, seed: usize) -> Self {
        Self {
            flow,
            node,
            port,
            keys: Vec::with_capacity(KEYS),
            presses: 0,
            next: None,
            last_step: None,
            sounding: None,
            last: None,
            rising: true,
            random: seed as u64,
            hold: false,
        }
    }

    /// A note on or off that reaches the node. The release of a key that is down
    /// goes through [`Self::release`].
    pub fn take(&mut self, source: Source, message: &Message) {
        let Message::NoteOn {
            channel,
            note,
            velocity,
        } = *message
        else {
            return;
        };
        // A new chord takes the place of the one that `hold` kept. The steps go on.
        if !self.keys.iter().any(|key| key.awake && key.down) {
            self.keys.retain(|key| !key.awake);
            self.restart();
        }
        let same = |key: &Key| (key.source, key.channel, key.note) == (source, channel, note);
        if let Some(key) = self.keys.iter_mut().find(|key| key.awake && same(key)) {
            key.velocity = velocity;
            key.down = true;
            return;
        }
        self.keys.retain(|key| !same(key));
        if self.keys.len() >= KEYS {
            return;
        }
        self.presses = self.presses.wrapping_add(1);
        self.keys.push(Key {
            source,
            channel,
            note,
            velocity,
            press: self.presses,
            down: true,
            awake: true,
        });
        self.next.get_or_insert(Next::Soon);
    }

    /// A key goes up. `false` if it holds nothing here.
    pub fn release(&mut self, source: Source) -> bool {
        let hold = self.hold;
        let mut kept = false;
        for key in &mut self.keys {
            if hold && key.awake && key.source == source {
                key.down = false;
                kept = true;
            }
        }
        self.remove(|key| key.source == source && !(hold && key.awake)) || kept
    }

    /// Follows the setting `hold`. Once it is off, only the keys that are down
    /// play.
    pub fn set_hold(&mut self, hold: bool) {
        if std::mem::replace(&mut self.hold, hold) && !hold {
            self.remove(|key| !key.down);
        }
    }

    /// The device of `input` is unplugged. Returns what must stop at once, if no
    /// key is left.
    pub fn forget(&mut self, input: PortId) -> bool {
        self.remove(|key| key.source.input == input) && self.next.is_none()
    }

    fn remove(&mut self, matches: impl Fn(&Key) -> bool) -> bool {
        let count = self.keys.len();
        self.keys.retain(|key| !matches(key));
        self.rest();
        self.keys.len() < count
    }

    /// The scene has changed: the keys that are down play nothing more.
    pub fn sleep(&mut self) {
        self.keys.retain(|key| key.down);
        for key in &mut self.keys {
            key.awake = false;
        }
        self.rest();
    }

    /// The next key starts a new arpeggio, unless others are down.
    fn rest(&mut self) {
        if !self.keys.iter().any(|key| key.awake) {
            self.next = None;
            self.last_step = None;
            self.restart();
        }
    }

    /// The next note is the first one of the sequence.
    const fn restart(&mut self) {
        self.last = None;
        self.rising = true;
    }

    /// Forgets the keys and the notes.
    pub fn clear(&mut self) {
        self.keys.clear();
        self.sounding = None;
        self.rest();
    }

    /// Whether a matching key is down.
    pub fn holds_key(&self, matches: impl Fn(Source) -> bool) -> bool {
        self.keys.iter().any(|key| matches(key.source))
    }

    /// The clock has started, stopped or moved.
    pub fn follow(&mut self, settings: &Arpeggio, tempo: &Tempo, now: Duration, started: bool) {
        if self.next.is_none() || matches!(settings.step, Time::Fixed(_)) {
            return;
        }
        if started {
            self.restart();
        }
        self.next = Some(match Step::first(settings, tempo, now) {
            Some(tick) => Next::Tick(tick),
            None => Next::At(match self.last_step {
                Some(last) => {
                    let next = Step::after(last, settings, tempo);
                    if next.due() < now {
                        Step::now(now, next.number)
                    } else {
                        next
                    }
                }
                None => Step::now(now, 0),
            }),
        });
    }

    /// When something happens next: the end of a note, or a step.
    pub fn next(&self, tempo: &Tempo) -> Option<Duration> {
        let end = self.sounding.map(|(_, end)| end);
        end.into_iter().chain(self.next_step(tempo)).min()
    }

    fn next_step(&self, tempo: &Tempo) -> Option<Duration> {
        match self.next? {
            Next::Soon => Some(Duration::ZERO),
            Next::At(step) => Some(step.due()),
            Next::Tick(step) => tempo.when(step.due()),
        }
    }

    /// The note that ends, if its time has come.
    pub fn end(&mut self, now: Duration) -> Option<(Source, Duration)> {
        self.sounding.take_if(|(_, end)| *end <= now)
    }

    /// Stops the note that sounds.
    pub const fn cut(&mut self) -> Option<(Source, Duration)> {
        self.sounding.take()
    }

    /// When the step that is due at `now` was to come, if there is one.
    pub fn due(&mut self, settings: &Arpeggio, tempo: &Tempo, now: Duration) -> Option<Duration> {
        if self.next == Some(Next::Soon) {
            let first = Step::first(settings, tempo, now);
            self.next = Some(first.map_or(Next::At(Step::now(now, 0)), Next::Tick));
        }
        self.next_step(tempo).filter(|time| *time <= now)
    }

    /// Plays the step that comes `at` this time, and plans the next one. Returns
    /// where its notes are in `notes`: nowhere if the rhythm leaves it silent.
    pub fn play(
        &mut self,
        settings: &Arpeggio,
        tempo: &Tempo,
        at: Duration,
        source: Source,
        notes: &mut Vec<Note>,
    ) -> Range<usize> {
        let ticks = |count: f64| tempo.beat.mul_f64(count.max(0.0) / f64::from(TICKS));
        let last = match self.next {
            Some(Next::At(step)) => (step.place, step.number),
            Some(Next::Tick(step)) => (at.saturating_sub(ticks(step.late)), step.number),
            _ => (at, 0),
        };
        let (next, length) = match grid(settings.step, tempo, at) {
            Some((length, position)) => {
                let (place, due) = match self.next {
                    Some(Next::Tick(step)) => (step.place, step.due()),
                    _ => (position, position),
                };
                let count = ((place + SAME) / length).floor() + 1.0;
                let next = Step::<f64>::new(count, length, settings);
                (Next::Tick(next), ticks(next.due() - due))
            }
            None => {
                let next = Step::after(last, settings, tempo);
                (Next::At(next), next.due().saturating_sub(at))
            }
        };
        self.next = Some(next);
        self.last_step = Some(last);
        if !settings.rhythm.plays(last.1) {
            return 0..0;
        }
        self.sounding = Some((source, at.saturating_add(settings.sound(length))));
        self.arrange(settings, notes);
        self.choose(settings.order, notes)
    }

    /// After a long interruption, the arpeggio goes on from `now`.
    pub fn catch_up(&mut self, now: Duration) {
        if let (Some(Next::At(next)), Some((last, _))) = (&mut self.next, self.last_step)
            && now.saturating_sub(next.due()) > next.place.saturating_sub(last)
        {
            *next = Step::now(now, next.number);
        }
    }

    /// Writes the whole sequence in `notes`.
    fn arrange(&self, settings: &Arpeggio, notes: &mut Vec<Note>) {
        notes.clear();
        // One bit for each channel: two keys may give the same note.
        let mut seen = [0_u16; 128];
        for octave in 0..settings.octaves {
            for key in self.keys.iter().filter(|key| key.awake) {
                let note = key.note + 12 * octave;
                let Some(channels) = seen.get_mut(usize::from(note)) else {
                    continue;
                };
                let bit = 1 << (key.channel - 1);
                if *channels & bit != 0 {
                    continue;
                }
                *channels |= bit;
                notes.push(Note {
                    channel: key.channel,
                    note,
                    velocity: key.velocity,
                    octave,
                    press: key.press,
                });
            }
        }
        notes.sort_unstable_by_key(|note| note.rank(settings.order));
    }

    /// The notes of a step, from the whole sequence.
    fn choose(&mut self, order: Order, notes: &[Note]) -> Range<usize> {
        let rank = |note: Note| note.rank(order);
        let highest = notes.len().saturating_sub(1);
        // Keys may have been pressed or released since the last note.
        let above = match self.last {
            Some(last) => notes.iter().position(|note| rank(*note) > rank(last)),
            None => Some(0),
        };
        let below = match self.last {
            Some(last) => notes.iter().rposition(|note| rank(*note) < rank(last)),
            None => Some(highest),
        };
        let chosen = match order {
            Order::Up | Order::Played => above.unwrap_or(0),
            Order::Down => below.unwrap_or(highest),
            Order::UpDown | Order::UpDownTwice => {
                let next = if self.rising { above } else { below };
                next.unwrap_or_else(|| {
                    self.rising = !self.rising;
                    let turn = if self.rising { above } else { below };
                    let end = if self.rising { 0 } else { highest };
                    turn.filter(|_| order == Order::UpDown).unwrap_or(end)
                })
            }
            Order::Random => {
                let is_new = |note: &Note| !self.last.is_some_and(|last| last.is_same(*note));
                let count = notes.iter().filter(|note| is_new(note)).count();
                let mut others = (0..notes.len()).filter(|i| is_new(&notes[*i]));
                let place = if count > 1 {
                    draw(&mut self.random) % count
                } else {
                    0
                };
                others.nth(place).unwrap_or(0)
            }
            Order::Chord => return 0..notes.len(),
        };
        self.last = notes.get(chosen).copied().or(self.last);
        chosen..(chosen + 1).min(notes.len())
    }
}

/// The length of a step and the position of `now`, in ticks since Start, if the
/// steps follow the clock.
fn grid(step: Time, tempo: &Tempo, now: Duration) -> Option<(f64, f64)> {
    let Time::Beats(beats) = step else {
        return None;
    };
    let ticks = beats * f64::from(TICKS);
    let whole = ticks.round();
    // Those of a triplet are whole too.
    let ticks = if (ticks - whole).abs() < SAME {
        whole
    } else {
        ticks
    };
    Some((ticks, tempo.position(now)?))
}

/// A linear congruential generator: the same events always give the same notes.
pub(crate) fn draw(state: &mut u64) -> usize {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    // The lowest bits repeat themselves quickly.
    (*state >> 40) as usize
}
