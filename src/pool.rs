use core::panic::UnwindSafe;

use alloc::sync::Arc;

use std::{
	panic,
	thread::{self, JoinHandle, Result as ThreadResult},
};

use crate::{
	oneshot::{self, Receiver, Sender},
	queue::Queue,
};

/// A handle to a task's result: its return value, or its panic payload if it panicked.
///
/// Dropping the handle does not cancel the task.
#[must_use = "call `wait` to observe the task result, or use `submit_detached`"]
pub struct TaskHandle<T> {
	receiver: Receiver<ThreadResult<T>>,
	queue: Arc<Queue>,
}

impl<T> TaskHandle<T> {
	/// Returns the task's result if it is ready, without running queued tasks.
	///
	/// # Errors
	///
	/// Returns the handle if the result is not ready.
	pub fn poll(self) -> Result<ThreadResult<T>, Self> {
		self.receiver.poll().ok_or(self)
	}

	/// Waits for the task's result, running queued tasks while it waits.
	///
	/// # Errors
	///
	/// Returns the task's panic payload if the task panicked.
	pub fn wait(self) -> ThreadResult<T> {
		self.queue.wait_for(&self.receiver)
	}
}

/// A pool of queued tasks, run by its worker threads and by threads that wait on a
/// [`TaskHandle`].
#[derive(Default)]
pub struct Pool {
	queue: Arc<Queue>,
}

impl Pool {
	/// Creates an empty pool with no workers.
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// Spawns a worker thread with a stack of `stack_size` bytes. After the pool is dropped, the
	/// worker exits once the queue is empty.
	///
	/// Joining the returned handle gives the number of tasks the worker took from the queue.
	/// Tasks it runs inside another task's call to [`TaskHandle::wait`] are not counted.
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

	/// Queues a task. If the task panics, its panic payload is discarded.
	pub fn submit_detached<H>(&self, handler: H)
	where
		H: FnOnce() + UnwindSafe + Send + 'static,
	{
		self.queue
			.push(Box::new(move |_: &Queue| _ = panic::catch_unwind(handler)));
	}

	/// Queues a task and returns a handle to its result.
	pub fn submit<H, T>(&self, handler: H) -> TaskHandle<T>
	where
		H: FnOnce() -> T + UnwindSafe + Send + 'static,
		T: Send + 'static,
	{
		let (sender, receiver) = oneshot::channel();

		self.queue.push(Box::new(move |queue: &Queue| {
			run_and_report(handler, sender, queue);
		}));

		TaskHandle {
			receiver,
			queue: Arc::clone(&self.queue),
		}
	}
}

impl Drop for Pool {
	fn drop(&mut self) {
		self.queue.close();
	}
}

fn run_and_report<H, T>(handler: H, sender: Sender<ThreadResult<T>>, queue: &Queue)
where
	H: FnOnce() -> T + UnwindSafe,
{
	sender.send(panic::catch_unwind(handler));

	queue.notify_all();
}
