use core::{ops::ControlFlow, panic::UnwindSafe};

use alloc::sync::Arc;

use std::{
	panic,
	thread::{self, JoinHandle, Result},
};

use crate::{
	oneshot::{self, Receiver},
	queue::Queue,
};

/// A handle to the result of a submitted task.
pub struct Future<T> {
	receiver: Receiver<Result<T>>,
	queue: Arc<Queue>,
}

impl<T> Future<T> {
	/// Blocks until the task completes, executing queued tasks while
	/// waiting to prevent deadlocks.
	///
	/// # Errors
	///
	/// Returns the panic payload if the task panicked.
	pub fn wait(mut self) -> Result<T> {
		loop {
			match self.queue.wait_for_event(&mut self.receiver) {
				ControlFlow::Break(result) => break result,
				ControlFlow::Continue(task) => task(),
			}
		}
	}
}

/// A task pool that distributes work across worker threads.
pub struct Pool {
	queue: Arc<Queue>,
}

impl Pool {
	/// Creates a new pool with no workers.
	#[must_use]
	pub fn new() -> Self {
		Self {
			queue: Arc::new(Queue::new()),
		}
	}

	/// Spawns a worker to process tasks inside the pool.
	///
	/// # Panics
	///
	/// Panics if the worker thread cannot be spawned.
	#[must_use]
	pub fn spawn_worker(&self, stack_size: usize) -> JoinHandle<usize> {
		let queue = Arc::clone(&self.queue);

		thread::Builder::new()
			.stack_size(stack_size)
			.spawn(move || queue.drain())
			.expect("failed to spawn worker thread")
	}

	/// Submits a task for execution without returning a result.
	///
	/// Panics inside the handler are caught and silently discarded.
	pub fn submit_detached<H>(&self, handler: H)
	where
		H: FnOnce() + UnwindSafe + Send + 'static,
	{
		let handler = Box::new(move || {
			let _result = panic::catch_unwind(handler);
		});

		self.queue.push(handler);
	}

	/// Submits a task for execution and returns a [`Future`] for its result.
	///
	/// Panics inside the handler are caught and propagated through the
	/// returned future.
	pub fn submit<H, T>(&self, handler: H) -> Future<T>
	where
		H: FnOnce() -> T + UnwindSafe + Send + 'static,
		T: Send + 'static,
	{
		let (sender, receiver) = oneshot::channel();
		let queue = Arc::clone(&self.queue);

		let handler = Box::new(move || {
			let result = panic::catch_unwind(handler);

			sender.send(result);

			queue.notify_all();
		});

		self.queue.push(handler);

		Future {
			receiver,
			queue: Arc::clone(&self.queue),
		}
	}
}

impl Default for Pool {
	fn default() -> Self {
		Self::new()
	}
}

impl Drop for Pool {
	fn drop(&mut self) {
		self.queue.close();
	}
}
