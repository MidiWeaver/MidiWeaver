//! What a `smooth` node remembers: where its value is on the way to the last one
//! received.
//!
//! The way is worked out from the time, as for an envelope. It keeps the length
//! that it had when it began.

use std::time::Duration;

use crate::motion::STEP;
use crate::router::PortId;

#[derive(Debug)]
pub(crate) struct Smooth {
    /// The last value received, if nothing has followed from it yet.
    wanted: Option<f64>,
    /// The input that gave it.
    input: Option<PortId>,
    /// Both ends of the way.
    from: f64,
    to: f64,
    /// When it began, and how long it lasts.
    start: Duration,
    length: Duration,
    moving: bool,
    /// When the next value comes, while it moves.
    pub next: Duration,
    /// The last value given. `None` before the first one, which has nothing to
    /// start from.
    level: Option<f64>,
}

impl Smooth {
    pub const fn new() -> Self {
        Self {
            wanted: None,
            input: None,
            from: 0.0,
            to: 0.0,
            start: Duration::ZERO,
            length: Duration::ZERO,
            moving: false,
            next: Duration::ZERO,
            level: None,
        }
    }

    pub const fn take(&mut self, input: PortId, value: f64) {
        self.wanted = Some(value);
        self.input = Some(input);
    }

    /// Whether the last value came from there.
    pub fn comes_from(&self, input: PortId) -> bool {
        self.input == Some(input)
    }

    /// Stays where it is, and forgets where this is. Returns whether it had given
    /// something.
    pub const fn stop(&mut self) -> bool {
        self.wanted = None;
        self.input = None;
        self.moving = false;
        self.level.take().is_some()
    }

    /// When [`Self::advance`] must next be called.
    pub const fn next(&self) -> Option<Duration> {
        if self.wanted.is_some() {
            Some(Duration::ZERO)
        } else if self.moving {
            Some(self.next)
        } else {
            None
        }
    }

    /// Moves to `now`. A way that begins lasts `length`. Returns the value if it
    /// has changed.
    pub fn advance(&mut self, length: Duration, now: Duration) -> Option<f64> {
        let wanted = self.wanted.take();
        // The same value again changes nothing to a movement in progress.
        if let Some(to) = wanted.filter(|to| !self.moving || *to != self.to) {
            self.from = self.level.map_or(to, |_| self.value(now));
            self.to = to;
            self.start = now;
            self.length = length;
            self.moving = true;
        } else if !self.moving || self.next > now {
            return None;
        }
        let end = self.start.saturating_add(self.length);
        self.moving = now < end;
        self.next = now.saturating_add(STEP).min(end);
        let level = self.value(now);
        (self.level.replace(level) != Some(level)).then_some(level)
    }

    fn value(&self, now: Duration) -> f64 {
        let gone = now.saturating_sub(self.start);
        // Also when there is no way to go.
        if gone >= self.length {
            return self.to;
        }
        self.from + gone.div_duration_f64(self.length) * (self.to - self.from)
    }
}
