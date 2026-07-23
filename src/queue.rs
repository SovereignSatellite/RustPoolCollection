use core::ops::ControlFlow;

use alloc::collections::VecDeque;

use parking_lot::{Condvar, Mutex};

use crate::oneshot::Receiver;

type Task = Box<dyn FnOnce() + Send + 'static>;

struct State {
	tasks: VecDeque<Task>,
	closed: bool,
}

pub struct Queue {
	state: Mutex<State>,
	condition: Condvar,
}

impl Queue {
	pub const fn new() -> Self {
		Self {
			state: Mutex::new(State {
				tasks: VecDeque::new(),
				closed: false,
			}),
			condition: Condvar::new(),
		}
	}

	pub fn push(&self, task: Task) {
		let mut state = self.state.lock();

		state.tasks.push_back(task);

		drop(state);

		self.condition.notify_one();
	}

	pub fn wait_for_event<T>(&self, receiver: &mut Receiver<T>) -> ControlFlow<T, Task> {
		let mut state = self.state.lock();

		loop {
			if let Ok(result) = receiver.poll() {
				drop(state);

				return ControlFlow::Break(result);
			}

			if let Some(task) = state.tasks.pop_front() {
				drop(state);

				return ControlFlow::Continue(task);
			}

			self.condition.wait(&mut state);
		}
	}

	fn wait_for_task(&self) -> Option<Task> {
		let mut state = self.state.lock();

		loop {
			if let Some(task) = state.tasks.pop_front() {
				drop(state);

				return Some(task);
			}

			if state.closed {
				drop(state);

				return None;
			}

			self.condition.wait(&mut state);
		}
	}

	pub fn drain(&self) -> usize {
		let mut count = 0;

		while let Some(task) = self.wait_for_task() {
			task();

			count += 1;
		}

		count
	}

	pub fn close(&self) {
		let mut state = self.state.lock();

		state.closed = true;

		drop(state);

		self.condition.notify_all();
	}

	pub fn notify_all(&self) {
		// Prevents lost wakeups when a waiter is between its condition
		// check and the subsequent `wait` call.
		let state = self.state.lock();

		self.condition.notify_all();

		drop(state);
	}
}
