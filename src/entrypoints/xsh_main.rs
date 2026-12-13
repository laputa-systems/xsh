use std::process::ExitCode;
use xsh::product_allocator::Allocator;

#[path = "xsh.rs"]
mod app;

#[global_allocator]
static ALLOC: Allocator = Allocator;

#[cfg(all(target_os = "linux", feature = "allocator-product-probe", feature = "allocator-mimalloc", not(feature = "allocator-bun")))]
#[path = "allocator_product_probe.rs"]
mod allocator_product_probe;

fn main() -> ExitCode {
    let result = app::main();
    #[cfg(all(target_os = "linux", feature = "allocator-product-probe", feature = "allocator-mimalloc", not(feature = "allocator-bun")))]
    if let Some(page) = allocator_product_probe::enabled_page() {
        unsafe extern "C" {
            fn xsh_probe_mimalloc_arena_eager_commit() -> libc::c_long;
        }
        // SAFETY: the regular product's C shim queries one initialized option.
        let configured = unsafe { xsh_probe_mimalloc_arena_eager_commit() };
        allocator_product_probe::header(format_args!(
            "allocator-product backend=mimalloc page_bytes={page} arena_eager_option={configured} stages=unavailable\n"
        ));
    }
    result
}
