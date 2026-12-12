//! In a program of its own: a fork waits only for the exchanging threads it can pause,
//! and other tests running beside it would keep changing what the child inherits.
#![cfg(all(unix, not(miri)))]

use core::sync::atomic::Ordering::SeqCst;
use std::thread;

use xsh_allocator::*;

#[allow(dead_code, reason = "each test program uses part of the shared helpers")]
mod support;
use support::*;

#[test]
fn a_forked_child_can_use_what_other_threads_were_using() {
    // The first allocation of the process registers the fork handlers.
    free(mi_malloc(8));
    let slots = slots();
    thread::scope(|scope| {
        let others = scope.spawn(|| exchange_on_threads(mi_heap_main(), &slots));
        for seed in (0..20).take_while(|_| !others.is_finished()) {
            let mut status = -1;
            if cfg!(target_os = "macos") {
                PAUSED.store(true, SeqCst);
                while STEPPING.load(SeqCst) != 0 {
                    thread::yield_now();
                }
            }
            // SAFETY: the child only uses the allocator, and exits without unwinding.
            unsafe {
                let child = libc::fork();
                PAUSED.store(false, SeqCst);
                if child == 0 {
                    libc::alarm(60);
                    let result = std::panic::catch_unwind(|| {
                        exchange(mi_heap_main(), &slots, seed, 1000)
                    });
                    libc::_exit(result.is_err().into());
                }
                libc::waitpid(child, &raw mut status, 0);
            }
            assert_eq!(status, 0);
        }
    });
    free_all(slots);
}
