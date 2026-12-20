//! Compares tree removal with the host's `rm -rf` on synthetic trees made in the current directory.
//! Usage: remove_bench flat|wide|deep|mixed ENTRIES ROUNDS

use rustix::time::{ClockId, clock_gettime};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

fn layout(shape: &str, entries: usize) -> Vec<(PathBuf, usize)> {
    match shape {
        "flat" => vec![("d".into(), entries)],
        "wide" => {
            let directories = entries.isqrt();
            (0..directories).map(|index| (format!("d{index}").into(), entries / directories)).collect()
        }
        "deep" => (0..entries / 1000)
            .flat_map(|chain| {
                let mut path = PathBuf::from(format!("c{chain}"));
                (0..100).map(move |level| {
                    path.push(format!("l{level}"));
                    (path.clone(), 9)
                })
            })
            .collect(),
        "mixed" => {
            let mut left = entries;
            let mut directories = Vec::new();
            while left > 0 {
                let index = directories.len();
                let size = match index % 20 {
                    0 => 2000,
                    1..=4 => 150,
                    5..=10 => 20,
                    _ => 2,
                };
                directories.push((format!("a{}/b{}/c{index}", index % 7, index % 31).into(), size.min(left)));
                left -= size.min(left);
            }
            directories
        }
        _ => panic!("unknown shape {shape}"),
    }
}

fn create(root: &Path, directories: &[(PathBuf, usize)]) {
    for (directory, files) in directories {
        let directory = root.join(directory);
        fs::create_dir_all(&directory).expect("the current directory is writable");
        for file in 0..*files {
            fs::write(directory.join(format!("f{file:07}")), b"0123456789abcdef").expect("the disk has space");
        }
    }
}

fn cpu_seconds() -> f64 {
    let time = clock_gettime(ClockId::ProcessCPUTime);
    time.tv_sec as f64 + time.tv_nsec as f64 / 1e9
}

fn main() {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let [shape, entries, rounds] = arguments.as_slice() else {
        panic!("usage: remove_bench flat|wide|deep|mixed ENTRIES ROUNDS");
    };
    let directories = layout(shape, entries.parse().expect("ENTRIES is a number"));
    let root = PathBuf::from(format!("remove-bench-{}", std::process::id()));
    for round in 0..rounds.parse::<usize>().expect("ROUNDS is a number") {
        let mut walls = [0.0; 2];
        let mut cpu = 0.0;
        for arm in [round % 2, 1 - round % 2] {
            create(&root, &directories);
            rustix::fs::sync();
            let before = cpu_seconds();
            let started = Instant::now();
            if arm == 0 {
                xsh_fs::remove::remove_tree(&root).expect("the tree is removable");
                cpu = cpu_seconds() - before;
            } else {
                assert!(Command::new("/bin/rm").arg("-rf").arg(&root).status().expect("rm starts").success());
            }
            walls[arm] = started.elapsed().as_secs_f64();
            assert!(!root.exists());
        }
        println!("{shape} xsh {:.4} rm {:.4} ratio {:.2} xsh-cpu {cpu:.4}", walls[0], walls[1], walls[0] / walls[1]);
    }
}
