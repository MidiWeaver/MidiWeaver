//! What an `envelope` node remembers: the keys that are down, and where its
//! movement is.
//!
//! The movement is worked out from the time, not from the last value, so a late
//! wake-up changes nothing to what comes next. A phase keeps the length that it
//! had when it began.

use std::time::Duration;

use crate::config::Adsr;
use crate::midi::Message;
use crate::node::{self, Signal};
use crate::notes::Source;
use crate::router::PortId;

/// How many keys an envelope can hold.
const KEYS: usize = 128;
/// The time between two values while it moves.
const STEP: Duration = Duration::from_millis(5);

#[derive(Debug)]
struct Key {
    source: Source,
    /// `false` when it was down before the scene changed: only its release
    /// belongs here.
    awake: bool,
}

/// A key that has just gone down.
#[derive(Clone, Copy, Debug)]
struct Strike {
    velocity: f64,
    /// No other key was down.
    first: bool,
}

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
    /// The flow that gives the settings, with its last node. Others may bring
    /// keys.
    pub flow: usize,
    /// The flow that reads the value.
    pub reader: usize,
    /// Stands for the input of this flow.
    pub port: PortId,
    keys: Vec<Key>,
    strike: Option<Strike>,
    /// A key went up since the last value.
    released: bool,
    phase: Phase,
    /// When the phase began, how long it lasts and the level it began at.
    start: Duration,
    length: Duration,
    from: f64,
    /// The top of the attack, which depends on the velocity.
    peak: f64,
    /// When the next value comes, while it moves.
    next: Duration,
    /// The last value given.
    level: f64,
}

impl Envelope {
    pub fn new(flow: usize, port: PortId) -> Self {
        Self {
            flow,
            reader: flow,
            port,
            keys: Vec::with_capacity(KEYS),
            strike: None,
            released: false,
            phase: Phase::Rest,
            start: Duration::ZERO,
            length: Duration::ZERO,
            from: 0.0,
            peak: 1.0,
            next: Duration::ZERO,
            level: 0.0,
        }
    }

    /// What reaches the node: a note on or a button that is on goes down. The
    /// releases go through [`Self::release`].
    pub fn take(&mut self, source: Source, signal: &Signal<'_>) {
        let velocity = match signal {
            Signal::OnOff(true) => 1.0,
            Signal::Midi(message) => match **message {
                Message::NoteOn { velocity, .. } => node::from_midi(velocity),
                _ => return,
            },
            _ => return,
        };
        let first = !self.is_held() || self.strike.is_some_and(|strike| strike.first);
        self.strike = Some(Strike { velocity, first });
        self.keys.retain(|key| key.source != source);
        if self.keys.len() < KEYS {
            self.keys.push(Key {
                source,
                awake: true,
            });
        }
    }

    /// A key goes up. `false` if it is not down here.
    pub fn release(&mut self, source: Source) -> bool {
        let found = self.remove(|key| key.source == source);
        self.released |= found;
        found
    }

    /// The device of `input` is unplugged. Returns whether its keys were the
    /// last ones: the envelope must then stop.
    pub fn forget(&mut self, input: PortId) -> bool {
        let was_held = self.is_held();
        self.remove(|key| key.source.input == input);
        was_held && !self.is_held()
    }

    fn remove(&mut self, matches: impl Fn(&Key) -> bool) -> bool {
        let count = self.keys.len();
        self.keys.retain(|key| !matches(key));
        self.keys.len() < count
    }

    fn is_held(&self) -> bool {
        self.keys.iter().any(|key| key.awake)
    }

    /// Whether a matching key is down.
    pub fn holds_key(&self, matches: impl Fn(Source) -> bool) -> bool {
        self.keys.iter().any(|key| matches(key.source))
    }

    /// The scene has changed: the keys that are down do nothing more.
    pub fn sleep(&mut self) {
        for key in &mut self.keys {
            key.awake = false;
        }
    }

    /// Forgets the keys.
    pub fn clear(&mut self) {
        self.keys.clear();
    }

    /// Goes back to 0 at once. Returns whether it was elsewhere.
    pub fn stop(&mut self) -> bool {
        self.strike = None;
        self.released = false;
        self.phase = Phase::Rest;
        self.length = Duration::ZERO;
        std::mem::replace(&mut self.level, 0.0) != 0.0
    }

    /// Whether a key has gone down since the last call of [`Self::advance`].
    pub const fn is_struck(&self) -> bool {
        self.strike.is_some()
    }

    /// The last value given.
    pub const fn level(&self) -> f64 {
        self.level
    }

    /// Whether [`Self::advance`] must be called at `now`.
    pub fn is_due(&self, settings: &Adsr, now: Duration) -> bool {
        self.next(settings).is_some_and(|next| next <= now)
    }

    /// When [`Self::advance`] must next be called.
    pub fn next(&self, settings: &Adsr) -> Option<Duration> {
        if self.strike.is_some() || self.released {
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

    /// After a long interruption, only the present value counts.
    pub fn catch_up(&mut self, now: Duration) {
        if self.next.saturating_add(STEP) < now {
            self.next = now;
        }
    }

    /// Moves to `now`, when a beat lasts `beat`. Returns the value if it has
    /// changed.
    pub fn advance(&mut self, settings: &Adsr, beat: Duration, now: Duration) -> Option<f64> {
        let mut due = self.next <= now;
        self.follow(settings, beat, now);
        self.released = false;
        if let Some(strike) = self.strike.take()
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
            Phase::Attack | Phase::Decay => !settings.one_shot && !self.is_held(),
            Phase::Sustain => settings.one_shot || !self.is_held(),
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
