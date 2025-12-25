#![expect(
	clippy::map_with_unused_argument_over_ranges,
	clippy::tests_outside_test_module,
	missing_docs,
	unused_crate_dependencies,
	reason = "integration test"
)]

extern crate alloc;

use core::sync::atomic::{AtomicU64, Ordering};

use alloc::sync::Arc;

use pool::{Pool, Worker};

const STACK_SIZE: usize = 1024 * 1024 * 2;

#[test]
fn panic_is_captured_as_error() {
	let error = pool::spawn(|| -> u64 { panic!("boom") })
		.wait()
		.unwrap_err();

	error.downcast_ref::<&str>().unwrap();
}

#[test]
fn panic_payload_is_accessible() {
	let error = pool::spawn(|| -> u64 { panic!("test payload") })
		.wait()
		.unwrap_err();

	let message = error.downcast_ref::<&str>().unwrap();

	assert_eq!(*message, "test payload");
}

#[test]
fn panic_with_string_payload() {
	let error = pool::spawn(|| -> u64 { panic!("{}", "formatted") })
		.wait()
		.unwrap_err();

	let message = error.downcast_ref::<String>().unwrap();

	assert_eq!(message, "formatted");
}

#[test]
fn worker_continues_after_task_panic() {
	let pool = Pool::new();
	let worker = Worker::spawn(&pool, STACK_SIZE);

	let panicked = pool.submit(|| -> u64 { panic!("first") }).wait();

	panicked.unwrap_err();

	let result = pool.submit(|| 42_u64).wait().unwrap();

	assert_eq!(result, 42);
	let _ = worker.join();
}

#[test]
fn many_panics_do_not_crash_workers() {
	let pool = Pool::new();

	let workers: Vec<_> = (0..4_u64)
		.map(|_| Worker::spawn(&pool, STACK_SIZE))
		.collect();

	let mut successes = 0_u64;
	let mut failures = 0_u64;

	for index in 0..100_u64 {
		let result = pool
			.submit(move || -> u64 {
				assert!(index % 2 != 0, "even");

				index
			})
			.wait();

		match result {
			Ok(_) => successes += 1,
			Err(_) => failures += 1,
		}
	}

	assert_eq!(successes, 50);
	assert_eq!(failures, 50);

	for worker in workers {
		let _ = worker.join();
	}
}

#[test]
fn detached_panic_does_not_propagate() {
	let pool = Pool::new();
	let worker = Worker::spawn(&pool, STACK_SIZE);
	let counter = Arc::new(AtomicU64::new(0));

	pool.submit_detached(|| panic!("detached"));

	let captured = Arc::clone(&counter);

	pool.submit_detached(move || {
		captured.store(1, Ordering::Release);
	});

	let _ = pool.submit(|| ()).wait();

	assert_eq!(counter.load(Ordering::Acquire), 1);
	let _ = worker.join();
}
