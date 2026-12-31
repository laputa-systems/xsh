//! The executable of one XSH program: it carries the program and the functions compiled from it.
//!
//! `XSH_NATIVE_PROGRAM` names the directory that `native-lex package` wrote.

#![recursion_limit = "256"]

#[allow(dead_code)]
#[path = "../../src/entrypoints/xsh.rs"]
mod app;

#[allow(clippy::all, clippy::pedantic, unused)]
mod compiled {
    include!(concat!(env!("XSH_NATIVE_PROGRAM"), "/compiled.rs"));
}

use std::process::ExitCode;
use xsh::execution::script::on_preparation_stack;
use xsh::native_program::Embedded;

// Allocation attribution in `xsht-native-profile/1` is observed by the counting allocator; it
// costs one load per allocation until the native profiler turns it on.
#[global_allocator]
static ALLOCATOR: xsh::mem_track::CountingAllocator<xsh::product_allocator::Allocator> =
    xsh::mem_track::CountingAllocator::new(xsh::product_allocator::Allocator);

const PROGRAM: Embedded<compiled::Image> = Embedded {
    image: include_bytes!(concat!(env!("XSH_NATIVE_PROGRAM"), "/image")),
    image_digest: compiled::EMBEDDED_IMAGE_DIGEST,
    proof: include_bytes!(concat!(env!("XSH_NATIVE_PROGRAM"), "/proof")),
    proof_digest: compiled::EMBEDDED_PROOF_DIGEST,
    proof_identity: compiled::EMBEDDED_PROOF_IDENTITY,
    sources: include_bytes!(concat!(env!("XSH_NATIVE_PROGRAM"), "/sources")),
    constants: compiled::Image::new,
    natives: compiled::NATIVE,
};

fn main() -> ExitCode { app::as_process(|args| app::finish(on_preparation_stack(move || PROGRAM.run(args)))) }
