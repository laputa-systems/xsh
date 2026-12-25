use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::process::ExitCode;
use xsh::product_allocator::Allocator;

#[path = "xsh.rs"]
mod app;
#[path = "../../crates/xshi/src/xshi.rs"]
mod xshi;

#[global_allocator]
static ALLOC: Allocator = Allocator;

fn main() -> ExitCode {
    if names_the_shell(std::env::args_os().next().as_deref()) {
        xshi::app::main()
    } else {
        app::main()
    }
}

/// Whether the program was started as the interactive shell: `xshi`, `sh`, or a
/// downloaded `xshi-TAG-TARGET` release asset. Login programs put a dash before
/// the name or path. Every other name is `xsh`.
fn names_the_shell(argv0: Option<&OsStr>) -> bool {
    let argv0 = argv0.map_or(&b""[..], OsStr::as_bytes);
    let path = argv0.strip_prefix(b"-").unwrap_or(argv0);
    let name = path.rsplit(|byte| *byte == b'/').next().unwrap_or(path);
    matches!(name, b"xshi" | b"sh") || name.starts_with(b"xshi-")
}
