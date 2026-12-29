use crate::error::{Error, Result};
use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const GIB: u64 = 1 << 30;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub total_output: u64,
    pub entry_output: u64,
    pub entries: u64,
    pub index_bytes: u64,
    pub workspace_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            total_output: 256 * GIB,
            entry_output: 64 * GIB,
            entries: 4_194_304,
            index_bytes: 256 << 20,
            workspace_bytes: GIB,
        }
    }
}

type CancelFn = dyn Fn() -> bool + Send + Sync;

pub struct Budget {
    limits: Limits,
    total_output: AtomicU64,
    index_bytes: AtomicU64,
    entries: AtomicU64,
    cancel: Box<CancelFn>,
}

impl Budget {
    pub fn new(limits: Limits, cancel: impl Fn() -> bool + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            limits,
            total_output: AtomicU64::new(0),
            index_bytes: AtomicU64::new(0),
            entries: AtomicU64::new(0),
            cancel: Box::new(cancel),
        })
    }

    pub fn uncancelable(limits: Limits) -> Arc<Self> {
        Self::new(limits, || false)
    }

    pub const fn limits(&self) -> &Limits {
        &self.limits
    }

    pub fn total_output(&self) -> u64 {
        self.total_output.load(Ordering::Relaxed)
    }

    pub fn checkpoint(&self) -> Result<()> {
        if (self.cancel)() {
            Err(Error::canceled())
        } else {
            Ok(())
        }
    }

    pub fn output_allowance(&self) -> u64 {
        self.limits
            .total_output
            .saturating_sub(self.total_output.load(Ordering::Relaxed))
    }

    pub fn charge_output(&self, bytes: u64) -> Result<()> {
        if !charge(&self.total_output, self.limits.total_output, bytes) {
            return Err(Error::limit(format!(
                "decoded output exceeds {} bytes",
                self.limits.total_output
            )));
        }
        Ok(())
    }

    pub fn charge_index(&self, bytes: u64) -> Result<()> {
        if !charge(&self.index_bytes, self.limits.index_bytes, bytes) {
            return Err(Error::limit(format!(
                "entry metadata exceeds {} bytes",
                self.limits.index_bytes
            )));
        }
        Ok(())
    }

    pub fn release_index(&self, bytes: u64) {
        self.index_bytes.fetch_sub(bytes, Ordering::Relaxed);
    }

    pub fn count_entry(&self) -> Result<()> {
        let total = self.entries.fetch_add(1, Ordering::Relaxed) + 1;
        if total > self.limits.entries {
            return Err(Error::limit(format!(
                "archive has more than {} entries",
                self.limits.entries
            )));
        }
        Ok(())
    }

    pub fn declare_entry_size(&self, size: u64) -> Result<()> {
        if size > self.limits.entry_output {
            return Err(Error::limit(format!(
                "entry declares {size} bytes, over the {} byte entry limit",
                self.limits.entry_output
            )));
        }
        Ok(())
    }
}

fn charge(counter: &AtomicU64, limit: u64, bytes: u64) -> bool {
    let mut previous = counter.load(Ordering::Relaxed);
    loop {
        let next = previous.checked_add(bytes);
        // Account for rejected debits too: Metered has already consumed the bytes.
        // Saturate the stored spent count, but reject an unrepresentable total.
        match counter.compare_exchange_weak(
            previous,
            next.unwrap_or(u64::MAX),
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => return next.is_some_and(|spent| spent <= limit),
            Err(current) => previous = current,
        }
    }
}

pub struct Metered<R> {
    inner: R,
    budget: Arc<Budget>,
}

impl<R> Metered<R> {
    pub fn new(inner: R, budget: Arc<Budget>) -> Self {
        Self { inner, budget }
    }
}

impl<R: Read> Read for Metered<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.budget.checkpoint()?;
        let allowance = self.budget.output_allowance().saturating_add(1);
        let want = usize::try_from(allowance).map_or(buffer.len(), |allowed| allowed.min(buffer.len()));
        let count = self.inner.read(&mut buffer[..want])?;
        self.budget.charge_output(count as u64)?;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;
    use std::sync::Barrier;
    use std::thread;

    #[test]
    fn failed_output_charge_accounts_for_bytes() {
        let budget = Budget::uncancelable(Limits { total_output: 5, ..Limits::default() });
        budget.charge_output(2).unwrap();
        assert_eq!(budget.output_allowance(), 3);

        let error = budget.charge_output(4).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Limit);
        assert_eq!(error.message(), "decoded output exceeds 5 bytes");
        assert_eq!(budget.total_output(), 6);
        assert_eq!(budget.output_allowance(), 0);
        assert_eq!(budget.charge_output(0).unwrap_err().kind(), ErrorKind::Limit);
    }

    #[test]
    fn metered_read_distinguishes_exact_limit_eof_from_extra_output() {
        let limits = Limits { total_output: 1, ..Limits::default() };
        let budget = Budget::uncancelable(limits);
        let mut reader = Metered::new(&b"a"[..], Arc::clone(&budget));
        let mut buffer = [0; 2];
        assert_eq!(reader.read(&mut buffer).unwrap(), 1);
        assert_eq!(reader.read(&mut buffer).unwrap(), 0);
        assert_eq!(budget.total_output(), 1);

        let budget = Budget::uncancelable(limits);
        let mut reader = Metered::new(&b"ab"[..], Arc::clone(&budget));
        assert_eq!(Error::from_read(&reader.read(&mut buffer).unwrap_err()).kind(), ErrorKind::Limit);
        assert_eq!(budget.total_output(), 2);
    }

    #[test]
    fn released_index_capacity_can_be_reused() {
        let budget = Budget::uncancelable(Limits { index_bytes: 3, ..Limits::default() });
        budget.charge_index(2).unwrap();
        budget.release_index(2);
        budget.charge_index(3).unwrap();
        let error = budget.charge_index(1).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Limit);
        assert_eq!(error.message(), "entry metadata exceeds 3 bytes");
        assert_eq!(budget.index_bytes.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn shared_budget_charges_each_counter_once_per_caller() {
        const CALLERS: usize = 4;
        let budget =
            Budget::uncancelable(Limits { total_output: 2, index_bytes: 2, ..Limits::default() });
        let barrier = Barrier::new(CALLERS);
        let (mut outputs, mut indexes) = (0, 0);
        thread::scope(|scope| {
            let mut threads = Vec::new();
            for _ in 0..CALLERS {
                let budget = Arc::clone(&budget);
                let barrier = &barrier;
                threads.push(scope.spawn(move || {
                    barrier.wait();
                    (budget.charge_output(1), budget.charge_index(1))
                }));
            }
            for thread in threads {
                let (output, index) = thread.join().unwrap();
                for (result, successes) in [(output, &mut outputs), (index, &mut indexes)] {
                    match result {
                        Ok(()) => *successes += 1,
                        Err(error) => assert_eq!(error.kind(), ErrorKind::Limit),
                    }
                }
            }
        });
        assert_eq!((outputs, indexes), (2, 2));
        assert_eq!(budget.total_output(), 4);
        assert_eq!(budget.index_bytes.load(Ordering::Relaxed), 4);
    }
}
