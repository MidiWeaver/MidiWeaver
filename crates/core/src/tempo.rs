//! The tempo, and the clock that is sent. It is either that of a device, whose
//! tempo is measured, or our own.

use std::collections::VecDeque;
use std::time::Duration;

use crate::config;
use crate::midi::{Message, RealTime};
use crate::router::PortId;

/// How many times a MIDI clock ticks in a beat, which is a quarter note.
const TICKS: u16 = 24;
/// Enough to begin with: an error of 1 ms on one of them changes the tempo by
/// less than 1 % at 120 bpm.
const FEWEST: usize = 6;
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
            playing: false,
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
            Message::RealTime(RealTime::Clock) => self.measure(now),
            Message::RealTime(RealTime::Start | RealTime::Continue) => self.playing = true,
            Message::RealTime(RealTime::Stop) => self.playing = false,
            _ => {}
        }
        true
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
        self.next = Some(next + self.beat / u32::from(TICKS));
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
        self.playing = !self.playing;
        if self.playing {
            RealTime::Start
        } else {
            RealTime::Stop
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
