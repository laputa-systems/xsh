//! The filesystem engine: parallel traversal, into a compact tree index or as pruned discovery.

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
compile_error!("xsh-fs supports Linux and macOS");

pub mod discover;
pub mod identity;
pub mod scan;
pub mod tree;
