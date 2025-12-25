use core::ops::ControlFlow;

use alloc::collections::VecDeque;

use parking_lot::{Condvar, Mutex};

use crate::oneshot::Receiver;

type Task = Box<dyn FnOnce() + Send + 'static>;

pub struct Queue {
	tasks: Mutex<VecDeque<Task>>,
	condition: Condvar,
}

impl Queue {
	pub const fn new() -> Self {
		Self {
			tasks: Mutex::new(VecDeque::new()),
			condition: Condvar::new(),
		}
	}

	pub fn push(&self, task: Task) {
		let mut tasks = self.tasks.lock();

		tasks.push_back(task);

		drop(tasks);

		self.condition.notify_one();
	}

	pub fn pull_until<T>(&self, receiver: &mut Receiver<T>) -> ControlFlow<T, Task> {
		let mut tasks = self.tasks.lock();

		loop {
			if let Ok(result) = receiver.poll() {
				drop(tasks);

				return ControlFlow::Break(result);
			}

			if let Some(task) = tasks.pop_front() {
				drop(tasks);

				return ControlFlow::Continue(task);
			}

			self.condition.wait(&mut tasks);
		}
	}

	pub fn notify_all(&self) {
		// Prevents lost wakeups when a waiter is between its condition
		// check and the subsequent `wait` call.
		let tasks = self.tasks.lock();

		self.condition.notify_all();

		drop(tasks);
	}
}
