//! A single-use channel for sending a value between threads.

use core::{
	cell::UnsafeCell,
	mem::MaybeUninit,
	sync::atomic::{AtomicU8, Ordering, fence},
};

struct State(AtomicU8);

impl State {
	const RECEIVER: u8 = 1;
	const SENDER: u8 = 2;
	const VALUE: u8 = 4;

	const fn new() -> Self {
		Self(AtomicU8::new(Self::SENDER | Self::RECEIVER))
	}

	fn publish_value(&self) {
		self.0.fetch_or(Self::VALUE, Ordering::Release);
	}

	fn consume_value(&self) {
		self.0.fetch_and(!Self::VALUE, Ordering::Relaxed);
	}

	fn poll(&self) -> (bool, bool, bool) {
		let state = self.0.load(Ordering::Acquire);

		(
			state & Self::RECEIVER != 0,
			state & Self::SENDER != 0,
			state & Self::VALUE != 0,
		)
	}

	fn depart_sender(&self) -> (bool, bool) {
		let previous = self.0.fetch_and(!Self::SENDER, Ordering::Release);

		(previous & Self::RECEIVER != 0, previous & Self::VALUE != 0)
	}

	fn depart_receiver(&self) -> (bool, bool) {
		let previous = self.0.fetch_and(!Self::RECEIVER, Ordering::Release);

		(previous & Self::SENDER != 0, previous & Self::VALUE != 0)
	}
}

/// Errors returned by [`Receiver::poll`].
#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Error {
	/// The sender has not yet sent a value.
	Pending,
	/// The sender was dropped without sending a value.
	Cancelled,
}

struct Shared<T> {
	value: UnsafeCell<MaybeUninit<T>>,
	state: State,
}

impl<T> Shared<T> {
	const fn new() -> Self {
		Self {
			value: UnsafeCell::new(MaybeUninit::uninit()),
			state: State::new(),
		}
	}

	unsafe fn send(&self, value: T) {
		// SAFETY: Exclusive write access is guaranteed by the oneshot
		// protocol — `send` consumes the `Sender`, so only one write
		// can ever occur. The cell is uninit at this point.
		let slot = unsafe { &mut *self.value.get() };

		slot.write(value);

		self.state.publish_value();
	}

	unsafe fn consume(&self) -> T {
		// SAFETY: The value is initialized — the VALUE bit was observed
		// set via an Acquire load in `poll`.
		let slot = unsafe { &*self.value.get() };
		// SAFETY: Same — the slot is initialized.
		let value = unsafe { slot.assume_init_read() };

		self.state.consume_value();

		value
	}

	unsafe fn poll(&self) -> Result<T, Error> {
		let (_, has_sender, has_value) = self.state.poll();

		if has_value {
			// SAFETY: The VALUE bit is set — the slot is initialized.
			let value = unsafe { self.consume() };

			Ok(value)
		} else if has_sender {
			Err(Error::Pending)
		} else {
			Err(Error::Cancelled)
		}
	}

	unsafe fn reclaim(&mut self) {
		// SAFETY: We are the last half — exclusive access is guaranteed.
		let slot = unsafe { &mut *self.value.get() };

		// SAFETY: The VALUE bit was set — the slot is initialized.
		unsafe { slot.assume_init_drop() };
	}

	unsafe fn depart_sender(ptr: *mut Self) -> bool {
		// SAFETY: The pointer is valid — the sender is alive.
		let (has_receiver, has_value) = unsafe { (*ptr).state.depart_sender() };

		if has_receiver {
			false
		} else {
			fence(Ordering::Acquire);

			if has_value {
				// SAFETY: The fence establishes happens-before from
				// the departed receiver — exclusive access is safe.
				let shared = unsafe { &mut *ptr };

				// SAFETY: The VALUE bit was set — the slot is initialized.
				unsafe { shared.reclaim() };
			}

			true
		}
	}

	unsafe fn depart_receiver(ptr: *mut Self) -> bool {
		// SAFETY: The pointer is valid — the receiver is alive.
		let (has_sender, has_value) = unsafe { (*ptr).state.depart_receiver() };

		if has_sender {
			false
		} else {
			fence(Ordering::Acquire);

			if has_value {
				// SAFETY: The fence establishes happens-before from
				// the departed sender — exclusive access is safe.
				let shared = unsafe { &mut *ptr };

				// SAFETY: The VALUE bit was set — the slot is initialized.
				unsafe { shared.reclaim() };
			}

			true
		}
	}
}

/// The receiving half of a oneshot channel.
pub struct Receiver<T> {
	shared: *mut Shared<T>,
}

impl<T> Receiver<T> {
	/// Attempts to receive the value.
	///
	/// # Errors
	///
	/// Returns [`Error::Pending`] if the sender has not yet sent a value,
	/// or [`Error::Cancelled`] if the sender was dropped without sending a value.
	pub fn poll(&mut self) -> Result<T, Error> {
		// SAFETY: The pointer is valid — the receiver is alive.
		let shared = unsafe { &*self.shared };

		// SAFETY: Single-consumer access is enforced by &mut self.
		unsafe { shared.poll() }
	}
}

impl<T> Drop for Receiver<T> {
	fn drop(&mut self) {
		// SAFETY: The pointer is valid — the receiver is alive.
		if unsafe { Shared::depart_receiver(self.shared) } {
			// SAFETY: We are the last half — the sender already departed.
			let _drop = unsafe { Box::from_raw(self.shared) };
		}
	}
}

// SAFETY: Receiver holds a pointer to a heap allocation containing T.
// If T: Send, the Receiver can be safely moved to another thread —
// access is mediated by atomics in State.
unsafe impl<T: Send> Send for Receiver<T> {}

/// The sending half of a oneshot channel.
pub struct Sender<T> {
	shared: *mut Shared<T>,
}

impl<T> Sender<T> {
	pub fn send(self, value: T) {
		// SAFETY: The pointer is valid — the sender is alive.
		let shared = unsafe { &*self.shared };

		// SAFETY: The cell is uninitialized — this is the only write
		// path and `send` consumes `self`.
		unsafe { shared.send(value) };
	}
}

impl<T> Drop for Sender<T> {
	fn drop(&mut self) {
		// SAFETY: The pointer is valid — the sender is alive.
		if unsafe { Shared::depart_sender(self.shared) } {
			// SAFETY: We are the last half — the receiver already departed.
			let _drop = unsafe { Box::from_raw(self.shared) };
		}
	}
}

// SAFETY: Sender holds a pointer to a heap allocation containing T.
// If T: Send, the Sender can be safely moved to another thread —
// access is mediated by atomics in State.
unsafe impl<T: Send> Send for Sender<T> {}

#[must_use]
pub fn channel<T>() -> (Sender<T>, Receiver<T>) {
	let shared = Box::into_raw(Box::new(Shared::new()));

	(Sender { shared }, Receiver { shared })
}
