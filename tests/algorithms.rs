#![expect(
	clippy::tests_outside_test_module,
	missing_docs,
	unused_crate_dependencies,
	reason = "integration test"
)]

extern crate alloc;

use core::cmp::Ordering;

use alloc::sync::Arc;

struct Span<T> {
	data: Arc<[T]>,
	start: usize,
	end: usize,
}

impl<T> Span<T> {
	fn new(data: Arc<[T]>) -> Self {
		let end = data.len();

		Self {
			data,
			start: 0,
			end,
		}
	}

	fn from_vec(values: Vec<T>) -> Self {
		Self::new(Arc::from(values))
	}

	fn slice(&self) -> &[T] {
		&self.data[self.start..self.end]
	}

	const fn len(&self) -> usize {
		self.end - self.start
	}

	fn split(&self) -> (Self, Self) {
		let middle = self.start + self.len() / 2;

		(
			Self {
				data: Arc::clone(&self.data),
				start: self.start,
				end: middle,
			},
			Self {
				data: Arc::clone(&self.data),
				start: middle,
				end: self.end,
			},
		)
	}
}

fn recursive_linear_sum(count: u64) -> u64 {
	if count <= 1 {
		count
	} else {
		let rest = pool::spawn(move || recursive_linear_sum(count - 1));

		1 + rest.wait().unwrap()
	}
}

#[test]
fn linear_recursion_produces_correct_sum() {
	assert_eq!(recursive_linear_sum(4096), 4096);
}

fn recursive_tree_sum(count: u64) -> u64 {
	if count <= 1 {
		count
	} else {
		let left = pool::spawn(move || recursive_tree_sum(count / 2));
		let right = pool::spawn(move || recursive_tree_sum(count - count / 2));

		left.wait().unwrap() + right.wait().unwrap()
	}
}

#[test]
fn tree_recursion_produces_correct_sum() {
	assert_eq!(recursive_tree_sum(4096), 4096);
}

fn parallel_fibonacci(ordinal: u64) -> u64 {
	if ordinal <= 1 {
		return ordinal;
	}

	let left = pool::spawn(move || parallel_fibonacci(ordinal - 1));
	let right = pool::spawn(move || parallel_fibonacci(ordinal - 2));

	left.wait().unwrap() + right.wait().unwrap()
}

#[test]
fn fibonacci_20_is_correct() {
	assert_eq!(parallel_fibonacci(20), 6765);
}

const REDUCE_THRESHOLD: usize = 64;

fn parallel_reduce(span: &Span<i64>) -> i64 {
	if span.len() <= REDUCE_THRESHOLD {
		return span.slice().iter().sum();
	}

	let (left_half, right_half) = span.split();

	let left = pool::spawn(move || parallel_reduce(&left_half));
	let right = pool::spawn(move || parallel_reduce(&right_half));

	left.wait().unwrap() + right.wait().unwrap()
}

#[test]
fn parallel_reduce_sums_correctly() {
	let values: Vec<i64> = (1..=10_000).collect();
	let expected: i64 = values.iter().sum();

	assert_eq!(parallel_reduce(&Span::from_vec(values)), expected);
}

#[test]
fn parallel_reduce_with_negatives() {
	let values: Vec<i64> = (-5000..=5000).collect();
	let expected: i64 = values.iter().sum();

	assert_eq!(parallel_reduce(&Span::from_vec(values)), expected);
}

const MAP_THRESHOLD: usize = 128;

fn parallel_map(span: &Span<i64>, function: fn(i64) -> i64) -> Vec<i64> {
	if span.len() <= MAP_THRESHOLD {
		return span.slice().iter().copied().map(function).collect();
	}

	let (left_half, right_half) = span.split();

	let left = pool::spawn(move || parallel_map(&left_half, function));
	let right = pool::spawn(move || parallel_map(&right_half, function));

	let mut result = left.wait().unwrap();

	result.extend(right.wait().unwrap());

	result
}

#[test]
fn parallel_map_squares_correctly() {
	let values: Vec<i64> = (0..2048).collect();
	let expected: Vec<i64> = values.iter().map(|&value| value * value).collect();

	assert_eq!(
		parallel_map(&Span::from_vec(values), |value| value * value),
		expected,
	);
}

const SORT_THRESHOLD: usize = 32;

fn merge(left: &[i64], right: &[i64], output: &mut [i64]) {
	let mut left_index = 0;
	let mut right_index = 0;
	let mut output_index = 0;

	while left_index < left.len() && right_index < right.len() {
		if left[left_index] <= right[right_index] {
			output[output_index] = left[left_index];
			left_index += 1;
		} else {
			output[output_index] = right[right_index];
			right_index += 1;
		}

		output_index += 1;
	}

	if left_index < left.len() {
		output[output_index..].copy_from_slice(&left[left_index..]);
	}

	if right_index < right.len() {
		output[output_index..].copy_from_slice(&right[right_index..]);
	}
}

fn parallel_merge_sort(span: &Span<i64>) -> Vec<i64> {
	if span.len() <= SORT_THRESHOLD {
		let mut leaf = span.slice().to_vec();

		leaf.sort_unstable();

		return leaf;
	}

	let (left_half, right_half) = span.split();

	let left = pool::spawn(move || parallel_merge_sort(&left_half));
	let right = pool::spawn(move || parallel_merge_sort(&right_half));

	let left_sorted = left.wait().unwrap();
	let right_sorted = right.wait().unwrap();

	let mut result = vec![0_i64; left_sorted.len() + right_sorted.len()];

	merge(&left_sorted, &right_sorted, &mut result);

	result
}

#[test]
fn merge_sort_sorts_ascending() {
	let values: Vec<i64> = (0..4096).rev().collect();
	let sorted = parallel_merge_sort(&Span::from_vec(values));
	let expected: Vec<i64> = (0..4096).collect();

	assert_eq!(sorted, expected);
}

#[test]
fn merge_sort_handles_duplicates() {
	let values = vec![5, 3, 5, 1, 3, 1, 4, 2, 4, 2];
	let sorted = parallel_merge_sort(&Span::from_vec(values));

	assert_eq!(sorted, vec![1, 1, 2, 2, 3, 3, 4, 4, 5, 5]);
}

#[test]
fn merge_sort_preserves_length() {
	let values: Vec<i64> = (0..10_000).rev().collect();
	let sorted = parallel_merge_sort(&Span::from_vec(values));

	assert_eq!(sorted.len(), 10_000);
	assert!(sorted.windows(2).all(|pair| pair[0] <= pair[1]));
}

const QUICKSORT_THRESHOLD: usize = 32;

fn parallel_quicksort(span: &Span<i64>) -> Vec<i64> {
	if span.len() <= QUICKSORT_THRESHOLD {
		let mut leaf = span.slice().to_vec();

		leaf.sort_unstable();

		return leaf;
	}

	let data = span.slice();
	let pivot = data[data.len() / 2];

	let mut left = Vec::new();
	let mut middle = Vec::new();
	let mut right = Vec::new();

	for &value in data {
		match value.cmp(&pivot) {
			Ordering::Less => left.push(value),
			Ordering::Greater => right.push(value),
			Ordering::Equal => middle.push(value),
		}
	}

	let left_span = Span::from_vec(left);
	let right_span = Span::from_vec(right);

	let left_task_handle = pool::spawn(move || parallel_quicksort(&left_span));
	let right_task_handle = pool::spawn(move || parallel_quicksort(&right_span));

	let mut sorted = left_task_handle.wait().unwrap();

	sorted.extend(middle);
	sorted.extend(right_task_handle.wait().unwrap());

	sorted
}

#[test]
fn quicksort_sorts_ascending() {
	let values: Vec<i64> = (0..4096).rev().collect();
	let sorted = parallel_quicksort(&Span::from_vec(values));
	let expected: Vec<i64> = (0..4096).collect();

	assert_eq!(sorted, expected);
}

#[test]
fn quicksort_handles_all_equal() {
	let values = vec![7_i64; 256];
	let sorted = parallel_quicksort(&Span::from_vec(values.clone()));

	assert_eq!(sorted, values);
}

fn parallel_max(span: &Span<i64>) -> i64 {
	if span.len() <= REDUCE_THRESHOLD {
		return span.slice().iter().copied().max().unwrap();
	}

	let (left_half, right_half) = span.split();

	let left = pool::spawn(move || parallel_max(&left_half));
	let right = pool::spawn(move || parallel_max(&right_half));

	let left_max = left.wait().unwrap();
	let right_max = right.wait().unwrap();

	if left_max >= right_max {
		left_max
	} else {
		right_max
	}
}

#[test]
fn parallel_max_finds_maximum() {
	let values: Vec<i64> = (0..8192).collect();

	assert_eq!(parallel_max(&Span::from_vec(values)), 8191);
}

#[test]
fn parallel_max_with_negative_values() {
	let values: Vec<i64> = (-4096..0).collect();

	assert_eq!(parallel_max(&Span::from_vec(values)), -1);
}

fn parallel_count_if(span: &Span<i64>, predicate: fn(i64) -> bool) -> u64 {
	if span.len() <= REDUCE_THRESHOLD {
		return span
			.slice()
			.iter()
			.copied()
			.filter(|&value| predicate(value))
			.count() as u64;
	}

	let (left_half, right_half) = span.split();

	let left = pool::spawn(move || parallel_count_if(&left_half, predicate));
	let right = pool::spawn(move || parallel_count_if(&right_half, predicate));

	left.wait().unwrap() + right.wait().unwrap()
}

#[test]
fn parallel_count_if_counts_evens() {
	let values: Vec<i64> = (0..10_000).collect();

	assert_eq!(
		parallel_count_if(&Span::from_vec(values), |value| value % 2 == 0),
		5000,
	);
}

fn parallel_all(span: &Span<i64>, predicate: fn(i64) -> bool) -> bool {
	if span.len() <= REDUCE_THRESHOLD {
		return span.slice().iter().copied().all(predicate);
	}

	let (left_half, right_half) = span.split();

	let left = pool::spawn(move || parallel_all(&left_half, predicate));
	let right = pool::spawn(move || parallel_all(&right_half, predicate));

	left.wait().unwrap() && right.wait().unwrap()
}

#[test]
fn parallel_all_true_when_all_match() {
	let values: Vec<i64> = (0..8192).map(|index| index * 2).collect();

	assert!(parallel_all(&Span::from_vec(values), |value| value % 2 == 0));
}

#[test]
fn parallel_all_false_when_one_fails() {
	let mut values: Vec<i64> = (0..8192).map(|index| index * 2).collect();

	values[4000] = 1;

	assert!(!parallel_all(&Span::from_vec(values), |value| value % 2 == 0));
}
