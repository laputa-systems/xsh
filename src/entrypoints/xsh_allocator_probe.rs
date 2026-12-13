//! Disposable second product link for the private allocator comparison.
#[cfg(target_os = "linux")]
#[path = "xsh.rs"]
mod app;
#[cfg(target_os = "linux")]
mod allocator_product_probe;

#[cfg(target_os = "linux")]
#[global_allocator]
static ALLOC: xsh_allocator::Global = xsh_allocator::Global;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    let result = app::main();
    if let Some(page) = allocator_product_probe::enabled_page() {
        let (configured, overcommit) = xsh_allocator::product_probe::policy();
        allocator_product_probe::header(format_args!(
            "allocator-product backend=xsh-allocator page_bytes={page} arena_eager_option={configured} overcommit_allowed={overcommit}\n"
        ));
        for (stage, ok, failed) in xsh_allocator::product_probe::snapshot() {
            allocator_product_probe::stage(stage, ok, failed);
        }
    }
    result
}

#[cfg(not(target_os = "linux"))]
fn main() {}
