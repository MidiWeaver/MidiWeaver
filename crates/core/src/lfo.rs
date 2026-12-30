//! What an `lfo` node remembers: how far it is in its cycles.
//!
//! While the clock plays, cycles whose length is a note value are counted from
//! Start. Otherwise, they are counted from the moment when it began, and go on
//! from where they are when their length changes.

use std::f64::consts::TAU;
use std::time::Duration;

use crate::arpeggiator::draw;
use crate::config::{Oscillation, Shape};
use crate::motion::STEP;
use crate::tempo::{TICKS, Tempo};
use crate::value::Time;

/// Shares of a cycle that are only errors of rounding: times are whole
/// nanoseconds.
const SAME: f64 = 1e-7;

#[derive(Debug)]
pub(crate) struct Lfo {
    /// Makes its random values different from those of the others.
    seed: u64,
    /// Whether its scene is active.
    awake: bool,
    /// How many cycles have gone by.
    cycles: f64,
    /// When this was. `None` before the first value.
    last: Option<Duration>,
    /// When the next value comes.
    pub next: Duration,
    /// The last value given.
    level: f64,
}

impl Lfo {
    /// Two with the same `seed` give the same random values.
    pub const fn new(seed: usize, awake: bool) -> Self {
        Self {
            seed: seed as u64,
            awake,
            cycles: 0.0,
            last: None,
            next: Duration::ZERO,
            level: 0.0,
        }
    }

    pub const fn set_awake(&mut self, awake: bool) {
        self.awake = awake;
    }

    /// Goes to 0, and begins again. Returns whether it was elsewhere.
    pub fn stop(&mut self) -> bool {
        self.last = None;
        self.next = Duration::ZERO;
        std::mem::replace(&mut self.level, 0.0) != 0.0
    }

    pub fn next(&self) -> Option<Duration> {
        self.awake.then_some(self.next)
    }

    /// Moves to `now`. Returns the value if it is the first one or has changed.
    pub fn advance(&mut self, settings: &Oscillation, tempo: &Tempo, now: Duration) -> Option<f64> {
        let period = settings.period.at(tempo.beat).max(Oscillation::SHORTEST);
        self.cycles = match (settings.period, tempo.position(now)) {
            (Time::Beats(beats), Some(ticks)) => ticks / (beats * f64::from(TICKS)),
            _ => match self.last {
                Some(last) => self.cycles + now.saturating_sub(last).div_duration_f64(period),
                None => 0.0,
            },
        };
        let is_first = self.last.replace(now).is_none();
        let place = self.cycles + settings.phase + SAME;
        // Its corners must not fall between two values.
        let left = period.mul_f64(settings.next_corner(place));
        self.next = now.saturating_add(left.min(STEP));
        let level = settings.depth.clamp(0.0, 1.0) * settings.value(place, self.seed);
        let changed = std::mem::replace(&mut self.level, level) != level;
        (is_first || changed).then_some(level)
    }
}

impl Oscillation {
    /// What `to_duration` or a tempo gives may be shorter.
    pub(crate) const SHORTEST: Duration = Duration::from_millis(20);

    /// Where the highest point is, as a part of the cycle.
    fn top(&self) -> f64 {
        match self.shape {
            Shape::Sine | Shape::Triangle | Shape::Square => self.symmetry.clamp(0.0, 1.0),
            Shape::Saw | Shape::Random | Shape::Drift => 1.0,
        }
    }

    /// How much later than a unipolar one a bipolar cycle begins: at its centre
    /// instead of its lowest point.
    fn shift(&self) -> f64 {
        match self.shape {
            Shape::Sine | Shape::Triangle | Shape::Saw if self.bipolar => self.top() / 2.0,
            _ => 0.0,
        }
    }

    /// How far the next end of a line is after `place`, in cycles.
    fn next_corner(&self, place: f64) -> f64 {
        let place = (place + self.shift()).rem_euclid(1.0);
        let top = self.top();
        // Without what was added to the place.
        (if place < top { top } else { 1.0 }) - place + SAME
    }

    /// 0 to 1, or -1 to 1 if it is bipolar.
    fn value(&self, place: f64, seed: u64) -> f64 {
        let place = place + self.shift();
        let (cycle, place) = (place.floor(), place.rem_euclid(1.0));
        let top = self.top();
        // Straight lines: up to the top, then down.
        let line = if place < top {
            place / top
        } else {
            (1.0 - place) / (1.0 - top)
        };
        let round = |line: f64| (1.0 - (line * TAU / 2.0).cos()) / 2.0;
        let value = match self.shape {
            Shape::Sine => round(line),
            Shape::Triangle | Shape::Saw => line,
            Shape::Square if place < top => 1.0,
            Shape::Square => 0.0,
            Shape::Random => random(seed, cycle),
            Shape::Drift => {
                let (from, to) = (random(seed, cycle), random(seed, cycle + 1.0));
                from + (to - from) * round(place)
            }
        };
        if self.bipolar {
            value * 2.0 - 1.0
        } else {
            value
        }
    }
}

/// A number from 0 to 1 for each cycle, always the same.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn random(seed: u64, cycle: f64) -> f64 {
    let mut bits = seed << 32 ^ cycle.max(0.0) as u64;
    // Enough to spread the difference between two cycles over all the bits.
    for _ in 0..3 {
        bits ^= bits >> 29;
        draw(&mut bits);
    }
    f64::from((bits >> 32) as u32) / f64::from(u32::MAX)
}
