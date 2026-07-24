#![expect(
	clippy::map_with_unused_argument_over_ranges,
	clippy::tests_outside_test_module,
	missing_docs,
	unused_crate_dependencies,
	reason = "integration test"
)]

extern crate alloc;

use core::sync::atomic::{AtomicU64, Ordering};

use std::thread::JoinHandle;

use alloc::sync::Arc;

use pool::Pool;

const STACK_SIZE: usize = 1024 * 1024 * 2;

fn pool_with_workers(worker_count: usize) -> (Pool, Vec<JoinHandle<usize>>) {
	let pool = Pool::new();

	let workers = (0..worker_count)
		.map(|_| pool.spawn_worker(STACK_SIZE))
		.collect();

	(pool, workers)
}

fn join_all(pool: Pool, workers: Vec<JoinHandle<usize>>) {
	drop(pool);

	for worker in workers {
		worker.join().unwrap();
	}
}

#[test]
fn single_task_returns_value() {
	let (pool, workers) = pool_with_workers(2);

	let result = pool.submit(|| 42_u64).wait().unwrap();

	assert_eq!(result, 42);
	join_all(pool, workers);
}

#[test]
fn poll_returns_pending_task_handle() {
	let pool = Pool::new();
	let task_handle = pool.submit(|| 42_u64);

	let Err(task_handle) = task_handle.poll() else {
		panic!("task completed without being executed");
	};

	assert_eq!(task_handle.wait().unwrap(), 42);
}

#[test]
fn dropping_unexecuted_task_releases_captures() {
	let pool = Pool::new();
	let captured = Arc::new(());
	let weak_capture = Arc::downgrade(&captured);
	let task_handle = pool.submit(move || Arc::strong_count(&captured));

	drop(task_handle);
	drop(pool);

	assert!(weak_capture.upgrade().is_none());
}

#[test]
fn poll_returns_ready_result() {
	let pool = Pool::new();
	let worker = pool.spawn_worker(STACK_SIZE);
	let task_handle = pool.submit(|| 42_u64);

	drop(pool);
	worker.join().unwrap();

	let Ok(result) = task_handle.poll() else {
		panic!("executed task remained pending");
	};

	assert_eq!(result.unwrap(), 42);
}

#[test]
fn detached_tasks_execute() {
	let (pool, workers) = pool_with_workers(4);
	let counter = Arc::new(AtomicU64::new(0));

	for _ in 0..32_u64 {
		let counter = Arc::clone(&counter);

		pool.submit_detached(move || {
			counter.fetch_add(1, Ordering::Relaxed);
		});
	}

	join_all(pool, workers);

	assert_eq!(counter.load(Ordering::Relaxed), 32);
}

#[test]
fn worker_join_returns_task_count() {
	let pool = Pool::new();
	let worker = pool.spawn_worker(STACK_SIZE);

	for _ in 0..3_u64 {
		pool.submit_detached(|| {});
	}

	drop(pool);
	let count = worker.join().unwrap();

	assert_eq!(count, 3);
}

#[test]
fn waiting_executes_task_without_workers() {
	let pool = Pool::new();

	let result = pool.submit(|| 99_u64).wait().unwrap();

	assert_eq!(result, 99);
}
