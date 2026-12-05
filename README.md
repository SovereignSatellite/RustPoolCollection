# Rust Pool Collection

Runs queued tasks on worker threads. `Pool::submit` returns a `TaskHandle`,
and a thread that waits on it runs queued tasks while it waits. After a pool
is dropped, each of its workers exits once the queue is empty.

`spawn` and `spawn_detached` use a global pool, which starts one worker per
available CPU on first use.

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
