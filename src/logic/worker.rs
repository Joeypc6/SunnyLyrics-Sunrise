//! One persistent worker thread behind a small bounded queue. When the queue is full the oldest waiting job is
//! dropped, so a flood of requests (a hostile server's packets) costs neither threads nor memory; with room for one
//! job the latest wins.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// (not before, job), and the wake-up for the thread.
type Queue<T> = Arc<(Mutex<VecDeque<(Instant, T)>>, Condvar)>;

pub struct Worker<T> {
    queue: Queue<T>,
    cap: usize,
}

impl<T: Send + 'static> Worker<T> {
    /// Start the thread: it runs `run` on one job at a time.
    pub fn new(name: &str, cap: usize, mut run: impl FnMut(T) + Send + 'static) -> Self {
        let queue: Queue<T> = Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
        let mine = queue.clone();
        let _ = std::thread::Builder::new().name(name.into()).spawn(move || {
            loop {
                let job = next(&mine);
                // A failed job must not end the only thread.
                let _ = catch_unwind(AssertUnwindSafe(|| run(job)));
            }
        });
        Worker { queue, cap: cap.max(1) }
    }

    pub fn push(&self, job: T) {
        self.push_after(job, Duration::ZERO);
    }

    /// Queue `job`, to run no sooner than `delay` from now (a debounce: a newer job pushes it out and waits afresh).
    pub fn push_after(&self, job: T, delay: Duration) {
        let mut q = self.queue.0.lock().unwrap_or_else(|e| e.into_inner());
        while q.len() >= self.cap {
            q.pop_front();
        }
        q.push_back((Instant::now() + delay, job));
        self.queue.1.notify_one();
    }

    /// Jobs not yet taken by the thread.
    pub fn waiting(&self) -> usize {
        self.queue.0.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

fn next<T>(queue: &Queue<T>) -> T {
    let mut q = queue.0.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let now = Instant::now();
        match q.front().map(|(due, _)| *due) {
            Some(due) if due <= now => {
                if let Some((_, job)) = q.pop_front() {
                    return job;
                }
            }
            Some(due) => q = queue.1.wait_timeout(q, due - now).unwrap_or_else(|e| e.into_inner()).0,
            None => q = queue.1.wait(q).unwrap_or_else(|e| e.into_inner()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn t_wrk_1_latest_wins_on_one_thread() {
        let (done, got) = mpsc::channel();
        let (go, gate) = mpsc::channel::<()>();
        let w = Worker::new("t-latest", 1, move |n: u32| {
            if n == 0 {
                let _ = gate.recv();
            }
            let _ = done.send((n, std::thread::current().id()));
        });
        w.push(0);
        // Wait until the thread holds job 0, then flood it.
        while w.waiting() > 0 {
            std::thread::yield_now();
        }
        for n in 1..=10_000 {
            w.push(n);
            assert_eq!(w.waiting(), 1);
        }
        go.send(()).unwrap();
        let (a, t0) = got.recv_timeout(Duration::from_secs(10)).unwrap();
        let (b, t1) = got.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!((a, b), (0, 10_000));
        assert_eq!(t0, t1);
        assert!(got.recv_timeout(Duration::from_millis(100)).is_err(), "nothing else ran");
    }

    #[test]
    fn t_wrk_2_debounce_and_panics() {
        let (done, got) = mpsc::channel();
        let w = Worker::new("t-debounce", 1, move |n: u32| {
            assert!(n != 1, "job 1 fails");
            let _ = done.send(n);
        });
        w.push(1);
        while w.waiting() > 0 {
            std::thread::yield_now();
        }
        let from = Instant::now();
        w.push_after(2, Duration::from_millis(200));
        w.push_after(3, Duration::from_millis(200));
        assert_eq!(got.recv_timeout(Duration::from_secs(10)).unwrap(), 3, "the thread survived job 1");
        assert!(from.elapsed() >= Duration::from_millis(200));
    }
}
