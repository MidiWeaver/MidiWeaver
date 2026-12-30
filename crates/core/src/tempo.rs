//! The tempo, fixed or measured from a MIDI clock.

use std::collections::VecDeque;
use std::time::Duration;

use crate::config;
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
    /// The time of the last ticks, over one beat at most.
    ticks: VecDeque<Duration>,
    /// The last tempo given by [`Self::take_change`], in beats per minute.
    reported: Option<f64>,
}

impl Tempo {
    pub fn new(clock: Option<&config::Clock>, source: Option<PortId>) -> Self {
        Self {
            // Nothing depends on it when there is no clock.
            beat: clock.map_or(config::Clock::LONGEST_BEAT, |clock| clock.beat),
            source,
            ticks: VecDeque::with_capacity(usize::from(TICKS) + 1),
            reported: None,
        }
    }

    /// A tick of the clock of `input`, which counts only if it is the one to
    /// follow.
    pub fn tick(&mut self, input: PortId, now: Duration) {
        if self.source != Some(input) {
            return;
        }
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

    /// The device of `input` is unplugged. The tempo stays.
    pub fn forget(&mut self, input: PortId) {
        if self.source == Some(input) {
            self.ticks.clear();
        }
    }

    /// The tempo in beats per minute, when it is known with precision and has
    /// changed by 1 or more since the last time.
    pub fn take_change(&mut self) -> Option<f64> {
        if self.ticks.len() <= usize::from(TICKS) {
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
