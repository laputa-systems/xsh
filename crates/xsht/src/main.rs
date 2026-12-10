use std::process::ExitCode;
use xsh::mem_track::CountingAllocator;
use xsh::product_allocator::Allocator;

// The statistics commands report allocation traffic, which only the global
// allocator can observe, so the counter wraps the allocator every command
// uses. It stays off until one of those commands turns it on.
#[global_allocator]
static ALLOC: CountingAllocator<Allocator> = CountingAllocator::new(Allocator);

fn main() -> ExitCode {
    xsh::execution::script::on_preparation_stack(xsht::app::main_with_stats)
}
