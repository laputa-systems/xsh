//! The filesystem engine: parallel traversal, into a compact tree index or as pruned discovery,
//! a check that a tree is stale, and parallel removal.

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
compile_error!("xsh-fs supports Linux and macOS");

pub mod discover;
pub mod identity;
pub mod planned;
mod pool;
pub mod remove;
pub mod scan;
pub mod stale;
pub mod tree;
