use std::alloc::{GlobalAlloc, Layout};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::ptr::NonNull;
use std::time::{Duration, Instant};

const CHILD: &str = "XSH_ALLOCATOR_QUALIFICATION_CHILD";
const TEST: &str = "allocator_qualification::paired_ordinary_allocations";
const BUDGET: libc::rlim_t = 3 << 30;
const MARKER: &str = "allocator-qualification ";

struct Block<'a, A: GlobalAlloc> {
    allocator: &'a A,
    ptr: NonNull<u8>,
    layout: Layout,
}

impl<A: GlobalAlloc> Drop for Block<'_, A> {
    fn drop(&mut self) {
        // SAFETY: this owner holds the allocation made with this allocator and layout.
        unsafe { self.allocator.dealloc(self.ptr.as_ptr(), self.layout) };
    }
}

fn allocate<A: GlobalAlloc>(allocator: &A, layout: Layout) -> Option<Block<'_, A>> {
    // SAFETY: both call sites construct nonempty, valid layouts.
    let ptr = NonNull::new(unsafe { allocator.alloc_zeroed(layout) })?;
    Some(Block {
        allocator,
        ptr,
        layout,
    })
}

fn budget() -> Option<libc::rlim_t> {
    let mut limits = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: getrlimit receives a writable limit structure.
    if unsafe { libc::getrlimit(libc::RLIMIT_AS, &mut limits) } != 0 || limits.rlim_cur < BUDGET {
        return None;
    }
    limits.rlim_cur = BUDGET;
    // SAFETY: setrlimit receives a readable structure. Only this child's soft limit changes.
    (unsafe { libc::setrlimit(libc::RLIMIT_AS, &limits) } == 0).then_some(limits.rlim_cur)
}

fn field(path: &Path, key: &str) -> String {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.strip_prefix(key)?
                    .split_whitespace()
                    .next()?
                    .parse::<usize>()
                    .ok()
            })
        })
        .map_or_else(|| "unavailable".into(), |value| value.to_string())
}

fn report(backend: &str, phase: &str, page: usize, ok: bool) {
    let rollup = Path::new("/proc/self/smaps_rollup");
    println!(
        "{MARKER}backend={backend} phase={phase} page_bytes={page} ok={ok} rss_kib={}",
        field(rollup, "Rss:")
    );
    if backend == "candidate" {
        let stats = xsh_allocator::qualification::snapshot();
        for (name, counts) in ["arena", "aligned", "metadata"].into_iter().zip(stats) {
            println!(
                "{MARKER}backend={backend} phase={phase} stage={name} ok_count={} error_count={}",
                counts.succeeded, counts.failed
            );
        }
    } else {
        println!("{MARKER}backend={backend} phase={phase} stages=unavailable");
    }
}

fn child<A: GlobalAlloc>(backend: &str, allocator: A) {
    assert!(
        budget().is_some(),
        "qualification child needs its ordinary address-space budget"
    );
    // SAFETY: this Linux auxiliary-vector query takes no pointer.
    let page = unsafe { libc::getauxval(libc::AT_PAGESZ) } as usize;
    assert!(page.is_power_of_two());

    // Do the aligned allocation before the arena can satisfy it from its existing spans.
    let aligned_layout = Layout::from_size_align(256, 128 << 10).unwrap();
    let aligned = allocate(&allocator, aligned_layout);
    let aligned_ok = aligned.as_ref().is_some_and(|block| {
        block
            .ptr
            .as_ptr()
            .addr()
            .is_multiple_of(aligned_layout.align())
    });
    report(backend, "aligned", page, aligned_ok);
    assert!(aligned_ok, "ordinary aligned allocation failed");
    drop(aligned);

    let layout = Layout::from_size_align(256, 16).unwrap();
    let blocks: Vec<_> = (0..256)
        .filter_map(|_| allocate(&allocator, layout))
        .collect();
    let ordinary_ok = blocks.len() == 256
        && blocks.iter().all(|block| {
            // SAFETY: the initialized allocation stays owned by block for these accesses.
            unsafe {
                let bytes = std::slice::from_raw_parts_mut(block.ptr.as_ptr(), layout.size());
                let zeroed = bytes.iter().all(|&b| b == 0);
                bytes.fill(42);
                zeroed && bytes.iter().all(|&b| b == 42)
            }
        });
    report(backend, "holding", page, ordinary_ok);
    assert!(ordinary_ok, "ordinary small allocation batch failed");
    if backend == "candidate" {
        let stages = xsh_allocator::qualification::snapshot();
        assert!(
            stages.iter().all(|s| s.succeeded > 0 && s.failed == 0),
            "the normal candidate probe must observe all three stages without failure"
        );
    }
    drop(blocks);
}

fn run_child(command: &mut Command) -> Output {
    // Output is a fixed number of short rows. Keep diagnostics private and
    // enforce a short deadline even if an allocator stops returning.
    let mut process = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("launch qualification child");
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        match process.try_wait() {
            Ok(Some(_)) => {
                return process
                    .wait_with_output()
                    .expect("read qualification output");
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = process.kill();
                let _ = process.wait();
                panic!("qualification child did not finish within its deadline");
            }
        }
    }
}

#[test]
fn paired_ordinary_allocations() {
    match std::env::var(CHILD).ok().as_deref() {
        Some("mimalloc") => return child("mimalloc", mimalloc::MiMalloc),
        Some("candidate") => return child("candidate", xsh_allocator::Global),
        Some(_) => panic!("unknown qualification child"),
        None => {}
    }
    for backend in ["mimalloc", "candidate"] {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", TEST, "--nocapture"])
            .env(CHILD, backend)
            .env_remove("LD_PRELOAD")
            .env("RUST_BACKTRACE", "0");
        for (key, _) in std::env::vars_os() {
            if key
                .to_str()
                .is_some_and(|name| name.to_ascii_uppercase().starts_with("MIMALLOC_"))
            {
                command.env_remove(key);
            }
        }
        if backend == "mimalloc" {
            command.env("MIMALLOC_ARENA_EAGER_COMMIT", "0");
        }
        let result = run_child(&mut command);
        let output = String::from_utf8_lossy(&result.stdout);
        let mut rows = 0;
        for line in output.lines().filter(|line| line.starts_with(MARKER)) {
            // Direct output leaves these rows visible in the standard libtest run.
            writeln!(std::io::stdout().lock(), "{line}").expect("write qualification row");
            rows += 1;
        }
        assert!(
            result.status.success(),
            "{backend} qualification child failed"
        );
        assert_eq!(rows, if backend == "candidate" { 8 } else { 4 });
    }
}
