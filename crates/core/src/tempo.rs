//! The tempo, and the clock that is sent. It is either that of a device, whose
//! tempo is measured, or our own.

use std::collections::VecDeque;
use std::time::Duration;

use crate::config;
use crate::midi::{Message, RealTime};
use crate::router::PortId;

/// How many times a MIDI clock ticks in a beat, which is a quarter note.
pub(crate) const TICKS: u16 = 24;
/// Enough to begin with: an error of 1 ms on one of them changes the tempo by
/// less than 1 % at 120 bpm.
const FEWEST: usize = 6;
/// How many ticks there are in the unit of Song Position, a sixteenth note.
const SONG_BEAT: u32 = 6;
/// The largest part of a tick, before the next one.
const ALMOST: f64 = 0.999;
/// A clock that ticks more slowly than this has stopped in between. It is twice
/// what the slowest tempo needs.
const PAUSE: Duration = Duration::from_millis(250);

#[derive(Debug)]
pub(crate) struct Tempo {
    /// The duration of a beat.
    pub beat: Duration,
    /// The device that gives the clock.
    source: Option<PortId>,
    /// The outputs that receive the clock.
    pub to: Vec<PortId>,
    /// When our own clock ticks next. `None` if there is none to send.
    next: Option<Duration>,
    /// Whether the last of Start and Stop was Start.
    playing: bool,
    /// The position of the next tick, counted from Start.
    position: u32,
    /// When the last tick came, since it plays.
    last: Option<Duration>,
    /// Whether there is a clock at all.
    exists: bool,
    /// Whether a control has set the tempo.
    set: bool,
    /// The time of the last ticks, over one beat at most.
    ticks: VecDeque<Duration>,
    /// The last tempo given by [`Self::take_change`], in beats per minute.
    reported: Option<f64>,
}

impl Tempo {
    pub fn new(clock: Option<&config::Clock>, source: Option<PortId>, to: Vec<PortId>) -> Self {
        let internal = source.is_none() && !to.is_empty();
        Self {
            // Nothing depends on it when there is no clock.
            beat: clock.map_or(config::Clock::LONGEST_BEAT, |clock| clock.beat),
            source,
            to,
            next: internal.then_some(Duration::ZERO),
            exists: clock.is_some(),
            playing: false,
            position: 0,
            last: None,
            set: false,
            ticks: VecDeque::with_capacity(usize::from(TICKS) + 1),
            reported: None,
        }
    }

    /// Follows what `input` says of the clock. Returns whether it is to be sent
    /// to the outputs of the clock.
    pub fn follow(&mut self, input: PortId, message: &Message, now: Duration) -> bool {
        if self.source != Some(input) {
            return false;
        }
        match message {
            Message::RealTime(RealTime::Clock) => {
                self.measure(now);
                self.count(now);
            }
            Message::RealTime(RealTime::Start) => self.start_at(0),
            Message::RealTime(RealTime::Continue) => self.start_at(self.position),
            Message::RealTime(RealTime::Stop) => _ = self.stop(),
            Message::SongPosition { beats } => {
                self.position = u32::from(*beats) * SONG_BEAT;
                self.last = None;
            }
            _ => {}
        }
        true
    }

    const fn start_at(&mut self, position: u32) {
        self.playing = true;
        self.position = position;
        self.last = None;
    }

    const fn count(&mut self, now: Duration) {
        if self.playing {
            self.position = self.position.wrapping_add(1);
            self.last = Some(now);
        }
    }

    /// How far the clock is from Start at `now`, in ticks. Before the first
    /// tick, the position of this one. `None` if the clock does not play.
    pub fn position(&self, now: Duration) -> Option<f64> {
        if !self.playing || (self.source.is_none() && self.next.is_none()) {
            return None;
        }
        let next = f64::from(self.position);
        Some(self.last.map_or(next, |last| {
            let since = now.saturating_sub(last).as_secs_f64();
            // Never ahead of a tick that is late.
            next - 1.0 + (since / self.tick_length().as_secs_f64()).min(ALMOST)
        }))
    }

    /// When the clock reaches a position. `None` until the tick that comes just
    /// before it.
    pub fn when(&self, position: f64) -> Option<Duration> {
        let last = self.last?;
        let since = position - (f64::from(self.position) - 1.0);
        if since >= 1.0 {
            return None;
        }
        Some(last + self.tick_length().mul_f64(since.max(0.0)))
    }

    fn tick_length(&self) -> Duration {
        self.beat / u32::from(TICKS)
    }

    fn measure(&mut self, now: Duration) {
        if let Some(last) = self.ticks.back() {
            let gap = now.saturating_sub(*last);
            // Much longer than the others: it has stopped, or another tempo
            // begins.
            if gap > PAUSE || self.interval().is_some_and(|usual| gap > usual * 3) {
                self.ticks.clear();
            }
        }
        if self.ticks.len() > usize::from(TICKS) {
            self.ticks.pop_front();
        }
        self.ticks.push_back(now);
        if let Some(interval) = self.interval() {
            self.beat = (interval * u32::from(TICKS))
                .clamp(config::Clock::SHORTEST_BEAT, config::Clock::LONGEST_BEAT);
        }
    }

    /// The device of `input` is unplugged. The tempo stays. Returns whether the
    /// outputs must stop.
    pub fn forget(&mut self, input: PortId) -> bool {
        if self.source != Some(input) {
            return false;
        }
        self.ticks.clear();
        self.stop()
    }

    /// Changes the tempo of our own clock, from its next tick.
    pub fn set(&mut self, beat: Duration) {
        self.beat = beat;
        self.set = true;
    }

    /// Goes on from where another clock is, which has the same source. Our own
    /// one ticks from `now` if the other did not.
    pub fn resume(&mut self, other: &mut Self, now: Duration) {
        if self.source.is_some() {
            // The tempo that was measured, or else that of the configuration.
            if other.interval().is_some() {
                self.beat = other.beat;
            }
            std::mem::swap(&mut self.ticks, &mut other.ticks);
        }
        if self.next.is_some() {
            self.next = other.next.or(Some(now));
        }
        self.playing = other.playing;
        self.position = other.position;
        self.last = other.last;
        self.reported = other.reported;
    }

    /// The device that gives the clock.
    pub const fn source(&self) -> Option<PortId> {
        self.source
    }

    pub const fn is_playing(&self) -> bool {
        self.playing
    }

    /// When our own clock ticks next.
    pub const fn next(&self) -> Option<Duration> {
        self.next
    }

    /// Whether our own clock ticks at `now`. The next tick is counted from the
    /// time planned for this one: being late once does not delay the others.
    pub fn tick(&mut self, now: Duration) -> bool {
        let Some(next) = self.next.filter(|next| *next <= now) else {
            return false;
        };
        self.next = Some(next + self.tick_length());
        self.count(next);
        true
    }

    /// After a long interruption, the clock goes on from `now`: sending all the
    /// missing ticks at once would be worse.
    pub fn catch_up(&mut self, now: Duration) {
        if let Some(next) = &mut self.next
            && now.saturating_sub(*next) > self.beat
        {
            *next = now;
        }
    }

    /// The button was pressed: what to send.
    pub const fn play(&mut self) -> RealTime {
        if self.stop() {
            RealTime::Stop
        } else {
            self.start_at(0);
            RealTime::Start
        }
    }

    /// Returns whether it was playing.
    pub const fn stop(&mut self) -> bool {
        std::mem::replace(&mut self.playing, false)
    }

    /// The engine stops: there is no other tick.
    pub const fn end(&mut self) -> bool {
        self.next = None;
        self.stop()
    }

    /// The tempo in beats per minute, when it is known with precision and has
    /// changed by 1 or more since the last time.
    pub fn take_change(&mut self) -> Option<f64> {
        if self.ticks.len() <= usize::from(TICKS) && !self.set {
            return None;
        }
        let tempo = 60.0 / self.beat.as_secs_f64();
        if self.reported.is_some_and(|last| (last - tempo).abs() < 1.0) {
            return None;
        }
        self.reported = Some(tempo);
        self.reported
    }

    /// The tempo in beats per minute, as far as it is known.
    pub fn now(&self) -> Option<f64> {
        self.exists.then(|| 60.0 / self.beat.as_secs_f64())
    }

    /// The average between two ticks. `None` if there are too few.
    fn interval(&self) -> Option<Duration> {
        let count = self.ticks.len().saturating_sub(1);
        if count < FEWEST {
            return None;
        }
        let (first, last) = (self.ticks.front()?, self.ticks.back()?);
        Some(last.saturating_sub(*first) / u32::try_from(count).ok()?)
    }
}
