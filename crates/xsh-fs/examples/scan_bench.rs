//! Scans PATH into an index ROUNDS times and prints the cost of each round as CSV.

use xsh_fs::scan::{ScanExclusions, open_root, scan_tree};
use xsh_fs::tree::Tree;

fn scan(root: &std::path::Path) -> Tree {
    let anchor = open_root(root).expect("the root opens");
    scan_tree(anchor, ScanExclusions::default(), &std::sync::Arc::default()).expect("the scan completes").tree
}

fn cpu_milliseconds() -> f64 {
    let time = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
    time.tv_sec as f64 * 1e3 + time.tv_nsec as f64 / 1e6
}

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let root = std::path::PathBuf::from(arguments.next().expect("usage: scan_bench PATH [ROUNDS]"));
    let rounds = arguments.next().map_or(1, |rounds| rounds.to_str().and_then(|rounds| rounds.parse().ok()).expect("ROUNDS is a number"));
    println!("wall_ms,cpu_ms,entries,apparent_bytes,allocated_bytes");
    for _ in 0..rounds {
        let before = cpu_milliseconds();
        let started = std::time::Instant::now();
        let tree = scan(&root);
        let wall = started.elapsed().as_secs_f64() * 1e3;
        let cpu = cpu_milliseconds() - before;
        let record = tree.record(tree.root()).expect("the root is indexed");
        println!(
            "{wall:.1},{cpu:.1},{},{},{}",
            record.descendant_entries,
            record.apparent_bytes,
            record.allocated_bytes
        );
    }
}
