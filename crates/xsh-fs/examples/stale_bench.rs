//! Times the stale-tree check of PATH, which must belong to the caller, with WORKERS threads.

use std::num::NonZeroUsize;
use xsh_fs::stale::{Requirements, is_stale};

fn main() {
    let arguments = std::env::args_os().skip(1).collect::<Vec<_>>();
    let [root, workers] = arguments.as_slice() else {
        panic!("usage: stale_bench PATH WORKERS");
    };
    let workers = workers.to_str().and_then(|workers| workers.parse::<NonZeroUsize>().ok()).expect("WORKERS is a positive number");
    let requirements = Requirements { owner: rustix::process::getuid().as_raw(), before: i64::MAX };
    let started = std::time::Instant::now();
    let stale = is_stale(root.as_ref(), requirements, workers, || false, |name| name == b".git").expect("the tree is readable");
    println!("{stale} {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
}
