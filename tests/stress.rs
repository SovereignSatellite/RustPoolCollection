#![expect(
	clippy::map_with_unused_argument_over_ranges,
	clippy::needless_collect,
	clippy::tests_outside_test_module,
	missing_docs,
	unused_crate_dependencies,
	reason = "integration test"
)]

extern crate alloc;

use core::{
	panic::AssertUnwindSafe,
	sync::atomic::{AtomicU64, Ordering},
};

use std::thread;

use alloc::sync::Arc;

use pool::Pool;

const STACK_SIZE: usize = 1024 * 1024 * 2;

#[test]
fn ten_thousand_tasks_complete() {
	let counter = Arc::new(AtomicU64::new(0));

	let task_handles: Vec<_> = (0..10_000_u64)
		.map(|_| {
			let counter = Arc::clone(&counter);

			pool::spawn(move || {
				counter.fetch_add(1, Ordering::Relaxed);
			})
		})
		.collect();

	for task_handle in task_handles {
		task_handle.wait().unwrap();
	}

	assert_eq!(counter.load(Ordering::Relaxed), 10_000);
}

#[test]
fn fan_out_fan_in() {
	let result = pool::spawn(|| {
		let task_handles: Vec<_> = (0..100_u64)
			.map(|index| pool::spawn(move || index * index))
			.collect();

		task_handles
			.into_iter()
			.map(|task_handle| task_handle.wait().unwrap())
			.sum::<u64>()
	})
	.wait()
	.unwrap();

	assert_eq!(result, 99 * 100 * 199 / 6);
}

#[test]
fn nested_waits_progress_beyond_worker_count() {
	fn chain(pool: &Arc<Pool>, depth: u64) -> u64 {
		if depth == 0 {
			0
		} else {
			let next_pool = Arc::clone(pool);
			let next = pool.submit(AssertUnwindSafe(move || chain(&next_pool, depth - 1)));

			next.wait().unwrap() + 1
		}
	}

	let pool = Arc::new(Pool::new());
	let worker = pool.spawn_worker(STACK_SIZE);
	let task_pool = Arc::clone(&pool);
	let task_handle = pool.submit(AssertUnwindSafe(move || chain(&task_pool, 256)));

	drop(pool);
	worker.join().unwrap();

	assert_eq!(task_handle.wait().unwrap(), 256);
}

#[test]
fn many_short_lived_pools() {
	for _ in 0..50_u64 {
		let pool = Pool::new();
		let worker = pool.spawn_worker(STACK_SIZE);

		let result = pool.submit(|| 1_u64).wait().unwrap();

		assert_eq!(result, 1);
		drop(pool);
		worker.join().unwrap();
	}
}

#[test]
fn high_contention_from_many_threads() {
	let pool = Arc::new(Pool::new());

	let workers: Vec<_> = (0..4_u64).map(|_| pool.spawn_worker(STACK_SIZE)).collect();

	let counter = Arc::new(AtomicU64::new(0));

	let threads: Vec<_> = (0..16_u64)
		.map(|_| {
			let counter = Arc::clone(&counter);
			let pool = Arc::clone(&pool);

			thread::spawn(move || {
				for _ in 0..100_u64 {
					let captured = Arc::clone(&counter);

					pool.submit(move || {
						captured.fetch_add(1, Ordering::Relaxed);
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

	assert_eq!(counter.load(Ordering::Relaxed), 1600);

	drop(pool);

	for worker in workers {
		worker.join().unwrap();
	}
}
