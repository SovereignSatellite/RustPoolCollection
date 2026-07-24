#![expect(
	clippy::tests_outside_test_module,
	missing_docs,
	unused_crate_dependencies,
	reason = "integration test"
)]

extern crate alloc;

use core::sync::atomic::{AtomicU64, Ordering};

use alloc::sync::Arc;

use pool::Pool;

const STACK_SIZE: usize = 1024 * 1024 * 2;

#[test]
fn panic_payload_is_accessible() {
	let error = pool::spawn(|| -> u64 { panic!("test payload") })
		.wait()
		.unwrap_err();

	let message = error.downcast_ref::<&str>().unwrap();

	assert_eq!(*message, "test payload");
}

#[test]
fn worker_continues_after_task_panic() {
	let pool = Pool::new();
	let worker = pool.spawn_worker(STACK_SIZE);

	let panicked = pool.submit(|| -> u64 { panic!("first") });
	let result = pool.submit(|| 42_u64);
	drop(pool);
	assert_eq!(worker.join().unwrap(), 2);

	panicked.wait().unwrap_err();
	assert_eq!(result.wait().unwrap(), 42);
}

#[test]
fn detached_panic_does_not_propagate() {
	let pool = Pool::new();
	let worker = pool.spawn_worker(STACK_SIZE);
	let counter = Arc::new(AtomicU64::new(0));

	pool.submit_detached(|| panic!("detached"));

	let captured = Arc::clone(&counter);

	pool.submit_detached(move || {
		captured.store(1, Ordering::Release);
	});

	drop(pool);
	worker.join().unwrap();

	assert_eq!(counter.load(Ordering::Acquire), 1);
}
