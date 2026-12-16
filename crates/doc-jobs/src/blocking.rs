//! CPU-bound work inside an async job: the builders of the documents and the Word writer run for as long as the document is big, and a task that holds its worker thread for that
//! long stops the health checks and the other jobs the thread would have run.

/// Runs `f`, which is CPU-bound, so that it does not stop the other tasks: on the multi-threaded runtime the worker gives its queue to another thread while `f` runs
/// (`block_in_place`); on any other runtime (a test's current-thread runtime) `f` runs where it is, as it did before.
pub fn cpu<R>(f: impl FnOnce() -> R) -> R {
    match tokio::runtime::Handle::try_current() {
        Ok(h) if h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => tokio::task::block_in_place(f),
        _ => f(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    /// A ticker on a runtime with ONE worker: while a task blocks that worker for 400 ms the ticker (every 10 ms) can run only if the work was handed off.
    async fn ticks_during(work: impl FnOnce() + Send + 'static) -> u32 {
        let n = Arc::new(AtomicU32::new(0));
        let ticker = {
            let n = n.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    n.fetch_add(1, Ordering::SeqCst);
                }
            })
        };
        // let the ticker start before the work does
        tokio::time::sleep(Duration::from_millis(30)).await;
        let before = n.load(Ordering::SeqCst);
        // as a spawned task, like a job: the work runs on the one worker (a test's own thread is not a worker)
        tokio::spawn(async move { work() }).await.unwrap();
        let after = n.load(Ordering::SeqCst);
        ticker.abort();
        after - before
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn other_tasks_run_while_cpu_work_does() {
        let ticks = ticks_during(|| cpu(|| std::thread::sleep(Duration::from_millis(400)))).await;
        assert!(ticks >= 10, "the ticker ran {ticks} times in 400 ms: the work held the worker");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn the_same_work_not_handed_off_does_stop_them() {
        // the control: the sleep run inline holds the only worker, so the ticker does not run (this is what the handlers did)
        let ticks = ticks_during(|| std::thread::sleep(Duration::from_millis(400))).await;
        assert!(ticks <= 2, "{ticks}");
    }

    #[tokio::test]
    async fn on_a_current_thread_runtime_and_outside_one_the_work_just_runs() {
        assert_eq!(cpu(|| 7), 7);
    }

    #[test]
    fn outside_a_runtime_the_work_just_runs() {
        assert_eq!(cpu(|| 8), 8);
    }
}
