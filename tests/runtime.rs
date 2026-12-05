macro_rules! cargo_env {
    ("CARGO_BIN_EXE_xsht") => {
        crate::runtime::common::workspace_binary("xsht")
    };
    ("CARGO_MANIFEST_DIR") => {
        env!("CARGO_MANIFEST_DIR")
    };
    ($name:literal) => {
        crate::test_binary::checked(env!($name))
    };
}

#[path = "runtime/collections.rs"]
mod collections;
#[path = "runtime/common.rs"]
mod common;
#[path = "runtime/coverage.rs"]
mod coverage;
// The interactive runtime tests were removed together with the xshi
// implementation (crates/xshi is now a buildable stub; see its lib.rs).
#[path = "runtime/linux.rs"]
mod linux;
#[path = "runtime/modules.rs"]
mod modules;
#[path = "runtime/module_resolution.rs"]
mod module_resolution;
#[path = "runtime/os.rs"]
mod os;
#[path = "runtime/unix_connect_stream.rs"]
mod unix_connect_stream;
#[path = "runtime/poll_fds.rs"]
mod poll_fds;
#[path = "runtime/prepared_cache.rs"]
mod prepared_cache;
#[path = "runtime/process.rs"]
mod process;
#[path = "runtime/root_install.rs"]
mod root_install;
#[path = "runtime/run.rs"]
mod run;
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "runtime/signal_storm.rs"]
mod signal_storm;
#[path = "runtime/stack_depth.rs"]
mod stack_depth;
#[path = "runtime/streams.rs"]
mod streams;
#[path = "runtime/syslog_boottime.rs"]
mod syslog_boottime;
#[cfg(target_os = "linux")]
#[path = "runtime/syslog_recvfrom.rs"]
mod syslog_recvfrom;
#[path = "runtime/unix.rs"]
mod unix;
