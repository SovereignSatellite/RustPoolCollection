# Rust Pool Collection

Run queued tasks on worker threads. Waiting for a `TaskHandle` may also
run queued tasks on the waiting thread. Dropping the pool closes the queue;
workers exit after queued tasks finish.

```rust
use pool::Pool;

const STACK_SIZE: usize = 2 * 1024 * 1024;

let pool = Pool::new();
let worker = pool.spawn_worker(STACK_SIZE);
let task_handle = pool.submit(|| 42);

assert_eq!(task_handle.wait().unwrap(), 42);

drop(pool);
worker.join().unwrap();
```
