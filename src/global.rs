use core::{num::NonZeroUsize, panic::UnwindSafe};

use std::{sync::LazyLock, thread};

use crate::pool::{Pool, TaskHandle};

static POOL: LazyLock<Pool> = LazyLock::new(|| {
	const STACK_SIZE: usize = 1024 * 1024 * 8;

	let pool = Pool::new();

	for _ in 0..thread::available_parallelism().map_or(0, NonZeroUsize::get) {
		let _worker = pool.spawn_worker(STACK_SIZE);
	}

	pool
});

/// Queues a task on the global pool. If the task panics, its panic payload is discarded.
pub fn spawn_detached<H>(handler: H)
where
	H: FnOnce() + UnwindSafe + Send + 'static,
{
	POOL.submit_detached(handler);
}

/// Queues a task on the global pool and returns a handle to its result.
pub fn spawn<H, T>(handler: H) -> TaskHandle<T>
where
	H: FnOnce() -> T + UnwindSafe + Send + 'static,
	T: Send + 'static,
{
	POOL.submit(handler)
}
