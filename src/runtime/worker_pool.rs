//! Threads that run parallel stage workers, kept between stages.
//!
//! A stage hands each worker's work to an idle thread of the calling thread
//! and starts a thread only when none is idle. A thread reports a worker's
//! result once the work and everything it captured have been dropped, so a
//! stage that has every result has nothing left running. Dropping a thread's
//! handle ends the thread and joins it. A thread keeps at most one idle thread
//! per CPU, until it exits; a pool thread keeps none between two workers, so
//! nested stages leave no idle threads behind.
//!
//! A thread inherits per-thread kernel state from the thread that starts it:
//! capability sets, securebits, no_new_privs, the signal mask, CPU affinity
//! and scheduling and I/O priority. Every operation that changes that state
//! on a thread calls [`retire_idle_threads`]. On the calling thread that
//! keeps a later stage from running on threads with the old state; on a pool
//! thread it keeps that thread from running a later worker, so every worker
//! starts with the state of its caller, as on a new thread.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

type Job = Box<dyn FnOnce() + Send>;

/// A thread running one worker of a stage. Hand it to [`release`] once the
/// worker has delivered.
pub(crate) struct PoolThread {
    jobs: Option<mpsc::SyncSender<Job>>,
    thread: Option<std::thread::JoinHandle<()>>,
    generation: u64,
    reusable: Arc<AtomicBool>,
}

impl Drop for PoolThread {
    fn drop(&mut self) {
        drop(self.jobs.take());
        if let Some(thread) = self.thread.take() {
            // A thread whose work panicked has already delivered `None`.
            let _ = thread.join();
        }
    }
}

#[derive(Default)]
struct Idle {
    generation: u64,
    threads: Vec<PoolThread>,
}

thread_local! {
    static IDLE: RefCell<Idle> = RefCell::new(Idle::default());
}

fn idle_limit() -> usize {
    static LIMIT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *LIMIT.get_or_init(|| std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get))
}

/// Calls its function with `None` when dropped before it delivered, which
/// is when the work panicked.
struct Delivery<T, F: FnOnce(Option<T>)> {
    deliver: Option<F>,
    value: std::marker::PhantomData<fn(T)>,
}

impl<T, F: FnOnce(Option<T>)> Delivery<T, F> {
    fn complete(mut self, value: T) {
        if let Some(deliver) = self.deliver.take() {
            deliver(Some(value));
        }
    }
}

impl<T, F: FnOnce(Option<T>)> Drop for Delivery<T, F> {
    fn drop(&mut self) {
        if let Some(deliver) = self.deliver.take() {
            deliver(None);
        }
    }
}

/// Runs `work` on an idle thread of the calling thread, or on a new thread
/// with `stack_size` bytes of stack, and passes its result to `deliver`
/// after `work`, its captures and the idle threads its own stages left are
/// gone. A panic in `work` ends that thread and passes `None`. A thread
/// whose work panicked or changed its inherited kernel state does not run
/// another worker.
pub(crate) fn start<T: 'static>(
    stack_size: usize,
    work: impl FnOnce() -> T + Send + 'static,
    deliver: impl FnOnce(Option<T>) + Send + 'static,
) -> std::io::Result<PoolThread> {
    let reusable = Arc::new(AtomicBool::new(false));
    let reported = Arc::clone(&reusable);
    let mut job: Job = Box::new(move || {
        let delivery = Delivery { deliver: Some(deliver), value: std::marker::PhantomData };
        let generation = IDLE.with(|idle| idle.borrow().generation);
        let value = work();
        let unchanged = IDLE.with(|idle| idle.borrow().generation) == generation;
        retire_idle_threads();
        reported.store(unchanged, Ordering::Release);
        delivery.complete(value);
    });
    while let Some(mut thread) = IDLE.with(|idle| idle.borrow_mut().threads.pop()) {
        let jobs = thread.jobs.as_ref().expect("an idle thread has its job sender");
        match jobs.try_send(job) {
            Ok(()) => {
                thread.reusable = reusable;
                return Ok(thread);
            }
            Err(mpsc::TrySendError::Disconnected(returned) | mpsc::TrySendError::Full(returned)) => job = returned,
        }
    }
    let (jobs, next) = mpsc::sync_channel::<Job>(1);
    jobs.try_send(job).expect("a new channel has room for one job");
    let thread = std::thread::Builder::new().stack_size(stack_size).spawn(move || {
        for job in next {
            job();
        }
    })?;
    let generation = IDLE.with(|idle| idle.borrow().generation);
    Ok(PoolThread { jobs: Some(jobs), thread: Some(thread), generation, reusable })
}

/// Keeps a thread whose worker has delivered as an idle thread of the calling
/// thread. A thread whose work panicked or changed its inherited kernel state,
/// that started before the last [`retire_idle_threads`], or that would exceed
/// one idle thread per CPU, ends and is joined instead.
pub(crate) fn release(thread: PoolThread) {
    IDLE.with(|idle| {
        let mut idle = idle.borrow_mut();
        if thread.reusable.load(Ordering::Acquire) && thread.generation == idle.generation && idle.threads.len() < idle_limit() {
            idle.threads.push(thread);
        }
    });
}

/// Ends the calling thread's idle threads and keeps the threads it is running
/// now from becoming idle. Call after changing per-thread kernel state that
/// new threads inherit.
pub(crate) fn retire_idle_threads() {
    // Thread-local destructors run in no fixed order when a thread exits.
    let _ = IDLE.try_with(|idle| {
        let mut idle = idle.borrow_mut();
        idle.generation = idle.generation.wrapping_add(1);
        idle.threads.clear();
    });
}

#[cfg(test)]
mod tests {
    use super::{release, retire_idle_threads, start};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::sync::Arc;
    use std::thread::ThreadId;

    const STACK: usize = 256 * 1024;

    /// Runs one job that reports its thread and returns that id with the
    /// delivered value.
    fn run_on_pool<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> (ThreadId, Option<T>) {
        let (sender, receiver) = mpsc::sync_channel(1);
        let thread = start(
            STACK,
            move || (std::thread::current().id(), work()),
            move |report| {
                let _ = sender.send(report);
            },
        )
        .expect("a worker thread starts");
        let report = receiver.recv().expect("the worker delivers");
        release(thread);
        match report {
            Some((id, value)) => (id, Some(value)),
            None => (std::thread::current().id(), None),
        }
    }

    #[test]
    fn a_released_thread_runs_the_next_job() {
        std::thread::spawn(|| {
            let (first, _) = run_on_pool(|| ());
            let (second, _) = run_on_pool(|| ());
            assert_eq!(first, second, "the second job reuses the first thread");
            assert_ne!(first, std::thread::current().id());
        })
        .join()
        .expect("the owner thread finishes");
    }

    #[test]
    fn work_and_its_captures_are_dropped_before_delivery() {
        struct Marks(Arc<AtomicBool>);
        impl Drop for Marks {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        std::thread::spawn(|| {
            let dropped = Arc::new(AtomicBool::new(false));
            let captured = Marks(Arc::clone(&dropped));
            let (sender, receiver) = mpsc::sync_channel(1);
            let observed = Arc::clone(&dropped);
            let thread = start(
                STACK,
                move || {
                    let _held = &captured;
                    7
                },
                move |report| {
                    let _ = sender.send((report, observed.load(Ordering::SeqCst)));
                },
            )
            .expect("a worker thread starts");
            let (report, dropped_first) = receiver.recv().expect("the worker delivers");
            release(thread);
            assert_eq!(report, Some(7));
            assert!(dropped_first, "the captures were dropped before delivery");
        })
        .join()
        .expect("the owner thread finishes");
    }

    #[test]
    fn a_panicking_job_delivers_nothing_and_its_thread_is_not_reused() {
        std::thread::spawn(|| {
            let (first, _) = run_on_pool(|| ());
            let (_, value) = run_on_pool(|| -> () { panic!("worker failed") });
            assert_eq!(value, None);
            let (after, _) = run_on_pool(|| ());
            assert_ne!(first, after, "the thread that panicked is gone");
        })
        .join()
        .expect("the owner thread finishes");
    }

    #[test]
    fn idle_threads_of_a_pool_thread_end_before_it_delivers() {
        struct Marks(Arc<AtomicBool>);
        impl Drop for Marks {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        thread_local! {
            static EXIT_MARK: std::cell::RefCell<Option<Marks>> = const { std::cell::RefCell::new(None) };
        }
        std::thread::spawn(|| {
            let nested_exited = Arc::new(AtomicBool::new(false));
            let observed = Arc::clone(&nested_exited);
            let (_, value) = run_on_pool(move || {
                let mark = Marks(Arc::clone(&observed));
                let (_, nested) = run_on_pool(move || EXIT_MARK.with(|slot| *slot.borrow_mut() = Some(mark)));
                (nested.is_some(), observed)
            });
            let (nested_ran, observed) = value.expect("the outer job succeeds");
            assert!(nested_ran);
            assert!(observed.load(Ordering::SeqCst), "the nested idle thread exited before the outer job delivered");
            assert!(nested_exited.load(Ordering::SeqCst));
        })
        .join()
        .expect("the owner thread finishes");
    }

    #[test]
    fn retiring_idle_threads_starts_new_ones() {
        std::thread::spawn(|| {
            let (first, _) = run_on_pool(|| ());
            retire_idle_threads();
            let (second, _) = run_on_pool(|| ());
            assert_ne!(first, second, "a retired thread is not reused");
        })
        .join()
        .expect("the owner thread finishes");
    }

    #[test]
    fn a_job_that_changes_its_thread_state_does_not_return_its_thread() {
        std::thread::spawn(|| {
            let (first, _) = run_on_pool(retire_idle_threads);
            let (second, _) = run_on_pool(|| ());
            let (third, _) = run_on_pool(|| ());
            assert_ne!(first, second, "the changed thread is not reused");
            assert_eq!(second, third, "an unchanged thread is reused");
        })
        .join()
        .expect("the owner thread finishes");
    }

    #[test]
    fn a_thread_running_during_a_retirement_does_not_return() {
        std::thread::spawn(|| {
            let (sender, receiver) = mpsc::sync_channel(1);
            let thread = start(
                STACK,
                || std::thread::current().id(),
                move |report| {
                    let _ = sender.send(report);
                },
            )
            .expect("a worker thread starts");
            retire_idle_threads();
            let first = receiver.recv().expect("the worker delivers").expect("the worker succeeds");
            release(thread);
            let (second, _) = run_on_pool(|| ());
            assert_ne!(first, second, "a thread started before the retirement is not reused");
        })
        .join()
        .expect("the owner thread finishes");
    }
}
