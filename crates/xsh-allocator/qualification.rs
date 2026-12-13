//! Temporary qualification counters. This feature is not part of the allocator API.
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub(crate) const ARENA: usize = 0;
pub(crate) const ALIGNED: usize = 1;
pub(crate) const METADATA: usize = 2;

#[derive(Clone, Copy)]
pub struct Stage {
    pub succeeded: usize,
    pub failed: usize,
    pub bytes: usize,
}

struct Counters {
    succeeded: AtomicUsize,
    failed: AtomicUsize,
    bytes: AtomicUsize,
}

static STAGES: [Counters; 3] = [const {
    Counters {
        succeeded: AtomicUsize::new(0),
        failed: AtomicUsize::new(0),
        bytes: AtomicUsize::new(0),
    }
}; 3];

pub(crate) fn record(stage: usize, bytes: usize, success: bool) {
    let c = &STAGES[stage];
    if success {
        c.succeeded.fetch_add(1, Relaxed);
        c.bytes.fetch_add(bytes, Relaxed);
    } else {
        c.failed.fetch_add(1, Relaxed);
    }
}

pub fn snapshot() -> [Stage; 3] {
    core::array::from_fn(|i| {
        let c = &STAGES[i];
        Stage {
            succeeded: c.succeeded.load(Relaxed),
            failed: c.failed.load(Relaxed),
            bytes: c.bytes.load(Relaxed),
        }
    })
}
