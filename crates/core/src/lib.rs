//! Configuration, events, values, nodes, routing and note tracking.
//!
//! This crate never touches hardware: time and device I/O are injected.

mod agenda;
mod arpeggiator;
mod chains;
pub mod config;
mod cost;
mod envelope;
mod keys;
mod lfo;
pub mod midi;
mod motion;
mod node;
mod notes;
pub mod play;
pub mod quadrature;
pub mod router;
mod smooth;
mod switch;
mod tempo;
pub mod trial;
pub mod value;
