use std::process::ExitCode;
use xsh::product_allocator::Allocator;

#[path = "xsh.rs"]
mod app;

#[global_allocator]
static ALLOC: Allocator = Allocator;

fn main() -> ExitCode {
    app::main()
}
