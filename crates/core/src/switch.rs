//! Debouncing: a change is reported at once, then further changes are ignored
//! for a while.

use std::time::Duration;

#[derive(Debug)]
pub(crate) struct Switch {
    debounce: Duration,
    /// The state last reported.
    closed: bool,
    /// The state last read from the pin.
    read: bool,
    /// End of the period during which changes are ignored.
    until: Option<Duration>,
}

impl Switch {
    pub const fn new(debounce: Duration) -> Self {
        Self {
            debounce,
            closed: false,
            read: false,
            until: None,
        }
    }

    /// Sets the state without reporting it, at startup.
    pub const fn reset(&mut self, closed: bool) {
        self.closed = closed;
        self.read = closed;
        self.until = None;
    }

    /// Goes on from where another one is.
    pub const fn resume(&mut self, other: &Self) {
        self.closed = other.closed;
        self.read = other.read;
        self.until = other.until;
    }

    /// The state last reported.
    pub const fn is_closed(&self) -> bool {
        self.closed
    }

    pub const fn deadline(&self) -> Option<Duration> {
        self.until
    }

    /// Returns the new state if it must be reported now.
    pub fn read(&mut self, closed: bool, now: Duration) -> Option<bool> {
        self.read = closed;
        match self.until {
            Some(until) if now < until => None,
            _ => self.report(now),
        }
    }

    /// Reports a change that happened during the ignored period, once it ends.
    pub fn expire(&mut self, now: Duration) -> Option<bool> {
        if self.until.is_some_and(|until| now >= until) {
            self.report(now)
        } else {
            None
        }
    }

    fn report(&mut self, now: Duration) -> Option<bool> {
        if self.read == self.closed {
            self.until = None;
            return None;
        }
        self.closed = self.read;
        self.until = Some(now + self.debounce);
        Some(self.closed)
    }
}
