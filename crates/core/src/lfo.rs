//! What an `lfo` node remembers: how far it is in its cycles.
//!
//! While the clock plays, cycles whose length is a note value are counted from
//! Start. Otherwise, they are counted from the moment when it began, and go on
//! from where they are when their length changes. Keys always begin a new one.

use std::f64::consts::TAU;
use std::time::Duration;

use crate::arpeggiator::draw;
use crate::config::{Oscillation, Shape};
use crate::keys::Keys;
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
    /// Whether keys start it. Otherwise, it runs as long as its scene is active.
    by_keys: bool,
    running: bool,
    /// How many cycles have gone by since it began.
    cycles: f64,
    /// How many there were before: each key has its own random values.
    before: f64,
    /// When `cycles` was counted. `None` before the first value.
    last: Option<Duration>,
    /// The keys are up: the place where it stops, which is the end of a cycle.
    end: Option<f64>,
    /// When the next value comes.
    pub next: Duration,
    /// The last value given.
    level: f64,
}

impl Lfo {
    /// `active` says whether its scene is.
    pub const fn new(settings: &Oscillation, active: bool) -> Self {
        Self {
            seed: settings.id as u64,
            by_keys: settings.by_keys,
            running: active && !settings.by_keys,
            cycles: 0.0,
            before: 0.0,
            last: None,
            end: None,
            next: Duration::ZERO,
            level: 0.0,
        }
    }

    /// Its scene begins.
    pub const fn wake(&mut self) {
        self.running = !self.by_keys;
    }

    /// Its scene ends.
    pub const fn sleep(&mut self) {
        self.running = false;
    }

    /// Goes to 0. Without keys, it begins again. Returns whether it was
    /// elsewhere.
    pub const fn stop(&mut self) -> bool {
        self.running &= !self.by_keys;
        self.last = None;
        self.next = Duration::ZERO;
        std::mem::replace(&mut self.level, 0.0) != 0.0
    }

    /// The last value given.
    pub const fn level(&self) -> f64 {
        self.level
    }

    pub fn next(&self, keys: &Keys) -> Option<Duration> {
        if keys.have_moved() {
            Some(Duration::ZERO)
        } else {
            self.running.then_some(self.next)
        }
    }

    /// Moves to `now`. Returns the value if it is the first one or has changed.
    pub fn advance(
        &mut self,
        settings: &Oscillation,
        keys: &mut Keys,
        tempo: &Tempo,
        now: Duration,
    ) -> Option<f64> {
        let mut due = self.running && self.next <= now;
        if let Some(strike) = keys.settle()
            && (strike.first || settings.retrigger)
        {
            // The cycle in progress may already use the value of the next one.
            self.before += self.cycles.floor() + 2.0;
            self.last = None;
            self.running = true;
            self.end = None;
            due = true;
        }
        let ends = self.running && self.by_keys && self.end.is_none() && !keys.is_held();
        // Another key has gone up, without any effect.
        if !due && !ends {
            return None;
        }

        let period = settings.period.at(tempo.beat).max(Oscillation::SHORTEST);
        self.cycles = match (settings.period, tempo.position(now)) {
            (Time::Beats(beats), Some(ticks)) if !self.by_keys => {
                ticks / (beats * f64::from(TICKS))
            }
            _ => match self.last {
                Some(last) => self.cycles + now.saturating_sub(last).div_duration_f64(period),
                None => 0.0,
            },
        };
        let is_first = self.last.replace(now).is_none();
        let place = self.cycles + settings.phase + SAME;
        if ends {
            // A key that goes up just when a cycle ends does not play another.
            let is_over = place.fract() <= 2.0 * SAME && self.cycles > SAME;
            self.end = Some(place.floor() + if is_over { 0.0 } else { 1.0 });
        }
        let left = match self.end {
            Some(end) if place >= end => {
                self.running = false;
                0.0
            }
            Some(end) => end - place + SAME,
            None => 1.0,
        };
        // Its corners must not fall between two values.
        let left = period.mul_f64(left.min(settings.next_corner(place)));
        self.next = now.saturating_add(left.min(STEP));
        let level = if self.running {
            settings.depth.clamp(0.0, 1.0) * settings.value(place + self.before, self.seed)
        } else {
            0.0
        };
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
