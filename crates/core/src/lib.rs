//! Configuration, events, values, nodes, routing and note tracking.
//!
//! This crate never touches hardware: time and device I/O are injected.

pub mod config;
pub mod midi;
mod node;
pub mod router;
pub mod value;
