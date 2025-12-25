use core::{num::NonZeroUsize, panic::UnwindSafe};

use std::{sync::LazyLock, thread};

use crate::{
	pool::{Future, Pool},
	worker::Worker,
};

static POOL: LazyLock<Pool> = LazyLock::new(|| {
	const STACK_SIZE: usize = 1024 * 1024 * 8;

	let pool = Pool::new();

	for _ in 0..thread::available_parallelism().map_or(0, NonZeroUsize::get) {
		let _worker = Worker::spawn(&pool, STACK_SIZE);
	}

	pool
});

/// Submits a task to the global pool without returning a result.
///
/// Panics inside the handler are caught and silently discarded.
pub fn spawn_detached<H>(handler: H)
where
	H: FnOnce() + UnwindSafe + Send + 'static,
{
	POOL.submit_detached(handler);
}

/// Submits a task to the global pool and returns a [`Future`] for its result.
///
/// Panics inside the handler are caught and propagated through the
/// returned future.
pub fn spawn<H, T>(handler: H) -> Future<T>
where
	H: FnOnce() -> T + UnwindSafe + Send + 'static,
	T: Send + 'static,
{
	POOL.submit(handler)
}
