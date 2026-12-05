use core::{
	cell::UnsafeCell,
	mem::MaybeUninit,
	ptr::NonNull,
	sync::atomic::{AtomicU8, Ordering, fence},
};

const VALUE: u8 = 1;
const HALF: u8 = 2;
const BOTH_HALVES: u8 = 2 * HALF;

struct Shared<T> {
	state: AtomicU8,
	value: UnsafeCell<MaybeUninit<T>>,
}

impl<T> Drop for Shared<T> {
	fn drop(&mut self) {
		if *self.state.get_mut() & VALUE != 0 {
			// SAFETY: The VALUE bit is set only while the slot holds a sent, unread value.
			unsafe { self.value.get_mut().assume_init_drop() };
		}
	}
}

struct Half<T>(NonNull<Shared<T>>);

impl<T> Half<T> {
	const fn shared(&self) -> &Shared<T> {
		// SAFETY: The allocation is freed only after both halves are dropped.
		unsafe { self.0.as_ref() }
	}
}

impl<T> Drop for Half<T> {
	fn drop(&mut self) {
		if self.shared().state.fetch_sub(HALF, Ordering::Release) < BOTH_HALVES {
			fence(Ordering::Acquire);

			// SAFETY: The other half has been dropped, so this half owns the allocation.
			drop(unsafe { Box::from_raw(self.0.as_ptr()) });
		}
	}
}

// SAFETY: The halves move `T` between threads, and the atomic state orders every access to the slot.
unsafe impl<T: Send> Send for Half<T> {}

pub struct Sender<T>(Half<T>);

impl<T> Sender<T> {
	pub fn send(self, value: T) {
		let shared = self.0.shared();

		// SAFETY: `send` consumes the only sender, so this is the only write to the slot.
		unsafe { (*shared.value.get()).write(value) };

		shared.state.fetch_or(VALUE, Ordering::Release);
	}
}

pub struct Receiver<T>(Half<T>);

impl<T> Receiver<T> {
	pub fn poll(&self) -> Option<T> {
		let shared = self.0.shared();

		if shared.state.load(Ordering::Acquire) & VALUE == 0 {
			return None;
		}

		shared.state.fetch_and(!VALUE, Ordering::Relaxed);

		// SAFETY: The sender no longer accesses the slot after setting the VALUE bit.
		let slot = unsafe { &*shared.value.get() };

		// SAFETY: The Acquire load saw the sent value, and clearing the VALUE bit keeps it from
		// being read or dropped again.
		Some(unsafe { slot.assume_init_read() })
	}
}

pub fn channel<T>() -> (Sender<T>, Receiver<T>) {
	let shared = NonNull::from(Box::leak(Box::new(Shared {
		state: AtomicU8::new(BOTH_HALVES),
		value: UnsafeCell::new(MaybeUninit::uninit()),
	})));

	(Sender(Half(shared)), Receiver(Half(shared)))
}
