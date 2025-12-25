#![expect(
	clippy::map_with_unused_argument_over_ranges,
	clippy::needless_collect,
	clippy::tests_outside_test_module,
	missing_docs,
	unused_crate_dependencies,
	reason = "integration test"
)]

extern crate alloc;

use core::sync::atomic::{AtomicU64, Ordering};

use std::thread;

use alloc::sync::Arc;

#[test]
fn spawn_returns_value() {
	let result = pool::spawn(|| 42_u64).wait().unwrap();

	assert_eq!(result, 42);
}

#[test]
fn spawn_returns_large_value() {
	let result = pool::spawn(|| vec![1_u64; 1024]).wait().unwrap();

	assert_eq!(result.len(), 1024);
	assert!(result.iter().all(|&value| value == 1));
}

#[test]
fn spawn_detached_executes() {
	let flag = Arc::new(AtomicU64::new(0));
	let captured = Arc::clone(&flag);

	pool::spawn_detached(move || {
		captured.store(1, Ordering::Release);
	});

	let _ = pool::spawn(|| ()).wait();

	assert_eq!(flag.load(Ordering::Acquire), 1);
}

#[test]
fn many_independent_spawns() {
	let futures: Vec<_> = (0..1_000_u64)
		.map(|index| pool::spawn(move || index * 3))
		.collect();

	let sum: u64 = futures
		.into_iter()
		.map(|future| future.wait().unwrap())
		.sum();

	// 3 * sum(0..1000) = 3 * 999 * 1000 / 2
	assert_eq!(sum, 3 * 999 * 1000 / 2);
}

#[test]
fn futures_are_independent_of_wait_order() {
	let first = pool::spawn(|| 1_u64);
	let second = pool::spawn(|| 2_u64);
	let third = pool::spawn(|| 3_u64);

	assert_eq!(third.wait().unwrap(), 3);
	assert_eq!(second.wait().unwrap(), 2);
	assert_eq!(first.wait().unwrap(), 1);
}

#[test]
fn two_levels_of_nesting() {
	let result = pool::spawn(|| {
		let inner = pool::spawn(|| {
			let innermost = pool::spawn(|| 7_u64);

			innermost.wait().unwrap()
		});

		inner.wait().unwrap() + 1
	})
	.wait()
	.unwrap();

	assert_eq!(result, 8);
}

#[test]
fn multiple_threads_submit_concurrently() {
	let counter = Arc::new(AtomicU64::new(0));

	let threads: Vec<_> = (0..8_u64)
		.map(|_| {
			let counter = Arc::clone(&counter);

			thread::spawn(move || {
				for _ in 0..100_u64 {
					let counter = Arc::clone(&counter);

					pool::spawn(move || {
						counter.fetch_add(1, Ordering::Relaxed);
					})
					.wait()
					.unwrap();
				}
			})
		})
		.collect();

	for thread in threads {
		thread.join().unwrap();
	}

	assert_eq!(counter.load(Ordering::Relaxed), 800);
}
