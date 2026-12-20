//! The task pool that the parallel walks share. Each worker keeps its own stack and shares only when
//! another worker has run dry.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::thread::Scope;

struct Shared<T> {
    tasks: Vec<T>,
    workers: usize,
    idle: usize,
}

pub(crate) struct Pool<T> {
    shared: Mutex<Shared<T>>,
    wake: Condvar,
    waiting: AtomicUsize,
    closed: AtomicBool,
}

impl<T> Pool<T> {
    /// A pool for one worker, the caller, which can start others.
    pub(crate) fn new() -> Self {
        Self {
            shared: Mutex::new(Shared { tasks: Vec::new(), workers: 1, idle: 0 }),
            wake: Condvar::new(),
            waiting: AtomicUsize::new(0),
            closed: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Shared<T>> {
        self.shared.lock().expect("no code that can panic runs under this lock")
    }

    /// Starts another worker, from one that is still running. The walk goes on with the workers it has
    /// when the system refuses another thread.
    pub(crate) fn start_helper<'scope>(
        &self,
        scope: &'scope Scope<'scope, '_>,
        work: impl FnOnce() + Send + 'scope,
    ) {
        self.count_helper(|| std::thread::Builder::new().spawn_scoped(scope, work).is_ok());
    }

    fn count_helper(&self, start: impl FnOnce() -> bool) {
        self.lock().workers += 1;
        if !start() {
            self.lock().workers -= 1;
        }
    }

    /// The worker's next task, or `None` once every worker has run dry or the pool is closed.
    pub(crate) fn next(&self, own: &mut Vec<T>) -> Option<T> {
        if self.closed.load(Ordering::Relaxed) {
            return None;
        }
        own.pop().or_else(|| self.take(own))
    }

    fn take(&self, own: &mut Vec<T>) -> Option<T> {
        const TAKEN_TOGETHER: usize = 8;
        let mut shared = self.lock();
        shared.idle += 1;
        loop {
            if self.closed.load(Ordering::Relaxed) {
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

    /// Ends the walk early: no worker gets another task, its own included.
    pub(crate) fn close(&self) {
        let shared = self.shared.lock();
        self.closed.store(true, Ordering::Relaxed);
        drop(shared);
        self.wake.notify_all();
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

#[cfg(test)]
mod tests {
    use super::Pool;

    #[test]
    fn the_walk_ends_when_the_system_refuses_every_helper() {
        let pool = Pool::new();
        for _ in 0..3 {
            pool.count_helper(|| false);
        }
        let mut own = vec![1, 2];
        pool.share(&mut own);
        assert_eq!([pool.next(&mut own), pool.next(&mut own), pool.next(&mut own)], [Some(2), Some(1), None]);
    }

    #[test]
    fn no_worker_gets_its_own_tasks_after_the_pool_closes() {
        let pool = Pool::new();
        let mut own = vec![1, 2];
        assert_eq!(pool.next(&mut own), Some(2));
        pool.close();
        assert_eq!(pool.next(&mut own), None);
    }
}
