use alloc::sync::Arc;
use core::time::Duration;
use std::io;
use std::sync::{Condvar, Mutex, PoisonError, mpsc};
use std::thread;

use rayon::iter::{IntoParallelIterator as _, ParallelIterator as _};

use super::{Spawner as _, ThreadSpawner};

const PATIENCE: Duration = Duration::from_secs(5);
const HELD: Duration = Duration::from_mins(1);

#[test]
fn the_thread_spawner_runs_jobs_on_another_thread() {
    let (sender, receiver) = mpsc::channel();
    let caller = thread::current().id();
    ThreadSpawner::new()
        .expect("threads")
        .spawn(Box::new(move || {
            let _sent = sender.send(thread::current().id());
        }))
        .expect("spawns");
    let worker = receiver.recv_timeout(PATIENCE).expect("the job ran");
    assert_ne!(worker, caller);
}

#[test]
fn parallel_work_of_the_window_runs_while_a_job_keeps_every_worker_busy() {
    let (busy, busied) = mpsc::channel();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let held = Arc::clone(&gate);
    let job = move || {
        let workers = rayon::current_num_threads();
        let _counted = busy.send(workers);
        rayon::scope(|scope| {
            for _ in 0..workers {
                let (worker, latch) = (busy.clone(), Arc::clone(&held));
                scope.spawn(move |_| {
                    let _sent = worker.send(0);
                    let (open, opened) = &*latch;
                    let closed = open.lock().unwrap_or_else(PoisonError::into_inner);
                    let _waited = opened.wait_timeout_while(closed, HELD, |is_open| !*is_open);
                });
            }
        });
    };
    ThreadSpawner::new().expect("threads").spawn(Box::new(job)).expect("spawns");
    let workers = busied.recv_timeout(PATIENCE).expect("the job started");
    for _ in 0..workers {
        let _busy = busied.recv_timeout(PATIENCE).expect("a worker is held");
    }
    let total: u64 = (1..=100_u64).into_par_iter().sum();
    let (open, opened) = &*gate;
    *open.lock().unwrap_or_else(PoisonError::into_inner) = true;
    opened.notify_all();
    assert_eq!(total, 5_050);
}

#[test]
fn a_pool_whose_threads_cannot_be_started_is_an_error() {
    let error = ThreadSpawner::with_handler(|_thread| Err(io::Error::other("no threads left")))
        .expect_err("no thread starts");
    assert!(error.to_string().contains("no threads left"), "{error}");
}
