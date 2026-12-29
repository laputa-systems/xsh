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

#[cfg(target_os = "linux")]
#[global_allocator]
static ALLOCATOR: xsh::product_allocator::Allocator = xsh::product_allocator::Allocator;

const PROGRAM: Embedded<compiled::Image> = Embedded {
    image: include_bytes!(concat!(env!("XSH_NATIVE_PROGRAM"), "/image")),
    sources: include_bytes!(concat!(env!("XSH_NATIVE_PROGRAM"), "/sources")),
    constants: compiled::Image::new,
    natives: compiled::NATIVE,
};

fn main() -> ExitCode { app::as_process(|args| app::finish(on_preparation_stack(move || PROGRAM.run(args)))) }
