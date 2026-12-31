//! Counts the flows and the held notes that an event looks at, in the tests of
//! this crate only: unlike a time, a count is always the same.

#[cfg(test)]
thread_local! {
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One more.
#[inline]
pub(crate) fn add() {
    #[cfg(test)]
    COUNT.set(COUNT.get() + 1);
}

/// How many since the last call.
#[cfg(test)]
pub(crate) fn take() -> usize {
    COUNT.take()
}
