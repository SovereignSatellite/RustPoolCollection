#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(
	not(doc),
	expect(
		missing_docs,
		reason = "crate documentation is included only in documentation builds"
	)
)]

extern crate alloc;

mod global;
mod oneshot;
mod pool;
mod queue;

pub use global::{spawn, spawn_detached};
pub use pool::{Pool, TaskHandle};
