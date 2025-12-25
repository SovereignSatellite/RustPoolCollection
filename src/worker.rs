use core::ops::ControlFlow;

use alloc::sync::Arc;

use std::thread::{self, JoinHandle};

use crate::{
	oneshot::{self, Receiver, Sender},
	pool::Pool,
	queue::Queue,
};

struct Server {
	queue: Arc<Queue>,
	receiver: Receiver<()>,
}

impl Server {
	fn new(queue: Arc<Queue>) -> (Self, Sender<()>) {
		let (sender, receiver) = oneshot::channel();

		(Self { queue, receiver }, sender)
	}

	fn run(&mut self) -> usize {
		let mut count = 0;

		loop {
			match self.queue.pull_until(&mut self.receiver) {
				ControlFlow::Break(()) => break,
				ControlFlow::Continue(task) => task(),
			}

			count += 1;
		}

		count
	}

	fn spawn(mut self, stack_size: usize) -> JoinHandle<usize> {
		thread::Builder::new()
			.stack_size(stack_size)
			.spawn(move || self.run())
			.expect("failed to spawn worker thread")
	}
}

/// A handle to a worker thread that pulls tasks from a [`Pool`].
pub struct Worker {
	handle: JoinHandle<usize>,
	sender: Sender<()>,
	queue: Arc<Queue>,
}

impl Worker {
	/// Spawns a new worker thread with the given stack size.
	#[must_use]
	pub fn spawn(pool: &Pool, stack_size: usize) -> Self {
		let (server, sender) = Server::new(pool.clone_queue());

		Self {
			handle: server.spawn(stack_size),
			sender,
			queue: pool.clone_queue(),
		}
	}

	/// Signals the worker to stop and waits for it to finish, returning
	/// the number of tasks it executed.
	///
	/// # Panics
	///
	/// Panics if the worker thread panicked.
	#[must_use]
	pub fn join(self) -> usize {
		self.sender.send(());

		self.queue.notify_all();

		self.handle.join().unwrap()
	}
}
