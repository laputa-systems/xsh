//! The calling thread's record, or `NOT_STARTED`.

use crate::thread::{NOT_STARTED, Thread};

cfg_select! {
    target_os = "android" => {
        /// A thread local is emulated here, and its first use calls `malloc`.
        #[inline(always)]
        pub(crate) fn get() -> &'static Thread {
            let Some(key) = super::exit_key() else {
                return &NOT_STARTED;
            };
            // SAFETY: the key's value is null or a `&'static Thread`.
            unsafe { libc::pthread_getspecific(key).cast::<Thread>().as_ref() }
                .unwrap_or(&NOT_STARTED)
        }

        pub(crate) fn set(thread: &'static Thread) {
            super::call_at_thread_exit(thread);
        }
    }
    _ => {
        #[thread_local]
        static CURRENT: core::cell::Cell<&'static Thread> = core::cell::Cell::new(&NOT_STARTED);

        #[inline(always)]
        pub(crate) fn get() -> &'static Thread {
            CURRENT.get()
        }

        pub(crate) fn set(thread: &'static Thread) {
            CURRENT.set(thread);
        }
    }
}
