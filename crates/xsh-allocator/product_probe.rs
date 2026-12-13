use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub(crate) const RESERVE_EAGER: usize = 0;
pub(crate) const RESERVE_LAZY: usize = 1;
pub(crate) const COMMIT_SPECULATIVE: usize = 2;
pub(crate) const COMMIT_REQUIRED: usize = 3;
pub(crate) const COMMIT_RETRY: usize = 4;
pub(crate) const COMMIT_EMERGENCY: usize = 5;
pub(crate) const DIRECT_NORMAL: usize = 6;
pub(crate) const DIRECT_ALIGNED: usize = 7;
pub(crate) const METADATA_GUARDED: usize = 8;
pub(crate) const METADATA_SPARE: usize = 9;

const LABELS: [&str; 10] = [
    "arena_reserve_eager", "arena_reserve_lazy", "arena_commit_speculative",
    "arena_commit_required", "arena_commit_required_retry", "arena_commit_emergency",
    "direct_map", "aligned_direct_map", "metadata_guarded", "metadata_spare",
];
static RESULTS: [[AtomicUsize; 2]; LABELS.len()] =
    [const { [const { AtomicUsize::new(0) }; 2] }; LABELS.len()];

pub(crate) fn record(stage: usize, ok: bool) {
    RESULTS[stage][usize::from(!ok)].fetch_add(1, Relaxed);
}

pub fn policy() -> (isize, bool) {
    (crate::options::Opt::ArenaEagerCommit.get(), crate::os::has_overcommit())
}

pub fn snapshot() -> [(&'static str, usize, usize); LABELS.len()] {
    core::array::from_fn(|i| (LABELS[i], RESULTS[i][0].load(Relaxed), RESULTS[i][1].load(Relaxed)))
}
