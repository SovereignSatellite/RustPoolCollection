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
fn deep_chain_of_8192() {
	fn chain(depth: u64) -> u64 {
		if depth == 0 {
			0
		} else {
			let next = pool::spawn(move || chain(depth - 1));

			next.wait().unwrap() + 1
		}
	}

	assert_eq!(chain(8192), 8192);
}

#[test]
fn wide_fan_out_of_1000() {
	let task_handles: Vec<_> = (0..1000_u64)
		.map(|index| pool::spawn(move || index))
		.collect();

	let sum: u64 = task_handles
		.into_iter()
		.map(|task_handle| task_handle.wait().unwrap())
		.sum();

	assert_eq!(sum, 999 * 1000 / 2);
}

#[test]
fn interleaved_submit_and_detached() {
	let pool = Pool::new();
	let worker = pool.spawn_worker(STACK_SIZE);
	let counter = Arc::new(AtomicU64::new(0));

	for index in 0..200_u64 {
		let captured = Arc::clone(&counter);

		if index % 2 == 0 {
			pool.submit_detached(move || {
				captured.fetch_add(1, Ordering::Relaxed);
			});
		} else {
			pool.submit(move || {
				captured.fetch_add(1, Ordering::Relaxed);
			})
			.wait()
			.unwrap();
		}
	}

	drop(pool);
	worker.join().unwrap();

	assert_eq!(counter.load(Ordering::Relaxed), 200);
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
fn two_pools_do_not_interfere() {
	let pool_a = Pool::new();
	let pool_b = Pool::new();

	let worker_a = pool_a.spawn_worker(STACK_SIZE);
	let worker_b = pool_b.spawn_worker(STACK_SIZE);

	let task_handle_a = pool_a.submit(|| 1_u64);
	let task_handle_b = pool_b.submit(|| 2_u64);

	assert_eq!(task_handle_a.wait().unwrap(), 1);
	assert_eq!(task_handle_b.wait().unwrap(), 2);

	drop(pool_a);
	drop(pool_b);
	worker_a.join().unwrap();
	worker_b.join().unwrap();
}

#[test]
fn high_contention_from_many_threads() {
	let pool = Pool::new();

	let workers: Vec<_> = (0..4_u64).map(|_| pool.spawn_worker(STACK_SIZE)).collect();

	let counter = Arc::new(AtomicU64::new(0));

	let threads: Vec<_> = (0..16_u64)
		.map(|_| {
			let counter = Arc::clone(&counter);

			thread::spawn(move || {
				for _ in 0..100_u64 {
					let captured = Arc::clone(&counter);

					pool::spawn(move || {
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

#[test]
fn quad_tree_recursion() {
	fn quad_sum(depth: u64) -> u64 {
		if depth == 0 {
			return 1;
		}

		let task_handles: Vec<_> = (0..4_u64)
			.map(|_| pool::spawn(move || quad_sum(depth - 1)))
			.collect();

		task_handles
			.into_iter()
			.map(|task_handle| task_handle.wait().unwrap())
			.sum()
	}

	assert_eq!(quad_sum(5), 4_u64.pow(5));
}

#[test]
fn work_stealing_prevents_deadlock_with_no_workers() {
	let pool = Pool::new();

	let task_handles: Vec<_> = (0..10_u64)
		.map(|index| pool.submit(move || index))
		.collect();

	let sum: u64 = task_handles
		.into_iter()
		.map(|task_handle| task_handle.wait().unwrap())
		.sum();

	assert_eq!(sum, 45);
}

#[test]
fn nested_spawn_in_zero_worker_pool() {
	let pool = Pool::new();

	let result = pool
		.submit(|| {
			let inner = pool::spawn(|| 10_u64);

			inner.wait().unwrap() + 5
		})
		.wait()
		.unwrap();

	assert_eq!(result, 15);
}
