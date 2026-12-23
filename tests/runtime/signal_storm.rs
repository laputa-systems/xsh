use super::common::*;

use std::fs;
use std::os::unix::process::{CommandExt, ExitStatusExt};

const TAG_VARIABLE: &str = "XSH_STORM_TAG";
const STALL_BOUND: Duration = Duration::from_secs(10);
const EXIT_CAP: Duration = Duration::from_secs(60);
const CANCEL_BOUND: Duration = Duration::from_secs(10);
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
const STRAGGLER_BOUND: Duration = Duration::from_secs(2);
const FIXED_SEEDS: std::ops::Range<u64> = 0..96;

const PRELUDE: &str = r#"proc mark(dir: Path, name: Str) [fs, error] {
  let n = fs.children(dir)? |> count()
  fp"{dir}/e{n}-{name}".write("")?
}
proc ready(dir: Path) [fs, error] {
  fp"{dir}/ready".write("")?
}
proc registration_gate(dir: Path) [fs, error] {
  fp"{dir}/registered".write("")?
}
"#;

const HANDLES_AND_PIPELINE: &str = r#"proc main(...argv: List[Str]) [fs, process, time, error] {
  let dir = Path(argv[0])
  defer { mark(dir, "outer")? }
  errdefer { mark(dir, "outer-err")? }
  registration_gate(dir)?
  let a = spawn run sleep 0.6 ?
  let b = spawn run sh -c "sleep 0.6 & wait" ?
  ready(dir)?
  run sleep 0.6 | run cat | run cat
}
"#;

const LIVE_STREAM: &str = r#"proc main(...argv: List[Str]) [fs, process, time, error] {
  let dir = Path(argv[0])
  defer { mark(dir, "outer")? }
  errdefer { mark(dir, "outer-err")? }
  registration_gate(dir)?
  let rows = run.stream --text sh -c "while :; do echo row; sleep 0.01; done"
  ready(dir)?
  var n = 0
  for row in rows {
    n = n + 1
    if n == 60 { break }
  }
}
"#;

const PIPELINE_STATUS: &str = r#"proc main(...argv: List[Str]) [fs, process, time, error] {
  let dir = Path(argv[0])
  defer { mark(dir, "outer")? }
  errdefer { mark(dir, "outer-err")? }
  registration_gate(dir)?
  ready(dir)?
  let failing = run.status sh -c "sleep 0.2; exit 7" | run sh -c "cat >/dev/null"
  let broken_pipe = run.status yes | run head -n 3
  print ${failing.success} ${broken_pipe.success}
}
"#;

const PTY_STDIN: &str = r#"proc main(...argv: List[Str]) [fs, process, time, error] {
  let dir = Path(argv[0])
  let pty = unix.open_pty()?
  defer { unix.close_fd(pty.replica)? }
  defer { unix.close_fd(pty.master)? }
  defer { mark(dir, "outer")? }
  errdefer { mark(dir, "outer-err")? }
  registration_gate(dir)?
  ready(dir)?
  let replica = Path(pty.name)
  run sleep 0.6 < $replica
}
"#;

const SIGNAL_HOOK: &str = r#"let dir = Path(args[0])
on INT --pre-cancel=0ms [fs, error] { mark(dir, "hook")? }
on TERM --pre-cancel=0ms [fs, error] { mark(dir, "hook")? }
defer { mark(dir, "outer")? }
errdefer { mark(dir, "outer-err")? }
registration_gate(dir)?
ready(dir)?
run sleep 0.6
"#;

const CLOSED_STDOUT: &str = r#"proc main(...argv: List[Str]) [fs, io, process, time, error] {
  let dir = Path(argv[0])
  defer { mark(dir, "outer")? }
  errdefer { mark(dir, "outer-err")? }
  registration_gate(dir)?
  let rows = run.stream --text sh -c "while :; do echo row; sleep 0.005; done"
  ready(dir)?
  var n = 0
  for row in rows {
    n = n + 1
    print $row
    io.flush_stdout()?
    if n == 4000 { break }
  }
}
"#;

const SPAWN_SETUP: &str = r#"proc main(...argv: List[Str]) [fs, process, time, error] {
  let dir = Path(argv[0])
  defer { mark(dir, "outer")? }
  errdefer { mark(dir, "outer-err")? }
  registration_gate(dir)?
  ready(dir)?
  for i in range(60) {
    let h = spawn run sleep 0.4 ?
    run true | run cat
  }
}
"#;

const RUNNER_KILLED: &str = r#"proc main(...argv: List[Str]) [fs, process, time, error] {
  let dir = Path(argv[0])
  defer { mark(dir, "outer")? }
  errdefer { mark(dir, "outer-err")? }
  let a = spawn run sleep 30 ?
  ready(dir)?
  run sleep 30 | run cat
}
"#;

#[cfg(target_os = "macos")]
const ESCAPED_DESCENDANT: &str = r#"proc main(...argv: List[Str]) [fs, process, time, error] {
  let dir = Path(argv[0])
  ready(dir)?
  let detached = fp"{dir}/detached"
  let script = """python3 -c 'import os,sys; os.setsid(); open(sys.argv[1], "w").close(); os.execlp("sleep", "sleep", "30")' "$0" </dev/null >/dev/null 2>&1 &
while [ ! -e "$0" ]; do sleep 0.01; done"""
  run.status sh -c $script $detached
}
"#;

#[cfg(target_os = "linux")]
const ESCAPED_DESCENDANT: &str = r#"proc main(...argv: List[Str]) [fs, process, time, error] {
  let dir = Path(argv[0])
  ready(dir)?
  let detached = fp"{dir}/detached"
  let script = """setsid sh -c ': > "$0"; exec sleep 30' "$0" </dev/null >/dev/null 2>&1 &
while [ ! -e "$0" ]; do sleep 0.01; done"""
  run.status sh -c $script $detached
}
"#;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Scenario {
    HandlesAndPipeline,
    LiveStream,
    PipelineStatus,
    PtyStdin,
    SignalHook,
    ClosedStdout,
    SpawnSetup,
}

const SCENARIOS: [Scenario; 7] = [
    Scenario::HandlesAndPipeline,
    Scenario::LiveStream,
    Scenario::PipelineStatus,
    Scenario::PtyStdin,
    Scenario::SignalHook,
    Scenario::ClosedStdout,
    Scenario::SpawnSetup,
];

impl Scenario {
    fn body(self) -> &'static str {
        match self {
            Self::HandlesAndPipeline => HANDLES_AND_PIPELINE,
            Self::LiveStream => LIVE_STREAM,
            Self::PipelineStatus => PIPELINE_STATUS,
            Self::PtyStdin => PTY_STDIN,
            Self::SignalHook => SIGNAL_HOOK,
            Self::ClosedStdout => CLOSED_STDOUT,
            Self::SpawnSetup => SPAWN_SETUP,
        }
    }

    fn cancelled_sequence(self) -> &'static [&'static str] {
        match self {
            Self::SignalHook => &["hook", "outer-err", "outer"],
            _ => &["outer-err", "outer"],
        }
    }

    fn completed_sequence(self) -> &'static [&'static str] {
        &["outer"]
    }

    fn completed_stdout(self) -> Option<&'static str> {
        match self {
            Self::PipelineStatus => Some("y\ny\ny\nfalse true\n"),
            _ => None,
        }
    }
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
}

#[derive(Clone, Copy, Debug)]
struct Injection {
    signal: i32,
    after: Duration,
}

#[derive(Clone, Copy, Debug)]
struct Plan {
    seed: u64,
    scenario: Scenario,
    first: Option<Injection>,
    second: Option<Injection>,
    close_stdout_after: Option<Duration>,
}

impl Plan {
    fn from_seed(seed: u64) -> Self {
        let mut rng = SplitMix64(seed);
        let scenario = SCENARIOS[rng.below(SCENARIOS.len() as u64) as usize];
        let micros = |rng: &mut SplitMix64| {
            let ceiling = if rng.below(3) == 0 { 5_000 } else { 350_000 };
            Duration::from_micros(rng.below(ceiling))
        };
        let signal = |rng: &mut SplitMix64| {
            if rng.below(2) == 0 { libc::SIGINT } else { libc::SIGTERM }
        };
        let signalled = rng.below(5) != 0;
        let first = signalled.then(|| Injection {
            signal: signal(&mut rng),
            after: micros(&mut rng),
        });
        let second = (signalled && rng.below(4) == 0).then(|| Injection {
            signal: signal(&mut rng),
            after: Duration::from_micros(rng.below(80_000)),
        });
        let close_stdout_after = (scenario == Scenario::ClosedStdout).then(|| micros(&mut rng));
        let first = if scenario == Scenario::ClosedStdout { None } else { first };
        let second = if first.is_some() { second } else { None };
        Self { seed, scenario, first, second, close_stdout_after }
    }
}

#[derive(Debug)]
struct GatedSignals {
    acknowledged: bool,
    sent: u8,
}

#[derive(Debug)]
struct Outcome {
    exit: std::process::ExitStatus,
    stdout: Vec<u8>,
    ready: bool,
    markers: Vec<String>,
    elapsed: Duration,
    signaled_at: Option<Duration>,
    gated_signals: Option<GatedSignals>,
    stderr: String,
}

fn tag_for(seed: u64) -> String {
    format!("{}-{seed}", std::process::id())
}

#[cfg(target_os = "linux")]
fn live_tagged_processes(tag: &str) -> Vec<(i32, String)> {
    let needle = format!("{TAG_VARIABLE}={tag}\0").into_bytes();
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        panic!("/proc is not readable");
    };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<i32>().ok()) else {
            continue;
        };
        let Ok(environ) = fs::read(entry.path().join("environ")) else {
            continue;
        };
        if !environ.windows(needle.len()).any(|window| window == needle.as_slice()) {
            continue;
        }
        let Ok(stat) = fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        let Some(after_name) = stat.rsplit_once(')').map(|(_, rest)| rest.trim_start()) else {
            continue;
        };
        if after_name.starts_with('Z') {
            continue;
        }
        let comm = fs::read_to_string(entry.path().join("comm")).unwrap_or_default();
        found.push((pid, comm.trim().to_owned()));
    }
    found
}

#[cfg(target_os = "macos")]
#[path = "mac_processes.rs"]
mod mac_processes;

#[cfg(target_os = "macos")]
fn live_tagged_processes(tag: &str) -> Vec<(i32, String)> {
    let dir = PathBuf::from(format!(".work/tmp/storm-{tag}"));
    let dir = dir.canonicalize().expect("canonical storm directory");
    mac_processes::live_processes(&dir)
}

fn kill_tagged(tag: &str) {
    for (pid, _) in live_tagged_processes(tag) {
        unsafe {
            libc::kill(pid, libc::SIGKILL);
        }
    }
}

struct Bystander(Child);

impl Bystander {
    fn start() -> Self {
        let child = Command::new("sleep")
            .arg("120")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .expect("start bystander");
        Self(child)
    }

    fn alive(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }
}

impl Drop for Bystander {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Clone, Copy, Debug)]
struct Liveness {
    stall: Duration,
    cap: Duration,
}

const STORM_LIVENESS: Liveness = Liveness { stall: STALL_BOUND, cap: EXIT_CAP };

#[derive(Debug, Eq, PartialEq)]
struct Progress {
    stdout_bytes: usize,
    markers: usize,
    processes: Vec<i32>,
}

fn progress(stdout_bytes: &AtomicUsize, markers_dir: &Path, tag: &str) -> Progress {
    let mut processes: Vec<i32> = live_tagged_processes(tag).into_iter().map(|(pid, _)| pid).collect();
    processes.sort_unstable();
    Progress {
        stdout_bytes: stdout_bytes.load(Ordering::SeqCst),
        markers: fs::read_dir(markers_dir).map_or(0, |entries| entries.count()),
        processes,
    }
}

fn execute(plan: &Plan, body: &str) -> Outcome {
    execute_with(plan, body, STORM_LIVENESS)
}

fn execute_with(plan: &Plan, body: &str, liveness: Liveness) -> Outcome {
    execute_with_signal_gate(plan, body, liveness, false)
}

fn execute_with_signal_gate(plan: &Plan, body: &str, liveness: Liveness, gated: bool) -> Outcome {
    let dir = PathBuf::from(format!(".work/tmp/storm-{}-{}", std::process::id(), plan.seed));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create marker directory");
    let dir = dir.canonicalize().expect("canonical marker directory");
    let script = dir.join("scenario.xsh");
    let markers_dir = dir.join("marks");
    fs::create_dir_all(&markers_dir).expect("create marks");
    fs::write(&script, format!("{PRELUDE}{body}")).expect("write scenario");

    let tag = tag_for(plan.seed);
    let started = Instant::now();
    let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
    #[cfg(target_os = "macos")]
    command.current_dir(&dir);
    // xsh keeps an inherited ignored disposition, and a shell starts
    // background jobs with SIGINT ignored.
    unsafe {
        command.pre_exec(|| {
            libc::signal(libc::SIGINT, libc::SIG_DFL);
            libc::signal(libc::SIGTERM, libc::SIG_DFL);
            Ok(())
        });
    }
    let mut child = command
        .arg(&script)
        .arg(&markers_dir)
        .env(TAG_VARIABLE, &tag)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(fs::File::create(dir.join("stderr")).expect("create xsh stderr"))
        .process_group(0)
        .spawn()
        .expect("start xsh");
    let pid = child.id() as libc::pid_t;
    let mut stdout = child.stdout.take().expect("xsh stdout");
    let (sender, receiver) = std::sync::mpsc::channel::<Vec<u8>>();
    let close_after = plan.close_stdout_after;
    let stdout_bytes = Arc::new(AtomicUsize::new(0));
    let read_bytes = Arc::clone(&stdout_bytes);
    let reader = std::thread::spawn(move || {
        let reader_started = Instant::now();
        let mut collected = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            if close_after.is_some_and(|after| reader_started.elapsed() >= after) {
                break;
            }
            match stdout.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    collected.extend_from_slice(&chunk[..count]);
                    read_bytes.fetch_add(count, Ordering::SeqCst);
                }
            }
        }
        drop(stdout);
        let _ = sender.send(collected);
    });

    let mut pending: Vec<Injection> = Vec::new();
    if let Some(first) = plan.first {
        pending.push(first);
        if let Some(second) = plan.second {
            // The ungated callers retain elapsed-from-launch scheduling.
            // A gated storm schedules escalation from the actual first send.
            let after = if gated { second.after } else { first.after + second.after };
            pending.push(Injection { signal: second.signal, after });
        }
    }
    let mut signaled_at = None;
    let mut signals_sent = 0;
    let registered = markers_dir.join("registered");
    let mut injection_origin = (!gated).then_some(Duration::ZERO);
    let mut observed = progress(&stdout_bytes, &markers_dir, &tag);
    let mut last_progress = started;
    let mut next_sample = started + PROGRESS_INTERVAL;
    let exit = loop {
        if let Some(status) = child.try_wait().expect("poll xsh") {
            break status;
        }
        let now = Instant::now();
        let elapsed = now - started;
        if now >= next_sample {
            next_sample = now + PROGRESS_INTERVAL;
            let current = progress(&stdout_bytes, &markers_dir, &tag);
            if current != observed {
                observed = current;
                last_progress = now;
            }
        }
        let stalled = now - last_progress;
        if stalled > liveness.stall || elapsed > liveness.cap {
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
            kill_tagged(&tag);
            let status = child.wait().expect("reap killed xsh");
            reader.join().expect("join reader");
            panic!(
                "seed {} {:?} did not exit: no progress for {stalled:?} after {elapsed:?} (stall bound {:?}, cap {:?}, {status}); last progress {observed:?}; plan {plan:?}",
                plan.seed, plan.scenario, liveness.stall, liveness.cap
            );
        }
        // The first gated delay starts when the registration acknowledgement
        // is observed. Later due times cannot overtake the first injection.
        if injection_origin.is_none() && !pending.is_empty() && registered.exists() {
            injection_origin = Some(started.elapsed());
        }
        if let Some(origin) = injection_origin
            && pending.first().is_some_and(|injection| elapsed.saturating_sub(origin) >= injection.after)
        {
            let injection = pending.remove(0);
            let delivered = unsafe { libc::kill(pid, injection.signal) } == 0;
            if gated {
                if delivered {
                    signals_sent += 1;
                    let sent = started.elapsed();
                    signaled_at.get_or_insert(sent);
                    injection_origin = Some(sent);
                } else {
                    // Without a successful first send, there is nothing to escalate.
                    pending.clear();
                }
            } else {
                signaled_at.get_or_insert(elapsed);
            }
        }
        std::thread::sleep(Duration::from_micros(500));
    };
    let elapsed = started.elapsed();
    let stdout = receiver.recv_timeout(STALL_BOUND).unwrap_or_default();
    let _ = reader.join();

    let ready = markers_dir.join("ready").exists();
    let mut numbered: Vec<(u64, String)> = Vec::new();
    for entry in fs::read_dir(&markers_dir).expect("read marks").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(rest) = name.strip_prefix('e')
            && let Some((index, label)) = rest.split_once('-')
        {
            numbered.push((index.parse().expect("marker index"), label.to_owned()));
        }
    }
    numbered.sort();
    Outcome {
        exit,
        stdout,
        ready,
        markers: numbered.into_iter().map(|(_, label)| label).collect(),
        elapsed,
        signaled_at,
        gated_signals: gated.then(|| GatedSignals { acknowledged: registered.exists(), sent: signals_sent }),
        stderr: fs::read_to_string(dir.join("stderr")).unwrap_or_default(),
    }
}

fn check_cleanup_sequence(
    plan: &Plan,
    exited_cancelled: bool,
    ready: bool,
    markers: &[String],
) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for marker in markers {
        if !seen.insert(marker.as_str()) {
            return Err(format!("cleanup `{marker}` ran more than once: {markers:?}"));
        }
    }
    let expected = if exited_cancelled {
        plan.scenario.cancelled_sequence()
    } else {
        plan.scenario.completed_sequence()
    };
    let escalated = plan.second.is_some() || !ready;
    let hook_may_be_absent = plan.scenario == Scenario::SignalHook;
    let ran = match expected.split_first() {
        Some((&"hook", without_hook)) if hook_may_be_absent && escalated && markers.first().is_none_or(|first| first != "hook") => {
            without_hook
        }
        _ => expected,
    };
    let matches_prefix = markers.len() <= ran.len() && markers.iter().zip(ran).all(|(marker, want)| marker == want);
    if !matches_prefix {
        return Err(format!("cleanup order {markers:?} is not a prefix of {expected:?}"));
    }
    if !escalated && !hook_may_be_absent && markers.len() != expected.len() {
        return Err(format!("cleanup {markers:?} is incomplete against {expected:?}"));
    }
    if !escalated && hook_may_be_absent && markers.len() + 1 < expected.len() {
        return Err(format!("cleanup {markers:?} is incomplete against {expected:?}"));
    }
    Ok(())
}

fn check_ownership(tag: &str, bystander: &mut Bystander) -> Result<(), String> {
    let deadline = Instant::now() + STRAGGLER_BOUND;
    let mut survivors = live_tagged_processes(tag);
    while !survivors.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
        survivors = live_tagged_processes(tag);
    }
    if !survivors.is_empty() {
        kill_tagged(tag);
        return Err(format!("xsh left live processes behind: {survivors:?}"));
    }
    if !bystander.alive() {
        return Err("a bystander outside the run was signalled".to_owned());
    }
    Ok(())
}

fn cleanup_context(plan: &Plan, ready: bool, gate: Option<&GatedSignals>) -> Result<(Plan, bool), String> {
    let Some(gate) = gate else { return Ok((*plan, ready)) };
    if !gate.acknowledged {
        return Err("xsh never acknowledged the cleanup registration gate".to_owned());
    }
    let second = plan.second.filter(|_| gate.sent == 2);
    Ok((Plan { second, ..*plan }, true))
}

fn check_outcome(plan: &Plan, tag: &str, outcome: &Outcome, bystander: &mut Bystander) -> Result<(), String> {
    let gate = outcome.gated_signals.as_ref();
    // A gated failure must still be checked for escaped children before
    // its private working directory is removed by the caller.
    if gate.is_some() {
        check_ownership(tag, bystander)?;
    }
    let (cleanup_plan, cleanup_ready) = cleanup_context(plan, outcome.ready, gate)?;
    let cancelled = outcome.exit.code() == Some(3);
    let completed = outcome.exit.code() == Some(0);
    let signalled_before_handlers = gate.is_none() && outcome.exit.signal().is_some() && !outcome.ready;
    let killed_after_teardown = cleanup_ready
        && outcome.exit.signal().is_some_and(|signal| {
            cleanup_plan.second.is_some_and(|second| second.signal == signal)
        });
    let closed_stdout_failure = plan.scenario == Scenario::ClosedStdout
        && matches!(outcome.exit.code(), Some(1 | 3));
    if !(cancelled || completed || signalled_before_handlers || killed_after_teardown || closed_stdout_failure) {
        return Err(format!(
            "unexpected exit {:?} (signal {:?}, ready {})",
            outcome.exit.code(),
            outcome.exit.signal(),
            outcome.ready
        ));
    }
    if outcome.elapsed > EXIT_CAP {
        return Err(format!("the run took {:?}", outcome.elapsed));
    }
    if let Some(signaled) = outcome.signaled_at
        && outcome.elapsed.saturating_sub(signaled) > CANCEL_BOUND
    {
        return Err(format!("xsh exited {:?} after the first signal", outcome.elapsed - signaled));
    }
    if gate.is_none() {
        check_ownership(tag, bystander)?;
    }
    if signalled_before_handlers {
        if outcome.markers.is_empty() {
            return Ok(());
        }
        return Err("a run killed before readiness still ran cleanup".to_owned());
    }
    if killed_after_teardown {
        let settled = Plan { second: None, ..cleanup_plan };
        return check_cleanup_sequence(&settled, true, true, &outcome.markers);
    }
    if !outcome.ready && !cancelled {
        return Err(format!("a script that never became ready exited {:?}", outcome.exit.code()));
    }
    check_cleanup_sequence(&cleanup_plan, cancelled || closed_stdout_failure, cleanup_ready, &outcome.markers)?;
    if completed
        && plan.close_stdout_after.is_none()
        && let Some(want) = plan.scenario.completed_stdout()
        && String::from_utf8_lossy(&outcome.stdout) != want
    {
        return Err(format!("pipeline output {:?} differs from {want:?}", String::from_utf8_lossy(&outcome.stdout)));
    }
    Ok(())
}

fn run_seed(seed: u64) {
    let plan = Plan::from_seed(seed);
    let mut bystander = Bystander::start();
    let outcome = execute_with_signal_gate(&plan, plan.scenario.body(), STORM_LIVENESS, true);
    let verdict = check_outcome(&plan, &tag_for(seed), &outcome, &mut bystander);
    let _ = fs::remove_dir_all(format!(".work/tmp/storm-{}", tag_for(seed)));
    if let Err(reason) = verdict {
        panic!("signal storm seed {seed} failed: {reason}\nplan {plan:?}\noutcome {outcome:?}\nxsh stderr: {}", outcome.stderr);
    }
}

#[test]
fn signal_storm_leaves_no_orphans_and_runs_cleanup_once_in_order() {
    for seed in FIXED_SEEDS {
        run_seed(seed);
    }
}

const REGISTRATION_PHASES: &str = r#"proc main(...argv: List[Str]) [fs, time, error] {
  let dir = Path(argv[0])
  GATE_BEFORE
  defer { mark(dir, "outer")? }
  GATE_BETWEEN
  errdefer { mark(dir, "outer-err")? }
  GATE_AFTER
  ready(dir)?
}
"#;

#[test]
fn signal_storm_checks_cleanup_at_each_registration_phase() {
    let cases: [(&str, &[&str]); 3] = [
        ("GATE_BEFORE", &[]),
        ("GATE_BETWEEN", &["outer"]),
        ("GATE_AFTER", &["outer-err", "outer"]),
    ];
    for (index, (phase, expected)) in cases.iter().copied().enumerate() {
        let mut body = REGISTRATION_PHASES.to_owned();
        for (slot, _) in cases {
            // This phase cannot advance to the next registration or publish
            // readiness while the parent is deciding when to send the signal.
            let replacement = if phase == slot { "registration_gate(dir)?\n  time.sleep(1h)?" } else { "" };
            body = body.replace(slot, replacement);
        }
        for (offset, signal) in [libc::SIGINT, libc::SIGTERM].into_iter().enumerate() {
            let plan = Plan {
                seed: 9_000_700 + (index * 2 + offset) as u64,
                scenario: Scenario::SpawnSetup,
                first: Some(Injection { signal, after: Duration::ZERO }),
                second: None,
                close_stdout_after: None,
            };
            let mut bystander = Bystander::start();
            let outcome = execute_with_signal_gate(&plan, &body, STORM_LIVENESS, true);
            let tag = tag_for(plan.seed);
            let ownership = check_ownership(&tag, &mut bystander);
            let _ = fs::remove_dir_all(format!(".work/tmp/storm-{tag}"));
            assert!(outcome.gated_signals.as_ref().is_some_and(|gate| gate.acknowledged && gate.sent == 1), "{phase}: {outcome:?}");
            assert_eq!(outcome.exit.code(), Some(3), "{phase}: {outcome:?}");
            assert!(!outcome.ready, "{phase}: {outcome:?}");
            assert!(outcome.stdout.is_empty() && outcome.stderr.is_empty(), "{phase}: {outcome:?}");
            assert!(outcome.markers.iter().map(String::as_str).eq(expected.iter().copied()), "{phase}: {outcome:?}");
            assert!(ownership.is_ok(), "{phase}: {ownership:?}");
        }
    }
}

const HUNG: &str = r#"proc main(...argv: List[Str]) [fs, time, error] {
  ready(Path(argv[0]))?
  time.sleep(1h)?
}
"#;

const SLOW_BUT_PROGRESSING: &str = r#"proc main(...argv: List[Str]) [fs, io, time, error] {
  ready(Path(argv[0]))?
  for i in range(8) {
    print $i
    io.flush_stdout()?
    time.sleep(400ms)?
  }
}
"#;

#[test]
fn signal_storm_liveness_fails_a_hung_run_and_keeps_a_slow_one() {
    let plan = |seed| Plan { seed, scenario: Scenario::HandlesAndPipeline, first: None, second: None, close_stdout_after: None };
    let short = Liveness { stall: Duration::from_secs(1), cap: EXIT_CAP };
    let hung = plan(9_000_040);
    let failure = std::panic::catch_unwind(|| execute_with(&hung, HUNG, short))
        .expect_err("a run with no progress must fail");
    let _ = fs::remove_dir_all(format!(".work/tmp/storm-{}", tag_for(hung.seed)));
    let message = failure.downcast_ref::<String>().expect("panic message");
    assert!(message.contains("no progress for"), "{message}");
    let slow = plan(9_000_041);
    let outcome = execute_with(&slow, SLOW_BUT_PROGRESSING, short);
    let _ = fs::remove_dir_all(format!(".work/tmp/storm-{}", tag_for(slow.seed)));
    assert_eq!(outcome.exit.code(), Some(0), "{outcome:?}");
    assert!(outcome.elapsed > short.stall, "{outcome:?}");
}

#[test]
fn signal_storm_plans_are_a_function_of_the_seed() {
    for seed in FIXED_SEEDS {
        assert_eq!(format!("{:?}", Plan::from_seed(seed)), format!("{:?}", Plan::from_seed(seed)));
    }
    let scenarios: std::collections::BTreeSet<_> = FIXED_SEEDS
        .map(|seed| format!("{:?}", Plan::from_seed(seed).scenario))
        .collect();
    assert_eq!(scenarios.len(), SCENARIOS.len());
}

#[test]
fn signal_storm_oracle_rejects_a_descendant_that_escapes_cleanup() {
    let plan = Plan {
        seed: 9_000_001,
        scenario: Scenario::HandlesAndPipeline,
        first: None,
        second: None,
        close_stdout_after: None,
    };
    let mut bystander = Bystander::start();
    let outcome = execute(&plan, ESCAPED_DESCENDANT);
    let verdict = check_outcome(&plan, &tag_for(plan.seed), &outcome, &mut bystander);
    kill_tagged(&tag_for(plan.seed));
    let _ = fs::remove_dir_all(format!(".work/tmp/storm-{}", tag_for(plan.seed)));
    let reason = verdict.expect_err("an escaped descendant must fail the oracle");
    assert!(reason.contains("live processes"), "{reason}\nxsh stderr: {}", outcome.stderr);
}

#[test]
fn signal_storm_oracle_rejects_duplicated_and_reordered_cleanup() {
    let plan = Plan {
        seed: 9_000_002,
        scenario: Scenario::HandlesAndPipeline,
        first: None,
        second: None,
        close_stdout_after: None,
    };
    let owned = |labels: &[&str]| labels.iter().map(|label| (*label).to_owned()).collect::<Vec<_>>();
    let scenario = plan.scenario;
    assert!(check_cleanup_sequence(&plan, true, true, &owned(scenario.cancelled_sequence())).is_ok());
    assert!(check_cleanup_sequence(&plan, true, true, &owned(&["outer", "outer-err"])).is_err());
    assert!(check_cleanup_sequence(&plan, true, true, &owned(&["outer-err", "outer", "outer"])).is_err());
    assert!(check_cleanup_sequence(&plan, true, true, &owned(&["outer-err"])).is_err());
    assert!(check_cleanup_sequence(&plan, true, true, &owned(scenario.completed_sequence())).is_err());

    let injection = Injection { signal: libc::SIGINT, after: Duration::ZERO };
    let hooked = Plan { scenario: Scenario::SignalHook, first: Some(injection), second: Some(injection), ..plan };
    assert!(check_cleanup_sequence(&hooked, true, true, &owned(&["outer-err", "outer"])).is_ok());
    assert!(check_cleanup_sequence(&hooked, true, true, &owned(&["hook", "outer-err"])).is_ok());
    assert!(check_cleanup_sequence(&hooked, true, true, &owned(&["outer-err", "hook", "outer"])).is_err());
    assert!(check_cleanup_sequence(&hooked, true, true, &owned(&["outer", "outer-err"])).is_err());
    let single = Plan { second: None, ..hooked };
    assert!(check_cleanup_sequence(&single, true, true, &owned(&["outer-err", "outer"])).is_err());
    assert!(check_cleanup_sequence(&single, true, false, &owned(&["outer-err", "outer"])).is_ok());
    assert!(check_cleanup_sequence(&single, true, true, &owned(&["hook", "outer-err", "outer"])).is_ok());
}

#[test]
fn signal_storm_oracle_requires_registered_cleanup_until_escalation_is_sent() {
    let injection = Injection { signal: libc::SIGINT, after: Duration::ZERO };
    let plan = Plan {
        seed: 0,
        scenario: Scenario::SpawnSetup,
        first: Some(injection),
        second: Some(injection),
        close_stdout_after: None,
    };
    let partial = ["outer-err".to_owned()];
    let complete = ["outer-err".to_owned(), "outer".to_owned()];
    assert!(cleanup_context(&plan, false, Some(&GatedSignals { acknowledged: false, sent: 0 })).is_err());
    for sent in [0, 1, 2] {
        let (actual, ready) = cleanup_context(&plan, false, Some(&GatedSignals { acknowledged: true, sent })).unwrap();
        assert!(check_cleanup_sequence(&actual, true, ready, &complete).is_ok());
        assert_eq!(check_cleanup_sequence(&actual, true, ready, &partial).is_ok(), sent == 2);
    }
}

const SIGNAL_INSIDE_OUTER_DEFER: &str = r#"proc main(...argv: List[Str]) [fs, process, error] {
  let dir = Path(argv[0])
  defer {
    process.kill(process.current_pid()?, "SIGNAL")?
    mark(dir, "outer")?
  }
  errdefer { mark(dir, "outer-err")? }
  ready(dir)?
  print "body"
}
"#;

const HOOKED_SIGNAL_INSIDE_OUTER_DEFER: &str = r#"let dir = Path(args[0])
on SIGNAL [fs, error] { mark(dir, "hook")? }
proc main(...argv: List[Str]) [fs, process, error] {
  defer {
    process.kill(process.current_pid()?, "SIGNAL")?
    mark(Path(argv[0]), "outer")?
  }
  errdefer { mark(Path(argv[0]), "outer-err")? }
  ready(Path(argv[0]))?
  print "body"
}
"#;

const SIGNAL_BEFORE_CLEANUP: &str = r#"proc main(...argv: List[Str]) [fs, process, error] {
  let dir = Path(argv[0])
  defer { mark(dir, "outer")? }
  errdefer { mark(dir, "outer-err")? }
  ready(dir)?
  print "body"
  process.kill(process.current_pid()?, "SIGNAL")?
}
"#;

#[test]
fn signal_storm_scope_outcome_is_decided_once_before_cleanup() {
    for (offset, signal) in ["INT", "TERM"].into_iter().enumerate() {
        let plan = |seed| Plan { seed, scenario: Scenario::PipelineStatus, first: None, second: None, close_stdout_after: None };
        let late = plan(9_000_010 + offset as u64);
        let outcome = execute(&late, &SIGNAL_INSIDE_OUTER_DEFER.replace("SIGNAL", signal));
        let _ = fs::remove_dir_all(format!(".work/tmp/storm-{}", tag_for(late.seed)));
        assert_eq!(outcome.exit.code(), Some(0), "{signal} after the outcome: {outcome:?}");
        assert_eq!(outcome.markers, ["outer"], "{signal} after the outcome");
        assert_eq!(outcome.stdout, b"body\n");
        let hooked = plan(9_000_030 + offset as u64);
        let outcome = execute(&hooked, &HOOKED_SIGNAL_INSIDE_OUTER_DEFER.replace("SIGNAL", signal));
        let _ = fs::remove_dir_all(format!(".work/tmp/storm-{}", tag_for(hooked.seed)));
        assert_eq!(outcome.exit.code(), Some(0), "hooked {signal} after the outcome: {outcome:?}");
        assert_eq!(outcome.markers, ["hook", "outer"], "hooked {signal} after the outcome");
        assert_eq!(outcome.stdout, b"body\n");
        let early = plan(9_000_020 + offset as u64);
        let outcome = execute(&early, &SIGNAL_BEFORE_CLEANUP.replace("SIGNAL", signal));
        let _ = fs::remove_dir_all(format!(".work/tmp/storm-{}", tag_for(early.seed)));
        assert_eq!(outcome.exit.code(), Some(3), "{signal} before cleanup: {outcome:?}");
        assert_eq!(outcome.markers, ["outer-err", "outer"], "{signal} before cleanup");
        assert_eq!(outcome.stdout, b"body\n");
    }
}

const CLEANUP_WAITS: &str = r#"
    let t0 = time.monotonic()?
    run sleep 0.3
    print f"waited {time.monotonic()? - t0 >= 250000000}"
    let status = run --accept=[0, 4] sh -c "exit 4"
    print f"run {status.exit_code() ?? -1}"
    let captured = run.capture --text sh -c "echo captured; exit 4"
    print f"capture {captured.stdout.trim()} {captured.status.exit_code() ?? -1}"
    let text = run.text sh -c "echo text"
    print f"text {text.trim()}"
    let piped = run.capture --text printf "a\nb\n" | run wc -l
    print f"pipeline {piped.stdout.trim()} {piped.status.ok}"
    let xs = [1, 2, 3, 4] |> par-map(jobs: 2) { |i| i * 2 }
    print f"par-map {xs.len()}"
    match fs.copy_file(p"/dev/null", fp"{dir}/copy", reflink: "never", overwrite: true) {
      Ok(copied) => print f"copy {copied.bytes}"
      Err(error) => print f"copy failed: {error.message}"
    }
"#;

const WAITS_AFTER_THE_OUTCOME: &str = r#"proc main(...argv: List[Str]) [fs, process, time, error] {
  let dir = Path(argv[0])
  defer {WAITS
    mark(dir, "after")?
  }
  defer {
    process.kill(process.current_pid()?, "SIGNAL")?
    mark(dir, "signaled")?
  }
  errdefer { mark(dir, "outer-err")? }
  ready(dir)?
}
"#;

const WAITS_IN_CANCELLATION_CLEANUP: &str = r#"proc main(...argv: List[Str]) [fs, process, time, error] {
  let dir = Path(argv[0])
  defer {WAITS
    mark(dir, "after")?
    run sh -c "exit 4"
    mark(dir, "after-failing-run")?
  }
  errdefer { mark(dir, "outer-err")? }
  ready(dir)?
  process.kill(process.current_pid()?, "SIGNAL")?
  print "not reached"
}
"#;

const WAITS_IN_A_HOOK: &str = r#"let dir = Path(args[0])
on SIGNAL [fs, process, time, error] {WAITS
  mark(dir, "hook")?
}
defer { mark(dir, "outer")? }
errdefer { mark(dir, "outer-err")? }
ready(dir)?
process.kill(process.current_pid()?, "SIGNAL")?
print "not reached"
"#;

#[test]
fn signal_storm_handled_signal_leaves_cleanup_and_hook_waits_running() {
    let cases: [(&str, &str, i32, &[&str]); 3] = [
        ("after the outcome", WAITS_AFTER_THE_OUTCOME, 0, &["signaled", "after"]),
        ("in cancellation cleanup", WAITS_IN_CANCELLATION_CLEANUP, 3, &["outer-err", "after"]),
        ("in a hook", WAITS_IN_A_HOOK, 3, &["hook", "outer-err", "outer"]),
    ];
    for (offset, signal) in ["INT", "TERM"].into_iter().enumerate() {
        for (index, (name, script, status, markers)) in cases.into_iter().enumerate() {
            let plan = Plan {
                seed: 9_000_100 + 10 * offset as u64 + index as u64,
                scenario: Scenario::PipelineStatus,
                first: None,
                second: None,
                close_stdout_after: None,
            };
            let body = script.replace("WAITS", CLEANUP_WAITS).replace("SIGNAL", signal);
            let outcome = execute(&plan, &body);
            let _ = fs::remove_dir_all(format!(".work/tmp/storm-{}", tag_for(plan.seed)));
            assert_eq!(outcome.exit.code(), Some(status), "{signal} {name}: {outcome:?}");
            assert_eq!(outcome.markers, markers, "{signal} {name}");
            assert_eq!(
                String::from_utf8_lossy(&outcome.stdout),
                "waited true\nrun 4\ncapture captured 4\ntext text\npipeline 2 true\npar-map 4\ncopy 0\n",
                "{signal} {name}: {outcome:?}"
            );
        }
    }
}

#[cfg(target_os = "linux")]
const POLL_IN_CLEANUP: &str = r#"
    tempdir root {
      let fifo = fp"{root}/poll"
      fs.mkfifo(fifo, mode: 384)
      let reader = unix.open_fd(fifo, nonblock: true)?
      defer unix.close_fd(reader)
      let writer = unix.open_fd(fifo, write: true, nonblock: true)?
      defer unix.close_fd(writer)
      let started = time.monotonic()?
      assert unix.poll_fds([{fd: reader, events: ["readable"]}], 60ms)? == []
      assert time.monotonic()? - started >= 60000000
      print "poll completed"
    }
"#;

#[cfg(target_os = "linux")]
#[test]
fn signal_storm_poll_fds_completes_during_protected_cleanup() {
    let cases: [(&str, i32, &[&str]); 2] = [
        (WAITS_AFTER_THE_OUTCOME, 0, &["signaled", "after"]),
        (WAITS_IN_CANCELLATION_CLEANUP, 3, &["outer-err", "after"]),
    ];
    for (offset, signal) in ["INT", "TERM"].into_iter().enumerate() {
        for (index, (script, status, markers)) in cases.into_iter().enumerate() {
            let plan = Plan {
                seed: 9_000_300 + 10 * offset as u64 + index as u64,
                scenario: Scenario::PipelineStatus,
                first: None,
                second: None,
                close_stdout_after: None,
            };
            let body = script.replace("WAITS", POLL_IN_CLEANUP)
                .replace("SIGNAL", signal)
                .replace("[fs, process, time, error]", "[fs, process, time, net, error]");
            let outcome = execute(&plan, &body);
            let _ = fs::remove_dir_all(format!(".work/tmp/storm-{}", tag_for(plan.seed)));
            assert_eq!(outcome.exit.code(), Some(status), "{signal}: {outcome:?}");
            assert_eq!(outcome.markers, markers, "{signal}: {outcome:?}");
            assert_eq!(outcome.stdout, b"poll completed\n", "{signal}: {outcome:?}");
        }
    }
}


#[cfg(target_os = "linux")]
fn network_cleanup_capture_tail(path: &Path) -> std::io::Result<String> {
    use std::io::{Seek, SeekFrom};

    const LIMIT: u64 = 4096;
    let mut file = fs::File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(LIMIT);
    file.seek(SeekFrom::Start(start))?;
    let mut tail = Vec::new();
    file.take(LIMIT).read_to_end(&mut tail)?;
    Ok(String::from_utf8_lossy(&tail).into_owned())
}

#[cfg(target_os = "linux")]
#[test]
fn signal_storm_network_job_continues_and_escalates_during_cleanup() {
    use std::net::TcpListener;

    // The listener and accepted response socket are owned by this test, not
    // by XSH or any process that its cancellation can reap.
    struct OwnedChild(Child);
    impl Drop for OwnedChild {
        fn drop(&mut self) {
            if matches!(self.0.try_wait(), Ok(None)) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
    }

    const SCRIPT: &str = r#"let acknowledged = Path(args[0])
on USR1 [fs, io, error] {
  acknowledged.write("hook")?
  print "hook"
}
defer {
  let job = net.start({method: "GET", url: args[1]})?
  let response = job.wait()?
  assert response.body == b"network cleanup"
  print "network cleanup"
}
if args[2] == "handled" {
  process.kill(process.current_pid()?, signal: "USR1")?
  for _ in range(200) { time.sleep(10ms) }
  print "unexpected body"
} else {
  print "body"
}
"#;
    const RESPONSE: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 15\r\nConnection: close\r\n\r\nnetwork cleanup";
    const BOUND: Duration = Duration::from_secs(10);

    for (mode, escalate, expected_status, expected_output) in [
        ("outcome", false, 0, "body\nhook\nnetwork cleanup\n"),
        ("handled", false, 128 + libc::SIGUSR1, "hook\nnetwork cleanup\n"),
        ("outcome", true, 128 + libc::SIGUSR1, "body\nhook\n"),
        ("handled", true, 128 + libc::SIGUSR1, "hook\n"),
    ] {
        let dir = tempfile::tempdir().expect("create network cleanup fixture");
        let script = dir.path().join("fixture.xsh");
        let acknowledged = dir.path().join("acknowledged");
        let output = dir.path().join("stdout");
        let errors = dir.path().join("stderr");
        fs::write(&script, SCRIPT).expect("write network cleanup fixture");

        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback peer");
        listener.set_nonblocking(true).expect("set listener nonblocking");
        let addr = listener.local_addr().expect("loopback address");
        let mut child = OwnedChild(Command::new(cargo_env!("CARGO_BIN_EXE_xsh"))
            .arg(&script)
            .arg(&acknowledged)
            .arg(format!("http://{addr}/cleanup"))
            .arg(mode)
            .env("NO_PROXY", "*")
            .env("no_proxy", "*")
            .stdin(Stdio::null())
            .stdout(fs::File::create(&output).expect("create stdout capture"))
            .stderr(fs::File::create(&errors).expect("create stderr capture"))
            .spawn()
            .expect("start network cleanup fixture"));
        let signal = |child: &Child, signal| {
            let sent = unsafe { libc::kill(child.id() as libc::pid_t, signal) };
            assert_eq!(sent, 0, "{mode}: could not signal owned XSH child");
        };

        let request_deadline = Instant::now() + BOUND;
        let mut peer = loop {
            match listener.accept() {
                Ok((peer, _)) => break peer,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(
                        child.0.try_wait().expect("poll network cleanup child").is_none()
                            && Instant::now() < request_deadline,
                        "{mode}: XSH did not connect: {}",
                        fs::read_to_string(&errors).unwrap_or_default(),
                    );
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("{mode}: accept failed: {error}"),
            }
        };
        peer.set_nonblocking(false).expect("set peer blocking");
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let remaining = request_deadline.saturating_duration_since(Instant::now());
            assert!(!remaining.is_zero() && request.len() < 4096, "{mode}: incomplete request");
            peer.set_read_timeout(Some(remaining)).expect("set request timeout");
            let mut byte = [0];
            peer.read_exact(&mut byte).expect("read request");
            request.push(byte[0]);
        }
        assert!(request.starts_with(b"GET /cleanup HTTP/1."), "{mode}: {request:?}");

        if mode == "outcome" {
            signal(&child.0, libc::SIGUSR1);
        }
        let acknowledgment_deadline = Instant::now() + BOUND;
        while fs::read(&acknowledged).as_deref().ok() != Some(b"hook") {
            assert!(
                child.0.try_wait().expect("poll signal acknowledgment").is_none()
                    && Instant::now() < acknowledgment_deadline,
                "{mode}: XSH did not acknowledge the first signal: {}",
                fs::read_to_string(&errors).unwrap_or_default(),
            );
            std::thread::sleep(Duration::from_millis(10));
        }

        if escalate {
            signal(&child.0, libc::SIGTERM);
        } else {
            peer.set_write_timeout(Some(BOUND)).expect("set response timeout");
            peer.write_all(RESPONSE).expect("release exact network response");
        }
        // In the escalation cases keep the peer open and withhold all bytes
        // until XSH has exited, so EOF cannot wake the wait instead.
        let status = wait_child_status(&mut child.0, BOUND);
        drop(peer);

        assert_eq!(
            status.code(),
            Some(expected_status),
            "{mode}, escalate={escalate}; complete loopback request and first hook acknowledged; \
             stdout tail (up to 4096 bytes): {:?}; stderr tail (up to 4096 bytes): {:?}",
            network_cleanup_capture_tail(&output),
            network_cleanup_capture_tail(&errors),
        );
        assert_eq!(fs::read_to_string(&output).expect("read stdout"), expected_output);
        let stderr = fs::read_to_string(&errors).expect("read stderr");
        if escalate {
            let mut lines = stderr.lines();
            assert_eq!(lines.next(), Some("signal TERM escalated cleanup after USR1"));
            if mode == "handled" {
                let failure = lines.next().expect("handled cancellation reports a cleanup abort");
                assert!(failure.starts_with("cleanup error [abort] at "), "{failure}");
                assert!(failure.ends_with(&format!("script aborted with status {expected_status}")), "{failure}");
            }
            assert_eq!(lines.next(), None, "{stderr}");
        } else {
            assert!(stderr.is_empty(), "{stderr}");
        }
    }
}

const HOOK_ENDING_AFTER_THE_OUTCOME: &str = r#"let dir = Path(args[0])
on SIGNAL [fs, process, error] {
  mark(dir, "hook")?
  HOOK_END
}
proc main(...argv: List[Str]) [fs, process, error] {
  defer { mark(Path(argv[0]), "outer")? }
  errdefer { mark(Path(argv[0]), "outer-err")? }
  defer {
    process.kill(process.current_pid()?, "SIGNAL")?
    mark(Path(argv[0]), "interrupted")?
  }
  ready(Path(argv[0]))?
  print "body"
}
"#;

#[test]
fn signal_storm_hook_ending_with_a_nonzero_status_fails_a_decided_success() {
    let cases: [(&str, &str, i32, &[&str]); 3] = [
        ("exit 5", "exit 5", 5, &["hook", "outer-err", "outer"]),
        ("failure", "let parsed: Int = \"a\" as Int", 3, &["hook", "outer-err", "outer"]),
        ("exit 0", "exit 0", 0, &["hook", "interrupted", "outer"]),
    ];
    for (offset, signal) in ["INT", "TERM"].into_iter().enumerate() {
        for (index, (name, end, status, markers)) in cases.into_iter().enumerate() {
            let plan = Plan {
                seed: 9_000_200 + 10 * offset as u64 + index as u64,
                scenario: Scenario::PipelineStatus,
                first: None,
                second: None,
                close_stdout_after: None,
            };
            let body = HOOK_ENDING_AFTER_THE_OUTCOME.replace("HOOK_END", end).replace("SIGNAL", signal);
            let outcome = execute(&plan, &body);
            let _ = fs::remove_dir_all(format!(".work/tmp/storm-{}", tag_for(plan.seed)));
            assert_eq!(outcome.exit.code(), Some(status), "{signal} hook {name}: {outcome:?}");
            assert_eq!(outcome.markers, markers, "{signal} hook {name}");
            assert_eq!(outcome.stdout, b"body\n", "{signal} hook {name}");
            let diagnostic = format!("signal {signal} hook ended cleanup with status 5");
            let observed = outcome.stderr.lines().filter(|line| *line == diagnostic).count();
            assert_eq!(observed, usize::from(name == "exit 5"), "{outcome:?}");
        }
    }
}

#[cfg(target_os = "linux")]
fn process_group(pid: i32) -> Option<i32> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, rest) = stat.rsplit_once(')')?;
    rest.split_whitespace().nth(2)?.parse().ok()
}

#[cfg(target_os = "macos")]
fn process_group(pid: i32) -> Option<i32> {
    let group = unsafe { libc::getpgid(pid) };
    (group >= 0).then_some(group)
}

#[test]
fn signal_storm_runner_sigkill_runs_no_cleanup_and_leaves_owned_groups_running() {
    let dir = PathBuf::from(format!(".work/tmp/storm-{}-sigkill", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("marks")).expect("create marks");
    let dir = dir.canonicalize().expect("canonical marker directory");
    let markers_dir = dir.join("marks");
    let script = dir.join("scenario.xsh");
    fs::write(&script, format!("{PRELUDE}{RUNNER_KILLED}")).expect("write scenario");
    let tag = format!("{}-sigkill", std::process::id());
    let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
    #[cfg(target_os = "macos")]
    command.current_dir(&dir);
    let mut child = command
        .arg(&script)
        .arg(&markers_dir)
        .env(TAG_VARIABLE, &tag)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .expect("start xsh");
    let pid = child.id() as i32;
    let started = Instant::now();
    let mut owned = Vec::new();
    let mut groups = Vec::new();
    while started.elapsed() < EXIT_CAP {
        owned = live_tagged_processes(&tag).into_iter().filter(|(found, _)| *found != pid).collect::<Vec<_>>();
        groups = owned.iter().map(|(found, _)| process_group(*found)).collect();
        let grouped = groups.iter().all(|group| group.is_some_and(|group| group != pid));
        if markers_dir.join("ready").exists() && owned.len() == 3 && grouped {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    unsafe {
        libc::kill(pid, libc::SIGKILL);
    }
    let status = child.wait().expect("reap killed xsh");
    std::thread::sleep(Duration::from_millis(200));
    let survivors: Vec<_> = live_tagged_processes(&tag).into_iter().map(|(found, _)| found).collect();
    let markers: Vec<_> = fs::read_dir(&markers_dir)
        .expect("read marks")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    kill_tagged(&tag);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(owned.len(), 3, "spawned sleep and the two pipeline stages run before the kill: {owned:?}");
    assert!(
        groups.iter().all(|group| group.is_some_and(|group| group != pid)),
        "owned children run outside the runner's process group: {groups:?}"
    );
    assert_eq!(status.signal(), Some(libc::SIGKILL));
    assert_eq!(markers, vec!["ready".to_owned()], "SIGKILL runs no defer or errdefer");
    let mut expected: Vec<_> = owned.iter().map(|(found, _)| *found).collect();
    expected.sort_unstable();
    let mut survivors = survivors;
    survivors.sort_unstable();
    assert_eq!(survivors, expected, "owned process groups outlive a SIGKILLed runner");
}
