//! The task pool that the parallel walks share. Each worker keeps its own stack and shares only when
//! another worker has run dry.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};

struct Shared<T> {
    tasks: Vec<T>,
    workers: usize,
    idle: usize,
    closed: bool,
}

pub(crate) struct Pool<T> {
    shared: Mutex<Shared<T>>,
    wake: Condvar,
    waiting: AtomicUsize,
}

impl<T> Pool<T> {
    pub(crate) fn new(workers: usize, tasks: Vec<T>) -> Self {
        Self {
            shared: Mutex::new(Shared { tasks, workers, idle: 0, closed: false }),
            wake: Condvar::new(),
            waiting: AtomicUsize::new(0),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Shared<T>> {
        self.shared.lock().expect("no code that can panic runs under this lock")
    }

    /// Counts a worker that is about to start. Call it from a worker that is still running.
    pub(crate) fn add_worker(&self) {
        self.lock().workers += 1;
    }

    /// The worker's next task, or `None` once every worker has run dry or the pool is closed.
    pub(crate) fn next(&self, own: &mut Vec<T>) -> Option<T> {
        own.pop().or_else(|| self.take(own))
    }

    fn take(&self, own: &mut Vec<T>) -> Option<T> {
        const TAKEN_TOGETHER: usize = 8;
        let mut shared = self.lock();
        shared.idle += 1;
        loop {
            if shared.closed {
                return None;
            }
            if !shared.tasks.is_empty() {
                shared.idle -= 1;
                let first = shared.tasks.len().saturating_sub(TAKEN_TOGETHER);
                own.extend(shared.tasks.drain(first..));
                return own.pop();
            }
            if shared.idle == shared.workers {
                self.wake.notify_all();
                return None;
            }
            self.waiting.fetch_add(1, Ordering::Relaxed);
            shared = self.wake.wait(shared).expect("no code that can panic runs under this lock");
            self.waiting.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// Gives the older half of a worker's tasks away when another worker waits for some.
    pub(crate) fn share(&self, own: &mut Vec<T>) {
        if own.len() > 1 && self.waiting.load(Ordering::Relaxed) > 0 {
            let oldest_half = own.len() / 2;
            self.lock().tasks.extend(own.drain(..oldest_half));
            self.wake.notify_all();
        }
    }

    /// Ends the walk early: no worker gets another shared task.
    pub(crate) fn close(&self) {
        if let Ok(mut shared) = self.shared.lock() {
            shared.closed = true;
            shared.tasks.clear();
        }
        self.wake.notify_all();
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.lock().closed
    }

    /// Closes the pool if the worker holding this panics, since the others would wait for it forever.
    pub(crate) fn close_on_panic(&self) -> CloseOnPanic<'_, T> {
        CloseOnPanic(self)
    }
}

pub(crate) struct CloseOnPanic<'a, T>(&'a Pool<T>);

impl<T> Drop for CloseOnPanic<'_, T> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.close();
        }
    }
}
