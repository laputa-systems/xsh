use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use super::Running;

const SCRIPT: &str = include_str!("allocator_product_lane.xsh");
const EXPECTED: &[u8] = b"api:8080=web,public|db:5432=storage\nrecords=128\n";
const STAGES: [&str; 10] = [
    "arena_reserve_eager", "arena_reserve_lazy", "arena_commit_speculative",
    "arena_commit_required", "arena_commit_required_retry", "arena_commit_emergency",
    "direct_map", "aligned_direct_map", "metadata_guarded", "metadata_spare",
];

fn number(text: &str, key: &str) -> usize {
    let value = text.strip_prefix(key).expect("diagnostic field");
    assert!(!value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()));
    value.parse().expect("bounded integer field")
}

fn observed(binary: &str, script: &Path, backend: &str, lazy: bool) -> usize {
    let scenario = if lazy { "lazy-control" } else { "default" };
    let mut command = Command::new(binary);
    command.arg(script)
        .current_dir(script.parent().unwrap())
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .env("XSH_PREPARED_CACHE", "off")
        .env("XSH_PRIVATE_ALLOCATOR_PROBE", "1")
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if lazy {
        command.env("MIMALLOC_ARENA_EAGER_COMMIT", "0");
    }
    let child = Running::spawn(&mut command).finish();
    assert!(child.status.success(), "{backend} failed the ordinary product workload");
    assert!(child.stdout == EXPECTED, "{backend} changed ordinary product output");
    let stderr = std::str::from_utf8(&child.stderr).expect("diagnostic encoding");
    let mut lines = stderr.lines();
    let header = lines.next().expect("product diagnostic header");
    let mut header_fields = header.split_ascii_whitespace();
    assert_eq!(header_fields.next(), Some("allocator-product"));
    assert_eq!(header_fields.next().and_then(|s| s.strip_prefix("backend=")), Some(backend));
    let page = number(header_fields.next().unwrap(), "page_bytes=");
    assert!(page.is_power_of_two());
    let option = number(header_fields.next().unwrap(), "arena_eager_option=");
    let policy = header_fields.next().unwrap();
    assert!(header_fields.next().is_none());

    let mut outcomes = BTreeMap::new();
    if backend == "mimalloc" {
        assert_eq!(option, 0);
        assert_eq!(policy, "stages=unavailable");
        assert!(lines.next().is_none());
    } else {
        assert_eq!(option, if lazy { 0 } else { 2 });
        let overcommit = match policy {
            "overcommit_allowed=true" => true,
            "overcommit_allowed=false" => false,
            _ => panic!("unexpected arena policy field"),
        };
        for line in lines {
            let mut fields = line.split_ascii_whitespace();
            assert_eq!(fields.next(), Some("allocator-product"));
            let stage = fields.next().unwrap().strip_prefix("stage=").unwrap();
            assert!(STAGES.contains(&stage), "unknown diagnostic stage");
            let ok = number(fields.next().unwrap(), "ok=");
            let failed = number(fields.next().unwrap(), "failed=");
            assert!(fields.next().is_none());
            assert!(outcomes.insert(stage, (ok, failed)).is_none());
        }
        assert_eq!(outcomes.len(), STAGES.len());
        let reservation = if !lazy && overcommit { "arena_reserve_eager" } else { "arena_reserve_lazy" };
        assert!(outcomes[reservation].0 > 0);
        assert!(outcomes["metadata_guarded"].0 > 0);
        if lazy {
            assert!(outcomes["arena_commit_speculative"].0 > 0);
        }
    }
    let mut log = std::io::stdout().lock();
    writeln!(log, "allocator-lane scenario={scenario} backend={backend} page_bytes={page} arena_eager_option={option} {policy}").unwrap();
    for (stage, (ok, failed)) in &outcomes {
        writeln!(log, "allocator-lane scenario={scenario} backend={backend} stage={stage} ok={ok} failed={failed}").unwrap();
    }
    assert!(outcomes.values().all(|&(_, failed)| failed == 0), "ordinary workload recorded an allocation failure");
    page
}

#[test]
fn matched_product_allocators() {
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("ordinary.xsh");
    std::fs::write(&script, SCRIPT).unwrap();
    for lazy in [false, true] {
        let baseline = observed(test_bin!("xsh"), &script, "mimalloc", lazy);
        let candidate = observed(test_bin!("xsh-allocator-probe"), &script, "xsh-allocator", lazy);
        assert_eq!(baseline, candidate);
    }
}
