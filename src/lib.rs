//! A task pool with futures-based execution.

extern crate alloc;

mod global;
mod oneshot;
mod pool;
mod queue;
mod worker;

pub use global::{spawn, spawn_detached};
pub use pool::{Future, Pool};
pub use worker::Worker;
