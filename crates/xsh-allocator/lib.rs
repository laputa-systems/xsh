//! A bitmap-based Rust allocator extracted from Bun. See `README.md` for its design.
#![no_std]
#![deny(unsafe_code)]
#![cfg_attr(bun_asan, feature(sanitize))]
#![feature(thread_local)]

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
compile_error!("xsh-allocator supports Linux and macOS");

mod arena;
#[forbid(unsafe_code)]
mod bitmap;
#[forbid(unsafe_code)]
mod bits;
#[allow(unsafe_code)]
mod block;
#[allow(unsafe_code)]
#[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
mod capi;
#[allow(unsafe_code)]
mod cell;
#[forbid(unsafe_code)]
mod class;
#[allow(unsafe_code)]
mod cpu;
#[forbid(unsafe_code)]
mod free;
#[allow(unsafe_code)]
mod global;
mod heap;
#[forbid(unsafe_code)]
mod huge;
#[forbid(unsafe_code)]
mod inbox;
#[forbid(unsafe_code)]
mod list;
#[forbid(unsafe_code)]
mod lock;
#[forbid(unsafe_code)]
mod map;
#[allow(unsafe_code)]
mod meta;
#[forbid(unsafe_code)]
mod options;
#[forbid(unsafe_code)]
mod orphans;
#[allow(unsafe_code)]
mod os;
mod page;
#[forbid(unsafe_code)]
mod profile;
#[forbid(unsafe_code)]
mod report;
#[forbid(unsafe_code)]
mod run;
#[forbid(unsafe_code)]
mod sample;
#[forbid(unsafe_code)]
mod scavenger;
#[forbid(unsafe_code)]
mod shard;
#[forbid(unsafe_code)]
mod slab;
mod spares;
#[forbid(unsafe_code)]
mod stats;
mod sweep;
#[forbid(unsafe_code)]
mod thread;

#[doc(hidden)]
pub use capi::*;
pub use global::Global;
#[doc(hidden)]
pub use options::Opt;
