use core::{ops::ControlFlow, panic::UnwindSafe};

use alloc::sync::Arc;

use std::{
	panic,
	thread::{self, JoinHandle, Result as ThreadResult},
};

use crate::{
	oneshot::{self, Receiver},
	queue::Queue,
};

/// A handle for waiting on a task's return value or panic payload.
#[must_use = "call `wait` to observe the task result, or use `submit_detached`"]
pub struct TaskHandle<T> {
	receiver: Receiver<ThreadResult<T>>,
	queue: Arc<Queue>,
}

impl<T> TaskHandle<T> {
	/// Polls without executing queued tasks.
	///
	/// # Errors
	///
	/// Returns the task handle if the result is pending when polled.
	pub fn poll(mut self) -> Result<ThreadResult<T>, Self> {
		self.receiver.poll().map_err(|_error| self)
	}

	/// Waits for the result while executing queued tasks.
	///
	/// # Errors
	///
	/// Returns the task's panic payload if the task panicked.
	pub fn wait(mut self) -> ThreadResult<T> {
		loop {
			match self.queue.wait_for_event(&mut self.receiver) {
				ControlFlow::Break(result) => break result,
				ControlFlow::Continue(task) => task(),
			}
		}
	}
}

/// A task pool shared by worker threads and waiting [`TaskHandle`]s.
pub struct Pool {
	queue: Arc<Queue>,
}

impl Pool {
	/// Creates an empty pool with no workers.
	#[must_use]
	pub fn new() -> Self {
		Self {
			queue: Arc::new(Queue::new()),
		}
	}

	/// Spawns a worker that exits after the pool is dropped and its queue is
	/// empty.
	///
	/// Joining the returned handle yields the number of tasks the worker ran.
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

	/// Submits a task without a result handle.
	///
	/// The task's panic payload is discarded.
	pub fn submit_detached<H>(&self, handler: H)
	where
		H: FnOnce() + UnwindSafe + Send + 'static,
	{
		let handler = Box::new(move || {
			let _result = panic::catch_unwind(handler);
		});

		self.queue.push(handler);
	}

	/// Returns a handle that reports the task's return value or panic payload.
	pub fn submit<H, T>(&self, handler: H) -> TaskHandle<T>
	where
		H: FnOnce() -> T + UnwindSafe + Send + 'static,
		T: Send + 'static,
	{
		let (sender, receiver) = oneshot::channel();
		let queue = Arc::downgrade(&self.queue);

		let handler = Box::new(move || {
			let result = panic::catch_unwind(handler);

			sender.send(result);

			if let Some(queue) = queue.upgrade() {
				queue.notify_all();
			}
		});

		self.queue.push(handler);

		TaskHandle {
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
