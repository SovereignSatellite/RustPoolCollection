#![expect(
	clippy::tests_outside_test_module,
	missing_docs,
	unused_crate_dependencies,
	reason = "integration test"
)]

#[test]
fn spawn_returns_value() {
	let result = pool::spawn(|| 42_u64).wait().unwrap();

	assert_eq!(result, 42);
}

#[test]
fn task_handles_are_independent_of_wait_order() {
	let first = pool::spawn(|| 1_u64);
	let second = pool::spawn(|| 2_u64);
	let third = pool::spawn(|| 3_u64);

	assert_eq!(third.wait().unwrap(), 3);
	assert_eq!(second.wait().unwrap(), 2);
	assert_eq!(first.wait().unwrap(), 1);
}
