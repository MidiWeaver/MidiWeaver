//! Counts what the current thread allocates.
//!
//! An allocator can only be written with `unsafe`, which the other crates
//! forbid: nothing else belongs here, and the program must not depend on it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    // Needs neither an allocation nor a destructor.
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

/// The allocator of the system, with a counter for each thread.
pub struct Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// How many times the current thread has asked for memory or given some back.
/// Both can take a while.
#[must_use]
pub fn count() -> usize {
    COUNT.get()
}

fn add() {
    COUNT.set(COUNT.get() + 1);
}

// SAFETY: everything is left to the allocator of the system.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        add();
        // SAFETY: the caller follows the same rules.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        add();
        // SAFETY: the caller follows the same rules.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        add();
        // SAFETY: the caller follows the same rules.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        add();
        // SAFETY: the caller follows the same rules.
        unsafe { System.realloc(pointer, layout, size) }
    }
}
