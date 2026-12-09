use core::time::Duration;
use std::sync::mpsc;
use std::thread;

use super::{Spawner as _, ThreadSpawner};

#[test]
fn the_thread_spawner_runs_jobs_on_another_thread() {
    let (sender, receiver) = mpsc::channel();
    let caller = thread::current().id();
    ThreadSpawner
        .spawn(Box::new(move || {
            let _sent = sender.send(thread::current().id());
        }))
        .expect("spawns");
    let worker = receiver.recv_timeout(Duration::from_secs(10)).expect("the job ran");
    assert_ne!(worker, caller);
}
