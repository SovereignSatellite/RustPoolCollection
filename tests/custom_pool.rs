#![expect(
	clippy::map_with_unused_argument_over_ranges,
	clippy::needless_collect,
	clippy::tests_outside_test_module,
	missing_docs,
	unused_crate_dependencies,
	reason = "integration test"
)]

// Futures are collected before waiting to submit all tasks in parallel.

extern crate alloc;

use core::{
	sync::atomic::{AtomicU64, Ordering},
	time::Duration,
};

use std::thread;

use alloc::sync::Arc;

use pool::{Pool, Worker};

const STACK_SIZE: usize = 1024 * 1024 * 2;

fn pool_with_workers(worker_count: usize) -> (Pool, Vec<Worker>) {
	let pool = Pool::new();

	let workers = (0..worker_count)
		.map(|_| Worker::spawn(&pool, STACK_SIZE))
		.collect();

	(pool, workers)
}

fn join_all(workers: Vec<Worker>) {
	for worker in workers {
		let _ = worker.join();
	}
}

#[test]
fn single_task_returns_value() {
	let (pool, workers) = pool_with_workers(2);

	let result = pool.submit(|| 42_u64).wait().unwrap();

	assert_eq!(result, 42);
	join_all(workers);
}

#[test]
fn single_task_returns_string() {
	let (pool, workers) = pool_with_workers(2);

	let result = pool.submit(|| String::from("hello")).wait().unwrap();

	assert_eq!(result, "hello");
	join_all(workers);
}

#[test]
fn multiple_tasks_return_correct_values() {
	let (pool, workers) = pool_with_workers(4);

	let futures: Vec<_> = (0..100_u64)
		.map(|index| pool.submit(move || index * 2))
		.collect();

	let results: Vec<_> = futures
		.into_iter()
		.map(|future| future.wait().unwrap())
		.collect();

	for (index, result) in results.into_iter().enumerate() {
		assert_eq!(result, index as u64 * 2);
	}

	join_all(workers);
}

#[test]
fn detached_tasks_execute() {
	let (pool, workers) = pool_with_workers(4);
	let counter = Arc::new(AtomicU64::new(0));

	for _ in 0..500_u64 {
		let counter = Arc::clone(&counter);

		pool.submit_detached(move || {
			counter.fetch_add(1, Ordering::Relaxed);
		});
	}

	let _ = pool.submit(|| ()).wait();

	assert_eq!(counter.load(Ordering::Relaxed), 500);
	join_all(workers);
}

#[test]
fn worker_join_returns_task_count() {
	let pool = Pool::new();
	let worker = Worker::spawn(&pool, STACK_SIZE);
	let counter = Arc::new(AtomicU64::new(0));

	for _ in 0..50_u64 {
		let counter = Arc::clone(&counter);

		pool.submit_detached(move || {
			counter.fetch_add(1, Ordering::Relaxed);
		});
	}

	// Avoids work-stealing by the test thread, so the worker gets all tasks.
	while counter.load(Ordering::Relaxed) < 50 {
		thread::sleep(Duration::from_millis(1));
	}

	let count = worker.join();

	assert_eq!(count, 50);
}

#[test]
fn multiple_workers_share_work() {
	let pool = Pool::new();

	let workers: Vec<_> = (0..4_u64)
		.map(|_| Worker::spawn(&pool, STACK_SIZE))
		.collect();

	let counter = Arc::new(AtomicU64::new(0));

	for _ in 0..200_u64 {
		let counter = Arc::clone(&counter);

		pool.submit_detached(move || {
			thread::sleep(Duration::from_micros(100));
			counter.fetch_add(1, Ordering::Relaxed);
		});
	}

	while counter.load(Ordering::Relaxed) < 200 {
		thread::sleep(Duration::from_millis(10));
	}

	let counts: Vec<_> = workers.into_iter().map(Worker::join).collect();

	assert_eq!(counter.load(Ordering::Relaxed), 200);

	for count in &counts {
		assert!(*count >= 1, "a worker executed zero tasks: {counts:?}");
	}
}

#[test]
fn pool_with_no_workers_executes_via_work_stealing() {
	let pool = Pool::new();

	let result = pool.submit(|| 99_u64).wait().unwrap();

	assert_eq!(result, 99);
}

#[test]
fn single_worker_handles_all_tasks() {
	let (pool, workers) = pool_with_workers(1);

	let futures: Vec<_> = (0..50_u64)
		.map(|index| pool.submit(move || index))
		.collect();

	let results: Vec<_> = futures
		.into_iter()
		.map(|future| future.wait().unwrap())
		.collect();

	assert_eq!(results, (0..50_u64).collect::<Vec<_>>());
	join_all(workers);
}

#[test]
fn dropped_worker_does_not_panic() {
	let pool = Pool::new();
	let worker = Worker::spawn(&pool, STACK_SIZE);

	drop(worker);

	let result = pool.submit(|| 7_u64).wait().unwrap();

	assert_eq!(result, 7);
}

#[test]
fn task_can_submit_to_same_pool_via_global() {
	let result = pool::spawn(|| {
		let inner = pool::spawn(|| 10_u64);

		inner.wait().unwrap() + 5
	})
	.wait()
	.unwrap();

	assert_eq!(result, 15);
}

#[test]
fn large_batch_completes() {
	let (pool, workers) = pool_with_workers(8);

	let futures: Vec<_> = (0..10_000_u64)
		.map(|index| pool.submit(move || index))
		.collect();

	let sum: u64 = futures
		.into_iter()
		.map(|future| future.wait().unwrap())
		.sum();

	assert_eq!(sum, 10_000 * 9_999 / 2);
	join_all(workers);
}
