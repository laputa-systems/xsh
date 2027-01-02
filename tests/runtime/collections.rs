use super::common::*;

// `xsht runtime-stats` owns the counting allocator. The disk-backed fixture
// separates construction from read passes; subtracting one pass from seventeen
// isolates repeated reads at the same collection size.
fn read_scaling_allocations(collection: &str, fields: usize, passes: usize) -> (u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR")).join(format!(
        "tests/fixtures/runtime/{collection}-read-scaling.xsh"
    ));
    let stats = cargo_env!("CARGO_BIN_EXE_xsht");
    let report =
        temp_path(&format!("{collection}-read-scaling-{fields}-{passes}")).with_extension("json");
    let output = std::process::Command::new(stats)
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
        ])
        .env(
            format!("XSH_{}_READ_FIELDS", collection.to_uppercase()),
            fields.to_string(),
        )
        .env(
            format!("XSH_{}_READ_PASSES", collection.to_uppercase()),
            passes.to_string(),
        )
        .output()
        .expect("run xsht runtime-stats over the collection read fixture");
    assert!(
        output.status.success(),
        "{collection} fields={fields} passes={passes} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_text = std::fs::read_to_string(&report).expect("read runtime stats report");
    let report_json = json_parse(&report_text);
    let allocations = json_u64(json_field(
        json_field(&report_json, "execution"),
        "alloc_count",
    ));
    let _ = std::fs::remove_file(&report);
    (
        allocations,
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

/// Measure a complete accumulation with the counting allocator. The map
/// fixture uses zero read passes so the result covers construction only.
fn accumulation_traffic(collection: &str, size: usize) -> (u64, u64, String) {
    let fixture_name = match collection {
        "list" => "list-append-scaling",
        "map" => "map-read-scaling",
        _ => unreachable!("known accumulation fixture"),
    };
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/fixtures/runtime/{fixture_name}.xsh"));
    let report = temp_path(&format!("{collection}-accumulation-{size}")).with_extension("json");
    let mut command = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"));
    command.args([
        "runtime-stats",
        "--json",
        report.to_str().unwrap(),
        fixture.to_str().unwrap(),
    ]);
    match collection {
        "list" => {
            command.env("XSH_LIST_APPEND_SIZE", size.to_string());
        }
        "map" => {
            command
                .env("XSH_MAP_READ_FIELDS", size.to_string())
                .env("XSH_MAP_READ_PASSES", "0");
        }
        _ => unreachable!("known accumulation fixture"),
    }
    let output = command.output().expect("run accumulation fixture");
    assert!(
        output.status.success(),
        "{collection} size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_text = std::fs::read_to_string(&report).expect("read runtime stats report");
    let report_json = json_parse(&report_text);
    let execution = json_field(&report_json, "execution");
    let allocation_count = json_u64(json_field(execution, "alloc_count"));
    let allocated_bytes = json_u64(json_field(execution, "alloc_bytes"));
    let _ = std::fs::remove_file(&report);
    (
        allocation_count,
        allocated_bytes,
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

fn stage_construction_traffic(named: bool, filler_functions: usize) -> (u64, String) {
    let mut source = String::new();
    for index in 0..filler_functions {
        source.push_str(&format!(
            "pure unused_{index}(value: Int) -> Int {{ value + 1 }}\n"
        ));
    }
    source.push_str("pure increment(item: Int) -> Int { item + 1 }\n");
    if named {
        source.push_str("let values = [1, 2] |> map(block: increment)\n");
    } else {
        source.push_str("let values = [1, 2] |> map { |item| item + 1 }\n");
    }
    source.push_str("print values[0] values[1]\n");

    let script = write_temp_script(
        &format!("stage-construction-{named}-{filler_functions}"),
        &source,
    );
    let report = temp_path(&format!("stage-construction-{named}-{filler_functions}"))
        .with_extension("json");
    let stats_binary = std::env::var_os("CARGO_BIN_EXE_xsht")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(cargo_env!("CARGO_BIN_EXE_xsht")));
    let output = Command::new(stats_binary)
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            script.to_str().unwrap(),
        ])
        .output()
        .expect("run xsht runtime-stats over the stage fixture");
    assert!(
        output.status.success(),
        "named={named} filler_functions={filler_functions} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_text = std::fs::read_to_string(&report).expect("read runtime stats report");
    let report_json = json_parse(&report_text);
    let construction = json_field(&report_json, "construction");
    let bytes = json_u64(json_field(construction, "alloc_bytes"));
    let _ = std::fs::remove_file(report);
    let _ = std::fs::remove_file(script);
    (
        bytes,
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

/// Keep named-callable construction's allocation slope bounded as unrelated
/// declarations are added elsewhere in the source program.
#[test]
fn named_stage_callable_construction_has_bounded_allocation_slope() {
    let small_inline = stage_construction_traffic(false, 0);
    let small_named = stage_construction_traffic(true, 0);
    let large_inline = stage_construction_traffic(false, 96);
    let large_named = stage_construction_traffic(true, 96);

    for output in [
        &small_inline.1,
        &small_named.1,
        &large_inline.1,
        &large_named.1,
    ] {
        assert_eq!(output, "2 3\n");
    }

    let small_delta = i128::from(small_named.0) - i128::from(small_inline.0);
    let large_delta = i128::from(large_named.0) - i128::from(large_inline.0);
    let additional_bytes = large_delta - small_delta;
    assert!(
        additional_bytes < 65_536,
        "named-callable allocation slope grew by {additional_bytes} bytes with unrelated declarations"
    );
}

/// Sixteen times as many appended items or inserted map entries must not
/// multiply allocation traffic quadratically. Alias behavior is covered by
/// native tests in `tests/xsh/stdlib/methods.xsh` and `map.xsh`.
#[test]
fn list_and_map_accumulation_allocation_traffic_is_not_quadratic() {
    for collection in ["list", "map"] {
        let small = accumulation_traffic(collection, 128);
        let large = accumulation_traffic(collection, 2048);
        let expected_small = if collection == "list" {
            "128 127\n"
        } else {
            "128 0 0\n"
        };
        let expected_large = if collection == "list" {
            "2048 2047\n"
        } else {
            "2048 0 0\n"
        };
        assert_eq!(small.2, expected_small);
        assert_eq!(large.2, expected_large);

        let count_ratio = large.0 as f64 / small.0 as f64;
        let bytes_ratio = large.1 as f64 / small.1 as f64;
        assert!(
            count_ratio < 40.0 && bytes_ratio < 40.0,
            "{collection} accumulation traffic grew too quickly: \
             allocation count {count_ratio:.1}x, bytes {bytes_ratio:.1}x"
        );
    }
}

fn range_early_exit_allocated_bytes(size: usize) -> u64 {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/range-early-exit.xsh");
    let report = temp_path(&format!("range-early-exit-{size}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args(["runtime-stats", "--json", report.to_str().unwrap(), fixture.to_str().unwrap()])
        .env("XSH_RANGE_SIZE", size.to_string())
        .output()
        .expect("run range early-exit fixture");
    assert!(
        output.status.success(),
        "range size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "3\n");
    let report_json = json_parse(&std::fs::read_to_string(&report).expect("read runtime stats report"));
    let bytes = json_u64(json_field(json_field(&report_json, "execution"), "alloc_bytes"));
    let _ = std::fs::remove_file(&report);
    bytes
}

#[test]
fn range_loop_leaving_early_allocates_independently_of_range_size() {
    let small = range_early_exit_allocated_bytes(16);
    let large = range_early_exit_allocated_bytes(1_000_000);
    assert!(
        large <= small + 4096,
        "a million-item range allocated {large} bytes against {small} for sixteen items"
    );
}

fn call_form_allocations(form: &str, count: usize) -> (u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/call-allocations.xsh");
    let report = temp_path(&format!("call-allocations-{form}-{count}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args(["runtime-stats", "--json", report.to_str().unwrap(), fixture.to_str().unwrap()])
        .env("XSH_CALL_FORM", form)
        .env("XSH_CALL_COUNT", count.to_string())
        .output()
        .expect("run call allocation fixture");
    assert!(
        output.status.success(),
        "{form} count={count} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_json = json_parse(&std::fs::read_to_string(&report).expect("read runtime stats report"));
    let allocations = json_u64(json_field(json_field(&report_json, "execution"), "alloc_count"));
    let _ = std::fs::remove_file(&report);
    (allocations, String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"))
}

#[test]
fn calls_and_record_constructions_allocate_only_their_values() {
    let idle = call_form_allocations("idle", 500).0;
    let idle_long = call_form_allocations("idle", 1500).0;
    for (form, limit, total) in [
        ("mapped", 0, "1500\n"),
        ("unpacked", 0, "1500\n"),
        ("fallible", 2, "1125750\n"),
        ("held", 2, "1125750\n"),
        ("record", 3, "1124250\n"),
        ("defaulted", 8, "1124250\n"),
        ("computed-callee", 5, "1125750\n"),
        ("computed-argument", 6, "1125750\n"),
        ("computed-both", 9, "1125750\n"),
    ] {
        let (short, _) = call_form_allocations(form, 500);
        let (long, printed) = call_form_allocations(form, 1500);
        assert_eq!(printed, total, "{form}");
        let each = ((long - short) as f64 - (idle_long - idle) as f64) / 1000.0;
        assert!(each < f64::from(limit) + 0.5, "one {form} allocates {each:.2} times, over {limit}");
    }
}

/// Reading a map must not copy all of its entries.
///
/// `xsht runtime-stats` runs the disk-backed XSH fixture at two sizes and read-pass counts.
#[test]
fn map_reads_do_not_copy_the_map() {
    let run = |fields, passes| read_scaling_allocations("map", fields, passes);

    // The extra sixteen passes isolate the cost of `16 * fields` reads.
    let small_once = run(64, 1);
    let small_many = run(64, 17);
    let large_once = run(1024, 1);
    let large_many = run(1024, 17);

    assert_eq!(small_once.1, "64 1 2016\n");
    assert_eq!(small_many.1, "64 17 34272\n");
    assert_eq!(large_once.1, "1024 1 523776\n");
    assert_eq!(large_many.1, "1024 17 8904192\n");

    let per_read =
        |once: u64, many: u64, fields: u64| (many - once) as f64 / (16.0 * fields as f64);
    let small_per_read = per_read(small_once.0, small_many.0, 64);
    let large_per_read = per_read(large_once.0, large_many.0, 1024);

    // A full copy per read would grow roughly sixteenfold with the map size.
    assert!(
        small_per_read < 8.0 && large_per_read < 8.0,
        "per-read allocations: 64-key {small_per_read:.2}, 1024-key {large_per_read:.2}"
    );
    assert!(
        large_per_read <= small_per_read * 2.0 + 1.0,
        "per-read allocations grew with container size: \
         64-key {small_per_read:.2}, 1024-key {large_per_read:.2}"
    );

    // A full copy per `set` would make construction quadratic.
    let construction_ratio = large_once.0 as f64 / small_once.0 as f64;
    assert!(
        construction_ratio < 40.0,
        "constructing a 16x larger map cost {construction_ratio:.1}x the allocations"
    );
}


/// Comprehension and literal lists must be read without copying their rows.
///
/// The fixture builds both kinds of list before traversal, and the harness
/// subtracts one pass from seventeen to isolate the cost of each row read.
fn comprehension_row_read_allocations(sections: usize, passes: usize) -> (u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/comprehension-list-read-scaling.xsh");
    let report = temp_path(&format!("comprehension-read-{sections}-{passes}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
        ])
        .env("XSH_COMPREHENSION_ROW_SECTIONS", sections.to_string())
        .env("XSH_COMPREHENSION_ROW_PASSES", passes.to_string())
        .output()
        .expect("run xsht runtime-stats over the comprehension read fixture");
    assert!(
        output.status.success(),
        "sections={sections} passes={passes} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_text = std::fs::read_to_string(&report).expect("read runtime stats report");
    let report_json = json_parse(&report_text);
    let bytes = json_u64(json_field(json_field(&report_json, "execution"), "alloc_bytes"));
    let _ = std::fs::remove_file(&report);
    (
        bytes,
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

fn comprehension_read_output(sections: usize, passes: usize) -> String {
    let mut total: u64 = 0;
    for pass in 0..passes {
        for row in 0..8 {
            total += (row % sections) as u64;
        }
        total += (pass % 64) as u64;
    }
    format!("{sections} {passes} {total}\n")
}

#[test]
fn comprehension_and_literal_list_reads_do_not_copy_rows() {
    let small_once = comprehension_row_read_allocations(64, 1);
    let small_many = comprehension_row_read_allocations(64, 17);
    let large_once = comprehension_row_read_allocations(1024, 1);
    let large_many = comprehension_row_read_allocations(1024, 17);
    assert_eq!(small_once.1, comprehension_read_output(64, 1));
    assert_eq!(small_many.1, comprehension_read_output(64, 17));
    assert_eq!(large_once.1, comprehension_read_output(1024, 1));
    assert_eq!(large_many.1, comprehension_read_output(1024, 17));
    // Each extra pass reads eight comprehension rows and one literal row.
    let per_read = |once: u64, many: u64| (many - once) as f64 / (16.0 * 9.0);
    let small_per_read = per_read(small_once.0, small_many.0);
    let large_per_read = per_read(large_once.0, large_many.0);
    assert!(
        small_per_read < 8.0 && large_per_read < 8.0,
        "per-read allocations: 64-section {small_per_read:.2}, 1024-section {large_per_read:.2}"
    );
    assert!(
        large_per_read <= small_per_read * 2.0 + 1.0,
        "per-read allocations grew with row size: 64-section {small_per_read:.2}, 1024-section {large_per_read:.2}"
    );
}

/// Repeated dynamic `Record` field reads must not copy the other fields.
#[test]
fn record_reads_do_not_copy_the_record() {
    let run = |fields, passes| read_scaling_allocations("record", fields, passes);
    let small_once = run(64, 1);
    let small_many = run(64, 17);
    let large_once = run(1024, 1);
    let large_many = run(1024, 17);

    assert_eq!(small_once.1, "64 1 2016\n");
    assert_eq!(small_many.1, "64 17 34272\n");
    assert_eq!(large_once.1, "1024 1 523776\n");
    assert_eq!(large_many.1, "1024 17 8904192\n");

    let per_read =
        |once: u64, many: u64, fields: u64| (many - once) as f64 / (16.0 * fields as f64);
    let small_per_read = per_read(small_once.0, small_many.0, 64);
    let large_per_read = per_read(large_once.0, large_many.0, 1024);
    assert!(
        small_per_read < 16.0 && large_per_read < 16.0,
        "per-read allocations: 64-field {small_per_read:.2}, 1024-field {large_per_read:.2}"
    );
    assert!(
        large_per_read <= small_per_read * 2.0 + 1.0,
        "per-read allocations grew with record size: \
         64-field {small_per_read:.2}, 1024-field {large_per_read:.2}"
    );
}

fn append_form_cost(form: usize, size: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/list-append-forms-scaling.xsh");
    let report = temp_path(&format!("list-append-form-{form}-{size}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
        ])
        .env("XSH_LIST_APPEND_SIZE", size.to_string())
        .env("XSH_LIST_APPEND_FORM", form.to_string())
        .output()
        .expect("run list append form fixture");
    assert!(
        output.status.success(),
        "form={form} size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_json = json_parse(&std::fs::read_to_string(&report).expect("read runtime stats report"));
    let bytes = json_u64(json_field(json_field(&report_json, "execution"), "alloc_bytes"));
    let cpu = json_u64(json_field(
        json_field(&report_json, "cpu_time_ns"),
        "execution_exclusive",
    ));
    let _ = std::fs::remove_file(&report);
    (
        bytes,
        cpu,
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

/// The cheapest of three runs. Contention only ever adds CPU time, so a cost
/// that grows with the list is in every run and a disturbed run is dropped.
fn least_disturbed(run: impl Fn() -> (u64, u64, String)) -> (u64, u64, String) {
    (0..3)
        .map(|_| run())
        .min_by_key(|cost| cost.1)
        .expect("three runs")
}

// Successful samples are visible with libtest's `--show-output`.
fn report_list_append_scaling(scope: &str, form: &str, small: &(u64, u64, String), large: &(u64, u64, String)) {
    eprintln!(
        "list-append-scaling scope={scope} form={form} small_alloc_bytes={} large_alloc_bytes={} small_cpu_ns={} large_cpu_ns={}",
        small.0, large.0, small.1, large.1,
    );
}

fn method_args_allocations(mode: &str, count: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/method-args-scaling.xsh");
    let report = temp_path(&format!("method-args-{mode}-{count}")).with_extension("json");
    let count = count.to_string();
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
            "--",
            mode,
            count.as_str(),
        ])
        .env("XSH_PREPARED_CACHE", "off")
        .output()
        .expect("run method argument allocation fixture");
    assert!(
        output.status.success(),
        "{mode} count={count} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_text = std::fs::read_to_string(&report).expect("read runtime stats report");
    let report_json = json_parse(&report_text);
    let execution = json_field(&report_json, "execution");
    let allocations = json_u64(json_field(execution, "alloc_count"));
    let bytes = json_u64(json_field(execution, "alloc_bytes"));
    let _ = std::fs::remove_file(&report);
    (
        allocations,
        bytes,
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

#[test]
fn method_call_arguments_allocate_within_a_constant_of_an_empty_loop() {
    let idle_small = method_args_allocations("idle", 500);
    let idle_large = method_args_allocations("idle", 2000);
    assert_eq!(idle_small.2, "0\n");
    assert_eq!(idle_large.2, "0\n");
    let idle_allocs = (idle_large.0 - idle_small.0) as f64;
    let idle_bytes = (idle_large.1 - idle_small.1) as f64;
    for (mode, small_output, large_output) in [
        ("slice-two", "2000\n", "8000\n"),
        ("slice-one", "7500\n", "30000\n"),
        ("len", "8000\n", "32000\n"),
        ("unpack-propagated", "33652992500\n", "134611970000\n"),
    ] {
        let small = method_args_allocations(mode, 500);
        let large = method_args_allocations(mode, 2000);
        assert_eq!(small.2, small_output, "{mode}");
        assert_eq!(large.2, large_output, "{mode}");
        let allocs_per_call = ((large.0 - small.0) as f64 - idle_allocs) / 1500.0;
        let bytes_per_call = ((large.1 - small.1) as f64 - idle_bytes) / 1500.0;
        assert!(
            allocs_per_call < 0.5,
            "{mode} allocated {allocs_per_call:.2} times per call over an empty loop"
        );
        assert!(
            bytes_per_call < 16.0,
            "{mode} allocated {bytes_per_call:.2} bytes per call over an empty loop"
        );
    }
    let unpack_small = method_args_allocations("unpack", 500);
    let unpack_large = method_args_allocations("unpack", 2000);
    assert_eq!(unpack_small.2, "33652992500\n");
    assert_eq!(unpack_large.2, "134611970000\n");
}

/// Every way of growing a list variable by one element must stay linear in
/// both allocation traffic and execution time. Sixteen times as many appends
/// may cost about sixteen times as much; copying or scanning the whole list
/// per append costs many times more.
#[test]
fn list_append_forms_scale_linearly_in_allocation_and_time() {
    for (form, name) in [(0, "push"), (1, "extend"), (2, "plus"), (3, "compound")] {
        let small = least_disturbed(|| append_form_cost(form, 2000));
        let large = least_disturbed(|| append_form_cost(form, 32000));
        assert_eq!(small.2, "2000 1999\n", "{name}");
        assert_eq!(large.2, "32000 31999\n", "{name}");
        report_list_append_scaling("procedure", name, &small, &large);
        let bytes_ratio = large.0 as f64 / small.0 as f64;
        let cpu_ratio = large.1 as f64 / small.1.max(1) as f64;
        assert!(
            bytes_ratio < 40.0,
            "{name} appends grew allocation bytes {bytes_ratio:.1}x for 16x the appends"
        );
        assert!(
            cpu_ratio < 35.0,
            "{name} appends grew execution time {cpu_ratio:.1}x for 16x the appends"
        );
    }
}

fn shared_list_write_cost(size: usize, writes: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/shared-list-write-scaling.xsh");
    let report = temp_path(&format!("shared-list-write-{size}-{writes}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
        ])
        .env("XSH_PREPARED_CACHE", "off")
        .env("XSH_SHARED_LIST_SIZE", size.to_string())
        .env("XSH_SHARED_LIST_WRITES", writes.to_string())
        .output()
        .expect("run shared list write scaling fixture");
    assert!(
        output.status.success(),
        "size={size} writes={writes} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_json = json_parse(&std::fs::read_to_string(&report).expect("read runtime stats report"));
    let cpu = json_u64(json_field(
        json_field(&report_json, "cpu_time_ns"),
        "execution_exclusive",
    ));
    let _ = std::fs::remove_file(&report);
    (cpu, cpu, String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"))
}

/// An indexed field write into a shared record list, followed by a typed call
/// that checks the list, must not walk the whole list per write. The same
/// writes therefore cost the same at a list sixteen times longer.
#[test]
fn shared_list_nested_writes_cost_the_same_at_any_list_size() {
    let small = 2_000;
    let large = 32_000;
    let writes = 500;
    let idle_small = least_disturbed(|| shared_list_write_cost(small, 0));
    let idle_large = least_disturbed(|| shared_list_write_cost(large, 0));
    let busy_small = least_disturbed(|| shared_list_write_cost(small, writes));
    let busy_large = least_disturbed(|| shared_list_write_cost(large, writes));
    assert_eq!(idle_small.2, format!("{small} 0 0 0\n"));
    assert_eq!(idle_large.2, format!("{large} 0 0 0\n"));
    assert_eq!(busy_small.2, format!("{small} {writes} {} {}\n", writes - 1, writes * small));
    assert_eq!(busy_large.2, format!("{large} {writes} {} {}\n", writes - 1, writes * large));
    let small_increment = busy_small.0.saturating_sub(idle_small.0);
    let large_increment = busy_large.0.saturating_sub(idle_large.0);
    eprintln!(
        "shared-list-write-scaling small_increment_ns={small_increment} large_increment_ns={large_increment}"
    );
    assert!(
        large_increment <= small_increment * 4 + 40_000_000,
        "writes grew with list size: {small} items cost {small_increment} ns, {large} items cost {large_increment} ns for {writes} writes"
    );
}

/// A published top-level list and a procedure-local list both keep the copies
/// taken before later appends, in every append form.
#[test]
fn list_append_forms_keep_copies_taken_before_the_appends() {
    let output = run_temp_script(
        "list-append-copies",
        r#"var published: List[Int] = []
var index = 0
while index < 40 {
  published = published + [index]
  index += 1
}
let published_copy = published
published = published + [40]
published = published.extend([41])
published = published.push(42)
published += [43]
print f"{published_copy.len()} {published.len()}"

proc local_copies() [io] {
  var items: List[Int] = []
  var count = 0
  while count < 40 {
    items = items + [count]
    count += 1
  }
  let copy = items
  items = items + [40]
  items = items.extend([41])
  items = items.push(42)
  items += [43]
  print f"{copy.len()} {items.len()}"
}

local_copies()
"#,
    );
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "40 44\n40 44\n");
}

fn top_level_append_form_cost(form: usize, size: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/list-append-forms-top-level-scaling.xsh");
    let report =
        temp_path(&format!("list-append-top-level-form-{form}-{size}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
        ])
        .env("XSH_LIST_APPEND_SIZE", size.to_string())
        .env("XSH_LIST_APPEND_FORM", form.to_string())
        .output()
        .expect("run top-level list append form fixture");
    assert!(
        output.status.success(),
        "form={form} size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_json = json_parse(&std::fs::read_to_string(&report).expect("read runtime stats report"));
    let bytes = json_u64(json_field(json_field(&report_json, "execution"), "alloc_bytes"));
    let cpu = json_u64(json_field(
        json_field(&report_json, "cpu_time_ns"),
        "execution_exclusive",
    ));
    let _ = std::fs::remove_file(&report);
    (
        bytes,
        cpu,
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

#[test]
fn top_level_list_append_forms_scale_linearly_in_allocation_and_time() {
    for (form, name) in [(0, "push"), (1, "extend"), (2, "plus"), (3, "compound")] {
        let small = least_disturbed(|| top_level_append_form_cost(form, 2000));
        let large = least_disturbed(|| top_level_append_form_cost(form, 32000));
        assert_eq!(small.2, "2000 1999\n", "{name}");
        assert_eq!(large.2, "32000 31999\n", "{name}");
        report_list_append_scaling("top-level", name, &small, &large);
        let bytes_ratio = large.0 as f64 / small.0 as f64;
        let cpu_ratio = large.1 as f64 / small.1.max(1) as f64;
        assert!(
            bytes_ratio < 40.0,
            "top-level {name} appends grew allocation bytes {bytes_ratio:.1}x for 16x the appends"
        );
        assert!(
            cpu_ratio < 35.0,
            "top-level {name} appends grew execution time {cpu_ratio:.1}x for 16x the appends"
        );
    }
}

#[test]
fn scoped_record_field_appends_scale_in_allocation_traffic() {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/scoped-record-append-scaling.xsh");
    let allocated = |size: usize, expected: &[u8]| {
        let report = temp_path(&format!("scoped-record-append-{size}")).with_extension("json");
        let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
            .args(["runtime-stats", "--json"])
            .arg(&report)
            .arg(&fixture)
            .env("XSH_PREPARED_CACHE", "off")
            .env("XSH_SCOPED_RECORD_APPEND_SIZE", size.to_string())
            .output()
            .expect("run the scoped record-field append fixture");
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "size={size} stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout.as_slice(), expected);
        let report_text = std::fs::read_to_string(&report).expect("read runtime stats report");
        let _ = std::fs::remove_file(&report);
        let report = json_parse(&report_text);
        json_u64(json_field(json_field(&report, "execution"), "alloc_bytes"))
    };
    let small = allocated(500, b"500 250 374750\n");
    let large = allocated(2000, b"2000 1000 5999000\n");
    assert!(
        small > 0 && large > 0 && large < small * 8,
        "scoped record append allocation bytes for 500 and 2000 rows: {small} and {large}"
    );
}

fn byte_read_allocations(mode: &str, size: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/byte-read-scaling.xsh");
    let report = temp_path(&format!("byte-read-{mode}-{size}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
            "--",
            mode,
        ])
        .env("XSH_PREPARED_CACHE", "off")
        .env("XSH_BYTE_READ_SIZE", size.to_string())
        .output()
        .expect("run xsht runtime-stats over the byte read fixture");
    assert!(
        output.status.success(),
        "mode={mode} size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_json = json_parse(&std::fs::read_to_string(&report).expect("read runtime stats report"));
    let _ = std::fs::remove_file(&report);
    let execution = json_field(&report_json, "execution");
    let bytes = json_u64(json_field(execution, "alloc_bytes"));
    let count = json_u64(json_field(execution, "alloc_count"));
    (
        bytes,
        count,
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

/// Optional integer reads must not box a Result on every field read.
#[test]
fn optional_byte_reads_allocate_within_a_constant_of_an_empty_loop() {
    let size = 2000;
    let empty = byte_read_allocations("2", size);
    let unpacked = byte_read_allocations("0", size);
    let read = byte_read_allocations("1", size);
    assert_eq!(read.2, unpacked.2);
    assert_eq!(read.2, format!("{size} {}\n", 84_215_043_u64 * (size as u64 / 8)));
    eprintln!(
        "byte-read-scaling size={size} empty={}/{} unpack_le={}/{} read_le={}/{}",
        empty.0, empty.1, unpacked.0, unpacked.1, read.0, read.1
    );
    assert!(
        read.0 <= empty.0 + 8192 && read.1 <= empty.1 + 64,
        "optional byte reads allocated {} bytes / {} allocations over the {} / {} empty-loop baseline",
        read.0.saturating_sub(empty.0),
        read.1.saturating_sub(empty.1),
        empty.0,
        empty.1
    );
    assert!(
        unpacked.0 > read.0 + 8 * size as u64 && unpacked.1 > read.1 + size as u64,
        "unpack_le traffic {}/{} did not exceed read_le {}/{}",
        unpacked.0,
        unpacked.1,
        read.0,
        read.1
    );
}

fn proc_byte_read_allocations(mode: &str, size: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/optional-fallback-proc-read.xsh");
    let report = temp_path(&format!("proc-byte-read-{mode}-{size}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
            "--",
            mode,
        ])
        .env("XSH_PREPARED_CACHE", "off")
        .env("XSH_BYTE_READ_PROC_SIZE", size.to_string())
        .output()
        .expect("run xsht runtime-stats over the optional fallback proc fixture");
    assert!(
        output.status.success(),
        "mode={mode} size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_json = json_parse(&std::fs::read_to_string(&report).expect("read runtime stats report"));
    let _ = std::fs::remove_file(&report);
    let execution = json_field(&report_json, "execution");
    (
        json_u64(json_field(execution, "alloc_bytes")),
        json_u64(json_field(execution, "alloc_count")),
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

/// An optional byte read inside a Result-returning proc must not copy its
/// receiver: `value ?? fallback` on an optional lowers to a match the inline
/// expression proof admits beside the Result fallback.
#[test]
fn result_proc_optional_byte_reads_do_not_copy_the_receiver() {
    let size = 2000;
    let unpacked = proc_byte_read_allocations("0", size);
    let read = proc_byte_read_allocations("1", size);
    assert_eq!(read.2, unpacked.2);
    eprintln!(
        "optional-fallback-proc-read size={size} unpack_le={}/{} read_le={}/{}",
        unpacked.0, unpacked.1, read.0, read.1
    );
    assert!(
        read.0 <= unpacked.0 && read.1 <= unpacked.1,
        "read_le traffic {}/{} exceeded unpack_le {}/{}",
        read.0,
        read.1,
        unpacked.0,
        unpacked.1
    );
    assert!(
        read.0 < size as u64 * 1024,
        "read_le allocated {} bytes, which copies the 4096-byte receiver on every call",
        read.0
    );
}

fn byte_write_allocations(mode: &str, size: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/byte-with-scaling.xsh");
    let report = temp_path(&format!("byte-write-{mode}-{size}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
            "--",
            mode,
        ])
        .env("XSH_PREPARED_CACHE", "off")
        .env("XSH_BYTE_WRITE_SIZE", size.to_string())
        .output()
        .expect("run xsht runtime-stats over the byte write fixture");
    assert!(
        output.status.success(),
        "mode={mode} size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_json = json_parse(&std::fs::read_to_string(&report).expect("read runtime stats report"));
    let _ = std::fs::remove_file(&report);
    let execution = json_field(&report_json, "execution");
    let bytes = json_u64(json_field(execution, "alloc_bytes"));
    let count = json_u64(json_field(execution, "alloc_count"));
    (
        bytes,
        count,
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

/// In-place byte writes must not copy or box their result on every write.
#[test]
fn in_place_byte_writes_allocate_within_a_constant_of_an_empty_loop() {
    let short_size = 500;
    let long_size = 1500;
    let iterations = (long_size - short_size) as u64;
    let empty_short = byte_write_allocations("2", short_size);
    let empty_long = byte_write_allocations("2", long_size);
    let written_short = byte_write_allocations("0", short_size);
    let written_long = byte_write_allocations("0", long_size);
    let rebuilt_short = byte_write_allocations("1", short_size);
    let rebuilt_long = byte_write_allocations("1", long_size);
    assert_eq!(written_short.2, rebuilt_short.2);
    assert_eq!(written_long.2, rebuilt_long.2);
    assert!(written_short.2.ends_with(" 1024\n"), "{}", written_short.2);
    assert!(written_long.2.ends_with(" 1024\n"), "{}", written_long.2);
    eprintln!(
        "byte-with-scaling short={short_size} long={long_size} empty={}/{} written={}/{} rebuilt={}/{}",
        empty_short.0, empty_short.1, written_short.0, written_short.1, rebuilt_short.0, rebuilt_short.1
    );
    eprintln!(
        "byte-with-scaling long empty={}/{} written={}/{} rebuilt={}/{}",
        empty_long.0, empty_long.1, written_long.0, written_long.1, rebuilt_long.0, rebuilt_long.1
    );
    let empty_bytes = empty_long.0.saturating_sub(empty_short.0);
    let empty_count = empty_long.1.saturating_sub(empty_short.1);
    let written_bytes = written_long.0.saturating_sub(written_short.0);
    let written_count = written_long.1.saturating_sub(written_short.1);
    assert!(
        written_bytes <= empty_bytes + 4096 && written_count <= empty_count + 16,
        "in-place byte writes added {} bytes / {} allocations over {} iterations (empty loop {} / {})",
        written_bytes.saturating_sub(empty_bytes),
        written_count.saturating_sub(empty_count),
        iterations,
        empty_bytes,
        empty_count
    );
    let rebuilt_bytes = rebuilt_long.0.saturating_sub(rebuilt_short.0);
    let rebuilt_count = rebuilt_long.1.saturating_sub(rebuilt_short.1);
    assert!(
        rebuilt_bytes > written_bytes + 8 * iterations && rebuilt_count > written_count + iterations,
        "bytes.concat rebuild traffic {}/{} did not exceed in-place writes {}/{}",
        rebuilt_bytes,
        rebuilt_count,
        written_bytes,
        written_count
    );
}

fn byte_write_helper_allocations(mode: &str, size: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/byte-with-helper-scaling.xsh");
    let report = temp_path(&format!("byte-write-helper-{mode}-{size}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
            "--",
            mode,
        ])
        .env("XSH_PREPARED_CACHE", "off")
        .env("XSH_BYTE_WRITE_HELPER_SIZE", size.to_string())
        .output()
        .expect("run xsht runtime-stats over the byte write helper fixture");
    assert!(
        output.status.success(),
        "mode={mode} size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_json = json_parse(&std::fs::read_to_string(&report).expect("read runtime stats report"));
    let _ = std::fs::remove_file(&report);
    let execution = json_field(&report_json, "execution");
    (
        json_u64(json_field(execution, "alloc_bytes")),
        json_u64(json_field(execution, "alloc_count")),
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

/// A byte write through a helper proc must hand its receiver over, not copy
/// the buffer on every call.
#[test]
fn byte_writes_through_a_helper_proc_allocate_within_a_constant_of_an_empty_loop() {
    let short_size = 500;
    let long_size = 1500;
    let iterations = (long_size - short_size) as u64;
    let empty_short = byte_write_helper_allocations("2", short_size);
    let empty_long = byte_write_helper_allocations("2", long_size);
    let direct_short = byte_write_helper_allocations("0", short_size);
    let direct_long = byte_write_helper_allocations("0", long_size);
    let helper_short = byte_write_helper_allocations("1", short_size);
    let helper_long = byte_write_helper_allocations("1", long_size);
    assert_eq!(direct_short.2, helper_short.2);
    assert_eq!(direct_long.2, helper_long.2);
    assert!(direct_long.2.ends_with(" 1024
"), "{}", direct_long.2);
    eprintln!(
        "byte-with-helper-scaling short={short_size} long={long_size} empty={}/{} direct={}/{} helper={}/{}",
        empty_short.0, empty_short.1, direct_short.0, direct_short.1, helper_short.0, helper_short.1
    );
    let empty_bytes = empty_long.0.saturating_sub(empty_short.0);
    let empty_count = empty_long.1.saturating_sub(empty_short.1);
    for (name, short, long) in [("direct", direct_short, direct_long), ("helper", helper_short, helper_long)] {
        let bytes = long.0.saturating_sub(short.0);
        let count = long.1.saturating_sub(short.1);
        assert!(
            bytes <= empty_bytes + 4096 && count <= empty_count + 16,
            "{name} byte writes added {} bytes / {} allocations over {} iterations (empty loop {} / {})",
            bytes.saturating_sub(empty_bytes),
            count.saturating_sub(empty_count),
            iterations,
            empty_bytes,
            empty_count
        );
    }
}

#[test]
fn owned_checked_record_list_appends_scale_in_allocation_traffic() {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/local-checked-record-append-scaling.xsh");
    let allocated = |size: usize, expected: &[u8]| {
        let report = temp_path(&format!("local-checked-record-append-{size}")).with_extension("json");
        let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
            .args(["runtime-stats", "--json"])
            .arg(&report)
            .arg(&fixture)
            .env("XSH_PREPARED_CACHE", "off")
            .env("XSH_LOCAL_CHECKED_APPEND_SIZE", size.to_string())
            .output()
            .expect("run the owned checked record-field append fixture");
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "size={size} stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout.as_slice(), expected);
        let report_text = std::fs::read_to_string(&report).expect("read runtime stats report");
        let _ = std::fs::remove_file(&report);
        let report = json_parse(&report_text);
        json_u64(json_field(json_field(&report, "execution"), "alloc_bytes"))
    };
    let small = allocated(400, b"400\n");
    let large = allocated(1600, b"1600\n");
    assert!(
        small > 0 && large > 0 && large < small * 8,
        "owned checked record list append allocation bytes: {small} at 400; {large} at 1600"
    );
}

fn shared_list_iteration_traffic(mode: usize, size: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/shared-list-iteration-scaling.xsh");
    let report = temp_path(&format!("shared-list-iteration-{mode}-{size}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
        ])
        .env("XSH_PREPARED_CACHE", "off")
        .env("XSH_LIST_ITER_SIZE", size.to_string())
        .env("XSH_LIST_ITER_MODE", mode.to_string())
        .output()
        .expect("run xsht runtime-stats over the shared list iteration fixture");
    assert!(
        output.status.success(),
        "mode={mode} size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_text = std::fs::read_to_string(&report).expect("read runtime stats report");
    let report_json = json_parse(&report_text);
    let execution = json_field(&report_json, "execution");
    let allocated = json_u64(json_field(execution, "alloc_bytes"));
    let peak = json_u64(json_field(execution, "peak_bytes"));
    let _ = std::fs::remove_file(&report);
    (
        allocated,
        peak,
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

fn shared_list_iteration_sum(size: usize) -> u64 {
    (0..size).map(|index| (index % 7) as u64).sum()
}

fn dense_list_scalar_traffic(mode: usize, size: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/dense-list-scalar-scaling.xsh");
    let report = temp_path(&format!("dense-list-scalar-{mode}-{size}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
        ])
        .env("XSH_PREPARED_CACHE", "off")
        .env("XSH_DENSE_LIST_SIZE", size.to_string())
        .env("XSH_DENSE_LIST_MODE", mode.to_string())
        .output()
        .expect("run xsht runtime-stats over the dense list scalar fixture");
    assert!(
        output.status.success(),
        "mode={mode} size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_text = std::fs::read_to_string(&report).expect("read runtime stats report");
    let report_json = json_parse(&report_text);
    let execution = json_field(&report_json, "execution");
    let allocated = json_u64(json_field(execution, "alloc_bytes"));
    let peak = json_u64(json_field(execution, "peak_bytes"));
    let _ = std::fs::remove_file(&report);
    (
        allocated,
        peak,
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

#[test]
fn scalar_list_comprehensions_use_dense_storage() {
    let size = 1_000_000;
    let ints = dense_list_scalar_traffic(0, size);
    assert_eq!(ints.2, format!("{size}\n"));
    assert!(
        ints.0 < (size as u64) * 10 && ints.1 < (size as u64) * 10,
        "Int comprehension allocated {} bytes and peaked at {} bytes for {size} elements",
        ints.0,
        ints.1
    );
    let opts = dense_list_scalar_traffic(1, size);
    assert_eq!(opts.2, format!("{size}\n"));
    assert!(
        opts.0 < (size as u64) * 10 && opts.1 < (size as u64) * 10,
        "Int? comprehension allocated {} bytes and peaked at {} bytes for {size} elements",
        opts.0,
        opts.1
    );
    let rows = 10_000;
    let cells = (rows * 40) as u64;
    let table = dense_list_scalar_traffic(2, rows);
    assert_eq!(table.2, format!("{cells}\n"));
    assert!(
        table.1 < cells * 32,
        "{rows} x 40 Int? rows peaked at {} bytes for {cells} cells",
        table.1
    );
    let bools = dense_list_scalar_traffic(3, size);
    assert_eq!(bools.2, format!("{size}\n"));
    assert!(
        bools.0 < size as u64 && bools.1 < size as u64,
        "Bool comprehension allocated {} bytes and peaked at {} bytes for {size} elements",
        bools.0,
        bools.1
    );
}

fn for_index_traffic(mode: usize, size: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/for-index-scaling.xsh");
    let report = temp_path(&format!("for-index-{mode}-{size}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
        ])
        .env("XSH_PREPARED_CACHE", "off")
        .env("XSH_FOR_INDEX_SIZE", size.to_string())
        .env("XSH_FOR_INDEX_MODE", mode.to_string())
        .output()
        .expect("run xsht runtime-stats over the for-index fixture");
    assert!(
        output.status.success(),
        "mode={mode} size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_json = json_parse(&std::fs::read_to_string(&report).expect("read runtime stats report"));
    let _ = std::fs::remove_file(&report);
    let execution = json_field(&report_json, "execution");
    (
        json_u64(json_field(execution, "alloc_bytes")),
        json_u64(json_field(execution, "alloc_count")),
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

/// `for index, item in list` counts the position itself instead of building
/// the `{index, value}` record an `enumerate` stage allocates per item.
#[test]
fn for_index_loops_allocate_within_a_constant_of_plain_loops() {
    let short = 200;
    let long = 600;
    let iterations = (long - short) as u64;
    let items = 64;
    let total = |output: &str| output.split_whitespace().nth(1).map(str::to_owned);
    let plain_short = for_index_traffic(0, short);
    let plain_long = for_index_traffic(0, long);
    let indexed_short = for_index_traffic(1, short);
    let indexed_long = for_index_traffic(1, long);
    let record_short = for_index_traffic(2, short);
    let record_long = for_index_traffic(2, long);
    assert_eq!(total(&plain_long.2), total(&indexed_long.2));
    assert_eq!(total(&indexed_long.2), total(&record_long.2));
    assert_eq!(total(&plain_short.2), total(&indexed_short.2));
    assert_eq!(total(&indexed_short.2), total(&record_short.2));
    let plain_bytes = plain_long.0.saturating_sub(plain_short.0);
    let plain_count = plain_long.1.saturating_sub(plain_short.1);
    let indexed_bytes = indexed_long.0.saturating_sub(indexed_short.0);
    let indexed_count = indexed_long.1.saturating_sub(indexed_short.1);
    let record_bytes = record_long.0.saturating_sub(record_short.0);
    let record_count = record_long.1.saturating_sub(record_short.1);
    eprintln!(
        "for-index-scaling iterations={iterations} items={items} plain={plain_bytes}/{plain_count} indexed={indexed_bytes}/{indexed_count} record={record_bytes}/{record_count}",
    );
    let inner_iterations = iterations * items as u64;
    let extra_bytes = indexed_bytes.saturating_sub(plain_bytes);
    let extra_count = indexed_count.saturating_sub(plain_count);
    assert!(
        extra_bytes <= inner_iterations * 128 && extra_count <= inner_iterations / 4,
        "for-index added {extra_bytes} bytes / {extra_count} allocations over {inner_iterations} items (plain {plain_bytes}/{plain_count})",
    );
    assert!(
        record_bytes > indexed_bytes + inner_iterations * 256
            && record_count > indexed_count + inner_iterations,
        "enumerate records no longer cost more than the counted loop: record {record_bytes}/{record_count} indexed {indexed_bytes}/{indexed_count}",
    );
}

fn enum_value_traffic(mode: usize, size: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/enum-value-scaling.xsh");
    let report = temp_path(&format!("enum-value-{mode}-{size}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
        ])
        .env("XSH_PREPARED_CACHE", "off")
        .env("XSH_ENUM_VALUE_SIZE", size.to_string())
        .env("XSH_ENUM_VALUE_MODE", mode.to_string())
        .output()
        .expect("run xsht runtime-stats over the enum value fixture");
    assert!(
        output.status.success(),
        "mode={mode} size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_json = json_parse(&std::fs::read_to_string(&report).expect("read runtime stats report"));
    let _ = std::fs::remove_file(&report);
    let execution = json_field(&report_json, "execution");
    (
        json_u64(json_field(execution, "alloc_bytes")),
        json_u64(json_field(execution, "alloc_count")),
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

/// Enum values built by `if` expressions and matched by helpers stay on the
/// immediate driver instead of handing every iteration to frames.
#[test]
fn enum_value_expressions_stay_on_the_immediate_driver() {
    let short = 200;
    let long = 2000;
    let iterations = (long - short) as u64;
    let total = |output: &str| output.split_whitespace().nth(1).map(str::to_owned);
    let control_short = enum_value_traffic(0, short);
    let control_long = enum_value_traffic(0, long);
    let control_bytes = control_long.0.saturating_sub(control_short.0);
    let control_count = control_long.1.saturating_sub(control_short.1);
    assert_eq!(total(&control_long.2).as_deref(), Some("1000"));
    let mut per_iteration = Vec::new();
    for mode in 1..=3usize {
        let short_run = enum_value_traffic(mode, short);
        let long_run = enum_value_traffic(mode, long);
        assert!(short_run.2.starts_with(&format!("{short} ")), "mode {mode}: {}", short_run.2);
        assert!(long_run.2.starts_with(&format!("{long} ")), "mode {mode}: {}", long_run.2);
        if mode < 3 {
            assert_eq!(total(&long_run.2), total(&control_long.2), "mode {mode} computed another total");
        } else {
            assert_eq!(total(&long_run.2).as_deref(), Some("2000"), "mode {mode} computed another total");
        }
        let bytes = long_run.0.saturating_sub(short_run.0);
        let count = long_run.1.saturating_sub(short_run.1);
        per_iteration.push((mode, bytes, count));
        assert!(
            bytes <= control_bytes + iterations * 256 && count <= control_count + iterations * 4,
            "mode {mode} added {} bytes / {} allocations over {iterations} iterations (control {control_bytes}/{control_count})",
            bytes.saturating_sub(control_bytes),
            count.saturating_sub(control_count),
        );
    }
    eprintln!(
        "enum-value-scaling iterations={iterations} control={control_bytes}/{control_count} per_iteration={per_iteration:?}"
    );
}

fn lazy_boolean_traffic(mode: usize, size: usize) -> (u64, u64, String) {
    let fixture = Path::new(cargo_env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runtime/lazy-boolean-scaling.xsh");
    let report = temp_path(&format!("lazy-boolean-{mode}-{size}")).with_extension("json");
    let output = std::process::Command::new(cargo_env!("CARGO_BIN_EXE_xsht"))
        .args([
            "runtime-stats",
            "--json",
            report.to_str().unwrap(),
            fixture.to_str().unwrap(),
        ])
        .env("XSH_PREPARED_CACHE", "off")
        .env("XSH_LAZY_BOOLEAN_SIZE", size.to_string())
        .env("XSH_LAZY_BOOLEAN_MODE", mode.to_string())
        .output()
        .expect("run xsht runtime-stats over the lazy boolean fixture");
    assert!(
        output.status.success(),
        "mode={mode} size={size} stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_json = json_parse(&std::fs::read_to_string(&report).expect("read runtime stats report"));
    let _ = std::fs::remove_file(&report);
    let execution = json_field(&report_json, "execution");
    (
        json_u64(json_field(execution, "alloc_bytes")),
        json_u64(json_field(execution, "alloc_count")),
        String::from_utf8(output.stdout).expect("fixture stdout is UTF-8"),
    )
}

/// Lazy `and`/`or` inside an `if` expression or a match arm in a helper stays
/// on the in-place driver instead of falling to frames.
#[test]
fn lazy_boolean_expressions_stay_on_the_in_place_driver() {
    let short = 200;
    let long = 2000;
    let iterations = (long - short) as u64;
    let total = |output: &str| output.split_whitespace().nth(1).map(str::to_owned);
    let control_short = lazy_boolean_traffic(4, short);
    let control_long = lazy_boolean_traffic(4, long);
    let control_bytes = control_long.0.saturating_sub(control_short.0);
    let control_count = control_long.1.saturating_sub(control_short.1);
    for mode in [0usize, 1, 2, 3] {
        let short_run = lazy_boolean_traffic(mode, short);
        let long_run = lazy_boolean_traffic(mode, long);
        assert_eq!(total(&long_run.2), total(&control_long.2), "mode {mode} computed another total");
        let bytes = long_run.0.saturating_sub(short_run.0);
        let count = long_run.1.saturating_sub(short_run.1);
        assert!(
            bytes <= control_bytes + iterations * 256 && count <= control_count + iterations * 4,
            "mode {mode} added {} bytes / {} allocations over {iterations} iterations (control {control_bytes}/{control_count})",
            bytes.saturating_sub(control_bytes),
            count.saturating_sub(control_count),
        );
    }
    let arm_short = lazy_boolean_traffic(5, short);
    let arm_long = lazy_boolean_traffic(5, long);
    assert_eq!(total(&arm_long.2).as_deref(), Some("667"));
    let arm_bytes = arm_long.0.saturating_sub(arm_short.0);
    let arm_count = arm_long.1.saturating_sub(arm_short.1);
    eprintln!(
        "lazy-boolean-scaling iterations={iterations} control={control_bytes}/{control_count} arm-or={arm_bytes}/{arm_count}",
    );
    assert!(
        arm_bytes <= iterations * 256 && arm_count <= iterations * 4,
        "a match arm with `or` added {arm_bytes} bytes / {arm_count} allocations over {iterations} iterations",
    );
}

#[test]
fn for_and_comprehension_iteration_borrow_shared_lists() {
    let size = 500_000;
    let len = shared_list_iteration_traffic(0, size);
    let for_loop = shared_list_iteration_traffic(1, size);
    let comprehension = shared_list_iteration_traffic(2, size);
    assert_eq!(len.2, format!("{size} 0\n"));
    assert_eq!(for_loop.2, format!("{size} {}\n", shared_list_iteration_sum(size)));
    assert_eq!(comprehension.2, format!("{size} 0\n"));
    // A full copy of the 16 MB list adds at least its backing bytes.
    let slack = 64 * 1024;
    for (name, traffic) in [("for", for_loop), ("comprehension", comprehension)] {
        assert!(
            traffic.0 <= len.0 + slack,
            "{name} iteration allocated {} bytes against {} for a length read",
            traffic.0,
            len.0
        );
        assert!(
            traffic.1 <= len.1 + slack,
            "{name} iteration peaked at {} bytes against {} for a length read",
            traffic.1,
            len.1
        );
    }
}
