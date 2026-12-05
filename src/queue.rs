use alloc::collections::VecDeque;

use parking_lot::{Condvar, Mutex, MutexGuard};

use crate::oneshot::Receiver;

type Task = Box<dyn FnOnce(&Queue) + Send>;

#[derive(Default)]
struct State {
	tasks: VecDeque<Task>,
	closed: bool,
}

#[derive(Default)]
pub struct Queue {
	state: Mutex<State>,
	condition: Condvar,
}

impl Queue {
	pub fn push(&self, task: Task) {
		self.state.lock().tasks.push_back(task);
		self.condition.notify_one();
	}

	pub fn wait_for<T>(&self, receiver: &Receiver<T>) -> T {
		let mut state = self.state.lock();

		loop {
			if let Some(result) = receiver.poll() {
				return result;
			}

			if let Some(task) = state.tasks.pop_front() {
				MutexGuard::unlocked(&mut state, || task(self));
			} else {
				self.condition.wait(&mut state);
			}
		}
	}

	#[expect(
		clippy::significant_drop_tightening,
		reason = "every loop iteration reuses the guard"
	)]
	pub fn drain(&self) -> usize {
		let mut state = self.state.lock();
		let mut count = 0;

		loop {
			if let Some(task) = state.tasks.pop_front() {
				MutexGuard::unlocked(&mut state, || task(self));
				count += 1;
			} else if state.closed {
				return count;
			} else {
				self.condition.wait(&mut state);
			}
		}
	}

	pub fn close(&self) {
		self.state.lock().closed = true;
		self.condition.notify_all();
	}

	pub fn notify_all(&self) {
		// Holding the lock while notifying keeps a waiter from missing the wakeup between
		// its result check and its `wait` call.
		let _state = self.state.lock();

		self.condition.notify_all();
	}
}
