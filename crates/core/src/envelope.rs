//! What an `envelope` node remembers: where its movement is.
//!
//! The movement is worked out from the time, not from the last value, so a late
//! wake-up changes nothing to what comes next. A phase keeps the length that it
//! had when it began.

use std::time::Duration;

use crate::config::Adsr;
use crate::keys::Keys;
use crate::motion::STEP;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// At 0.
    Rest,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Debug)]
pub(crate) struct Envelope {
    phase: Phase,
    /// When the phase began, how long it lasts and the level it began at.
    start: Duration,
    length: Duration,
    from: f64,
    /// The top of the attack, which depends on the velocity.
    peak: f64,
    /// When the next value comes, while it moves.
    pub next: Duration,
    /// The last value given.
    level: f64,
}

impl Envelope {
    pub const fn new() -> Self {
        Self {
            phase: Phase::Rest,
            start: Duration::ZERO,
            length: Duration::ZERO,
            from: 0.0,
            peak: 1.0,
            next: Duration::ZERO,
            level: 0.0,
        }
    }

    /// Goes back to 0 at once. Returns whether it was elsewhere.
    pub const fn stop(&mut self) -> bool {
        self.phase = Phase::Rest;
        self.length = Duration::ZERO;
        std::mem::replace(&mut self.level, 0.0) != 0.0
    }

    /// The last value given.
    pub const fn level(&self) -> f64 {
        self.level
    }

    /// When [`Self::advance`] must next be called.
    pub fn next(&self, settings: &Adsr, keys: &Keys) -> Option<Duration> {
        if keys.have_moved() {
            return Some(Duration::ZERO);
        }
        match self.phase {
            Phase::Rest => None,
            // Only a setting can move it.
            Phase::Sustain => {
                let moves = settings.one_shot || self.target(settings) != self.level;
                moves.then_some(Duration::ZERO)
            }
            _ => Some(self.next),
        }
    }

    /// Moves to `now`, when a beat lasts `beat`. Returns the value if it has
    /// changed.
    pub fn advance(
        &mut self,
        settings: &Adsr,
        keys: &mut Keys,
        beat: Duration,
        now: Duration,
    ) -> Option<f64> {
        let mut due = self.next <= now;
        self.follow(settings, beat, now);
        if let Some(strike) = keys.settle()
            && (strike.first || settings.retrigger)
        {
            let from = self.value(settings, now);
            let velocity = settings.velocity.clamp(0.0, 1.0);
            self.peak = 1.0 - velocity * (1.0 - strike.velocity);
            self.begin(Phase::Attack, (now, from), settings, beat);
            self.follow(settings, beat, now);
            due = true;
        }
        let ends = match self.phase {
            Phase::Attack | Phase::Decay => !settings.one_shot && !keys.is_held(),
            Phase::Sustain => settings.one_shot || !keys.is_held(),
            Phase::Rest | Phase::Release => false,
        };
        if ends {
            let from = self.value(settings, now);
            self.begin(Phase::Release, (now, from), settings, beat);
            self.follow(settings, beat, now);
            due = true;
        }
        // A key went up without any effect.
        if !due {
            return None;
        }
        let end = self.start.saturating_add(self.length);
        self.next = now.saturating_add(STEP).min(end);
        let level = self.value(settings, now);
        (std::mem::replace(&mut self.level, level) != level).then_some(level)
    }

    fn begin(
        &mut self,
        phase: Phase,
        (start, from): (Duration, f64),
        settings: &Adsr,
        beat: Duration,
    ) {
        self.phase = phase;
        self.start = start;
        self.from = from;
        self.length = match phase {
            Phase::Attack => settings.attack.at(beat),
            Phase::Decay => settings.decay.at(beat),
            Phase::Release => settings.release.at(beat),
            Phase::Rest | Phase::Sustain => Duration::ZERO,
        };
    }

    /// Goes through the phases that end by themselves until `now`. Each begins
    /// exactly when the last one ends.
    fn follow(&mut self, settings: &Adsr, beat: Duration, now: Duration) {
        loop {
            let end = self.start.saturating_add(self.length);
            let next = match self.phase {
                Phase::Rest | Phase::Sustain => return,
                _ if now < end => return,
                Phase::Attack => Phase::Decay,
                Phase::Decay if settings.one_shot => Phase::Release,
                Phase::Decay => Phase::Sustain,
                Phase::Release => Phase::Rest,
            };
            self.begin(next, (end, self.target(settings)), settings, beat);
        }
    }

    /// Where the phase goes. It follows the settings, without a jump.
    fn target(&self, settings: &Adsr) -> f64 {
        match self.phase {
            Phase::Attack => self.peak,
            Phase::Decay | Phase::Sustain => self.peak * settings.sustain.clamp(0.0, 1.0),
            Phase::Rest | Phase::Release => 0.0,
        }
    }

    fn value(&self, settings: &Adsr, now: Duration) -> f64 {
        let target = self.target(settings);
        if self.length.is_zero() {
            return target;
        }
        let progress = now.saturating_sub(self.start).div_duration_f64(self.length);
        self.from + (target - self.from) * progress.min(1.0)
    }
}
