//! Runs `sweep`'s cache and repository discovery below PATH and prints the matches or the cost.

use std::num::NonZeroUsize;
use std::os::unix::ffi::OsStrExt;
use std::sync::Mutex;
use xsh_fs::discover::{Candidate, Options, Verdict, discover};

const CACHES: [(&[u8], &[u8]); 8] = [
    (b"node_modules", b"node_modules"),
    (b".mypy_cache", b"mypy_cache"),
    (b".pytest_cache", b"pytest_cache"),
    (b".ruff_cache", b"ruff_cache"),
    (b".zig-cache", b"zig-cache"),
    (b"zig-cache", b"legacy-zig-cache"),
    (b".parcel-cache", b"parcel-cache"),
    (b"target", b"cargo-target"),
];
const PRIVATE: [&[u8]; 7] = [b"Library", b"Desktop", b"Documents", b"Downloads", b"Movies", b"Music", b"Pictures"];

fn staged(name: &[u8]) -> bool {
    CACHES.iter().any(|(_, stem)| {
        name.strip_prefix(b".")
            .and_then(|rest| rest.strip_prefix(*stem))
            .and_then(|rest| rest.strip_prefix(b"-sweep-"))
            .is_some_and(|hex| hex.len() == 16 && hex.iter().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')))
    })
}

fn judge(candidate: &Candidate<'_>) -> Verdict {
    let name = candidate.name;
    let wanted = matches!(name, b".git" | b"HEAD") || CACHES.iter().any(|(cache, _)| *cache == name);
    if wanted || staged(name) {
        Verdict::Report
    } else if (name.starts_with(b".") && name != b".work") || (candidate.is_top_level() && PRIVATE.contains(&name)) {
        Verdict::Skip
    } else {
        Verdict::Enter
    }
}

fn main() {
    let arguments = std::env::args_os().skip(1).collect::<Vec<_>>();
    let [root, workers, output] = arguments.as_slice() else {
        panic!("usage: discover_bench PATH WORKERS paths|cost");
    };
    let workers = workers.to_str().and_then(|workers| workers.parse::<NonZeroUsize>().ok()).expect("WORKERS is a positive number");
    let found = Mutex::new(Vec::new());
    let started = std::time::Instant::now();
    let summary = discover(
        root.as_ref(),
        Options { workers, one_file_system: true },
        || false,
        judge,
        |entry| found.lock().expect("no worker panicked").push(entry.path),
    )
    .expect("the root is readable");
    let wall = started.elapsed().as_secs_f64();
    let cpu = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
    let mut found = found.into_inner().expect("no worker panicked");
    if output == "paths" {
        use std::io::Write;
        found.sort_unstable();
        let mut stdout = std::io::stdout().lock();
        for path in found {
            stdout.write_all(path.as_os_str().as_bytes()).and_then(|()| stdout.write_all(b"\0")).expect("stdout accepts output");
        }
        return;
    }
    println!(
        "wall {wall:.2} cpu {:.2} entries {} directories {} unread {} found {}",
        cpu.tv_sec as f64 + cpu.tv_nsec as f64 / 1e9,
        summary.entries,
        summary.directories,
        summary.unread.len(),
        found.len()
    );
}
