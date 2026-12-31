use crate::modules::time::{format_epoch_ms_utc, now_epoch_ms};
use crate::modules::user::name_for_uid;
use crate::runtime::value::{
    LiveStream, PathValue, RecordMap, RecordShape, RuntimeError, StreamValue, Value,
};
use crate::source::Span;
use std::sync::{Arc, LazyLock};

mod prims;
mod rlimit;
mod sched;
pub(crate) use prims::{Args, host_error, key, name_error, positive_pid};

/// Whether `op` is a typed process primitive: signals and groups, resource
/// limits, or CPU, scheduler, and I/O priority control.
pub(crate) fn is_prim(op: crate::modules::RuntimeOp) -> bool {
    prims::handles(op) || rlimit::handles(op) || sched::handles(op)
}

pub(crate) fn prim_call(
    op: crate::modules::RuntimeOp,
    args: &Args<'_>,
) -> Result<Value, RuntimeError> {
    if rlimit::handles(op) {
        rlimit::call(op, args)
    } else if sched::handles(op) {
        sched::call(op, args)
    } else {
        prims::call(op, args)
    }
}

static K_PID: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("pid"));
static K_PARENT_PID: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("parent_pid"));
static K_COMMAND: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("command"));
static K_ARGV: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("argv"));
static K_ARGV0: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("argv0"));
static K_USER: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("user"));
static K_UID: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("uid"));
static K_STATUS: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("status"));
static K_START_TIME: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("start_time"));
static K_START_TIME_MS: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("start_time_ms"));
static K_RUNTIME_SECONDS: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("runtime_seconds"));
static K_OWNER_PID: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("owner_pid"));
static K_THREAD_ID: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("thread_id"));
static K_THREAD_NAME: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("thread_name"));
const PROCESS_SAMPLE_INTS: [&str; 14] = [
    "user_ticks", "system_ticks", "cpu_ticks", "start_ticks", "ticks_per_second",
    "rss_bytes", "vsize_bytes", "pgrp", "session", "tty_number", "nice", "priority",
    "thread_count", "processor",
];

static PROCESS_SHAPE: LazyLock<RecordShape> = LazyLock::new(|| {
    let mut fields = vec![
        K_ARGV.clone(),
        K_ARGV0.clone(),
        K_COMMAND.clone(),
        K_PARENT_PID.clone(),
        K_PID.clone(),
        K_RUNTIME_SECONDS.clone(),
        K_START_TIME.clone(),
        K_START_TIME_MS.clone(),
        K_STATUS.clone(),
        K_UID.clone(),
        K_USER.clone(),
    ];
    fields.extend(PROCESS_SAMPLE_INTS.map(Arc::from));
    fields.push(Arc::from("tty"));
    RecordShape::new(fields)
});
static PROCESS_THREAD_SHAPE: LazyLock<RecordShape> = LazyLock::new(|| {
    RecordShape::new(vec![
        K_ARGV.clone(),
        K_ARGV0.clone(),
        K_COMMAND.clone(),
        K_OWNER_PID.clone(),
        K_PARENT_PID.clone(),
        K_PID.clone(),
        K_RUNTIME_SECONDS.clone(),
        K_START_TIME.clone(),
        K_START_TIME_MS.clone(),
        K_STATUS.clone(),
        K_THREAD_ID.clone(),
        K_THREAD_NAME.clone(),
        K_UID.clone(),
        K_USER.clone(),
    ])
});
#[cfg(target_os = "linux")]
use std::os::unix::fs::MetadataExt;

#[derive(Clone, Debug)]
pub(crate) struct SignalInfo {
    pub(crate) name: String,
    pub(crate) number: i32,
}

pub(crate) fn list_processes(span: Span) -> Result<StreamValue, RuntimeError> {
    list_processes_stream(span)
}

/// The children of every thread of this process.
#[cfg(target_os = "linux")]
pub(crate) fn child_pids(_span: Span) -> std::io::Result<Vec<i32>> {
    listed_children().or_else(|_| {
        // The kernel can be built without the list, and a thread can end while its list is read.
        let me = i64::from(std::process::id());
        let mut children = Vec::new();
        for entry in std::fs::read_dir("/proc")?.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<i32>().ok()) else {
                continue;
            };
            if linux_process_record(i64::from(pid), &entry.path(), 0, 100, 0).is_some_and(|record| record.parent_pid == me) {
                children.push(pid);
            }
        }
        Ok(children)
    })
}

#[cfg(target_os = "linux")]
fn listed_children() -> std::io::Result<Vec<i32>> {
    let mut children = Vec::new();
    for task in std::fs::read_dir("/proc/self/task")? {
        let listed = std::fs::read_to_string(task?.path().join("children"))?;
        children.extend(listed.split_whitespace().filter_map(|pid| pid.parse::<i32>().ok()));
    }
    Ok(children)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) fn child_pids(_span: Span) -> std::io::Result<Vec<i32>> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// The children of this process.
#[cfg(target_os = "macos")]
pub(crate) fn child_pids(span: Span) -> std::io::Result<Vec<i32>> {
    let me = i64::from(std::process::id());
    let records = macos_process_records(span).map_err(|error| std::io::Error::other(error.message.clone()))?;
    Ok(records.into_iter().filter(|record| record.parent_pid == me).map(|record| record.pid as i32).collect())
}

#[cfg(target_os = "linux")]
fn list_processes_stream(span: Span) -> Result<StreamValue, RuntimeError> {
    let now_ms = now_epoch_ms();
    let boot_time_ms = linux_boot_time_ms(span)?;
    let ticks_per_second = match rustix::param::clock_ticks_per_second() {
        0 => 100,
        ticks => ticks as i64,
    };
    let mut entries = std::fs::read_dir("/proc")
        .map_err(|error| RuntimeError::host("process-list", &error).with_span(span))?
        .flatten()
        .filter_map(|entry| {
            let pid = entry.file_name().to_str()?.parse::<i64>().ok()?;
            let uid = entry.metadata().map(|metadata| metadata.uid()).unwrap_or(0);
            Some((pid, entry.path(), uid))
        })
        .collect::<Vec<_>>();
    entries.sort_unstable_by_key(|(pid, _, _)| *pid);
    Ok(StreamValue::from_live(
        "process.list",
        LinuxProcessStream {
            entries: entries.into_iter(),
            now_ms,
            boot_time_ms,
            ticks_per_second,
        },
    ))
}

#[cfg(target_os = "linux")]
struct LinuxProcessStream {
    entries: std::vec::IntoIter<(i64, std::path::PathBuf, u32)>,
    now_ms: i64,
    boot_time_ms: i64,
    ticks_per_second: i64,
}

#[cfg(target_os = "linux")]
impl LiveStream for LinuxProcessStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        loop {
            let Some((pid, path, uid)) = self.entries.next() else {
                return Ok(None);
            };
            let Some(record) =
                linux_process_record(pid, &path, self.boot_time_ms, self.ticks_per_second, uid)
            else {
                continue;
            };
            return Ok(Some(process_record_value(record, self.now_ms)));
        }
    }
}

#[cfg(target_os = "macos")]
fn list_processes_stream(span: Span) -> Result<StreamValue, RuntimeError> {
    let records = macos_process_records(span)?;
    Ok(StreamValue::from_live(
        "process.list",
        MacProcessStream {
            records: records.into_iter(),
            now_ms: now_epoch_ms(),
        },
    ))
}

#[cfg(target_os = "macos")]
struct MacProcessStream {
    records: std::vec::IntoIter<ProcessRecord>,
    now_ms: i64,
}

#[cfg(target_os = "macos")]
impl LiveStream for MacProcessStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        Ok(self
            .records
            .next()
            .map(|record| process_record_value(record, self.now_ms)))
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn list_processes_stream(_span: Span) -> Result<StreamValue, RuntimeError> {
    Ok(StreamValue::from_live("process.list", EmptyProcessStream))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
struct EmptyProcessStream;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
impl LiveStream for EmptyProcessStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        Ok(None)
    }
}

pub(crate) fn list_threads(pid: Option<i64>, span: Span) -> Result<StreamValue, RuntimeError> {
    if let Some(pid) = pid
        && !(1..=i32::MAX as i64).contains(&pid)
    {
        return Err(
            RuntimeError::new("pid-range", "pid must be a positive process id").with_span(span),
        );
    }
    list_threads_stream(pid, span)
}

#[cfg(target_os = "linux")]
fn list_threads_stream(pid: Option<i64>, span: Span) -> Result<StreamValue, RuntimeError> {
    let now_ms = now_epoch_ms();
    let boot_time_ms = linux_boot_time_ms(span)?;
    let ticks_per_second = match rustix::param::clock_ticks_per_second() {
        0 => 100,
        ticks => ticks as i64,
    };
    let mut processes = if let Some(owner_pid) = pid {
        let path = std::path::PathBuf::from(format!("/proc/{owner_pid}"));
        let uid = std::fs::metadata(&path)
            .map(|metadata| metadata.uid())
            .unwrap_or(0);
        vec![(owner_pid, path, uid)]
    } else {
        std::fs::read_dir("/proc")
            .map_err(|error| RuntimeError::host("process-threads", &error).with_span(span))?
            .flatten()
            .filter_map(|entry| {
                let owner_pid = entry.file_name().to_str()?.parse::<i64>().ok()?;
                let uid = entry.metadata().map(|metadata| metadata.uid()).unwrap_or(0);
                Some((owner_pid, entry.path(), uid))
            })
            .collect::<Vec<_>>()
    };
    processes.sort_unstable_by_key(|(owner_pid, _, _)| *owner_pid);
    Ok(StreamValue::from_live(
        "process.threads",
        LinuxThreadStream {
            processes: processes.into_iter(),
            current: None,
            now_ms,
            boot_time_ms,
            ticks_per_second,
        },
    ))
}

#[cfg(target_os = "linux")]
struct LinuxThreadCursor {
    process: ProcessRecord,
    tasks: std::vec::IntoIter<(i64, std::path::PathBuf)>,
}

#[cfg(target_os = "linux")]
struct LinuxThreadStream {
    processes: std::vec::IntoIter<(i64, std::path::PathBuf, u32)>,
    current: Option<LinuxThreadCursor>,
    now_ms: i64,
    boot_time_ms: i64,
    ticks_per_second: i64,
}

#[cfg(target_os = "linux")]
impl LiveStream for LinuxThreadStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        loop {
            if let Some(cursor) = &mut self.current {
                for (thread_id, path) in cursor.tasks.by_ref() {
                    let Ok(stat) = std::fs::read_to_string(path.join("stat")) else {
                        continue;
                    };
                    let LinuxStatParse::Valid(parsed) = parse_linux_stat(&stat) else {
                        continue;
                    };
                    return Ok(Some(thread_record_value(
                        ThreadRecord {
                            process: cursor.process.clone(),
                            pid: thread_id,
                            thread_id,
                            thread_name: parsed.command,
                            status: parsed.status,
                        },
                        self.now_ms,
                    )));
                }
                self.current = None;
            }

            let Some((owner_pid, process_path, uid)) = self.processes.next() else {
                return Ok(None);
            };
            let Some(process) = linux_process_record(
                owner_pid,
                &process_path,
                self.boot_time_ms,
                self.ticks_per_second,
                uid,
            ) else {
                continue;
            };
            let Ok(mut tasks) = std::fs::read_dir(process_path.join("task")) else {
                continue;
            };
            let mut tasks = tasks
                .by_ref()
                .flatten()
                .filter_map(|task| {
                    let thread_id = task.file_name().to_str()?.parse::<i64>().ok()?;
                    Some((thread_id, task.path()))
                })
                .collect::<Vec<_>>();
            tasks.sort_unstable_by_key(|(thread_id, _)| *thread_id);
            self.current = Some(LinuxThreadCursor {
                process,
                tasks: tasks.into_iter(),
            });
        }
    }
}

#[cfg(target_os = "macos")]
fn list_threads_stream(pid: Option<i64>, span: Span) -> Result<StreamValue, RuntimeError> {
    let mut pids = if let Some(pid) = pid {
        vec![pid as i32]
    } else {
        macos_all_pids("process-threads", span)?
    };
    pids.sort_unstable();
    Ok(StreamValue::from_live(
        "process.threads",
        MacThreadStream {
            pids: pids.into_iter(),
            current: None,
            now_ms: now_epoch_ms(),
        },
    ))
}

#[cfg(target_os = "macos")]
struct MacThreadCursor {
    process: ProcessRecord,
    threads: std::vec::IntoIter<u64>,
}

#[cfg(target_os = "macos")]
struct MacThreadStream {
    pids: std::vec::IntoIter<i32>,
    current: Option<MacThreadCursor>,
    now_ms: i64,
}

#[cfg(target_os = "macos")]
impl LiveStream for MacThreadStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        loop {
            if let Some(cursor) = &mut self.current {
                for thread_id in cursor.threads.by_ref() {
                    let Some(info) = macos_thread_info(cursor.process.pid as i32, thread_id) else {
                        continue;
                    };
                    return Ok(Some(thread_record_value(
                        ThreadRecord {
                            process: cursor.process.clone(),
                            pid: cursor.process.pid,
                            thread_id: thread_id.min(i64::MAX as u64) as i64,
                            thread_name: c_chars_to_string(&info.pth_name),
                            status: macos_thread_status(info.pth_run_state),
                        },
                        self.now_ms,
                    )));
                }
                self.current = None;
            }
            let Some(pid) = self.pids.next() else {
                return Ok(None);
            };
            let Some(process) = macos_process_record(pid) else {
                continue;
            };
            let mut threads = macos_thread_ids(pid);
            threads.sort_unstable();
            self.current = Some(MacThreadCursor {
                process,
                threads: threads.into_iter(),
            });
        }
    }
}

#[cfg(target_os = "macos")]
fn macos_all_pids(kind: &str, span: Span) -> Result<Vec<i32>, RuntimeError> {
    const PROC_ALL_PIDS: u32 = 1;
    crate::runtime::process::macos_list_pids(PROC_ALL_PIDS, 0)
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn list_threads_stream(_pid: Option<i64>, _span: Span) -> Result<StreamValue, RuntimeError> {
    Ok(StreamValue::from_live(
        "process.threads",
        EmptyProcessStream,
    ))
}

/// The script operand of this `xsh` invocation, exactly as the kernel or the
/// caller passed it: relative paths stay relative and symlinks stay unresolved,
/// so multicall aliases see their own name.
pub(crate) fn script_path(operand: Option<&str>, span: Span) -> Result<PathValue, RuntimeError> {
    match operand {
        Some(path) => PathValue::from_text(path).map_err(|error| error.with_span(span)),
        None => Err(
            RuntimeError::new("script-path", "this process was not started from a script")
                .with_span(span),
        ),
    }
}

pub(crate) fn process_stats(pid: i64, span: Span) -> Result<Value, RuntimeError> {
    if !(1..=i32::MAX as i64).contains(&pid) {
        return Err(
            RuntimeError::new("pid-range", "pid must be a positive process id").with_span(span),
        );
    }
    Ok(process_stats_record(process_stats_impl(pid, span)?))
}

pub(crate) fn port_processes(port: i64, span: Span) -> Result<StreamValue, RuntimeError> {
    if !(1..=u16::MAX as i64).contains(&port) {
        return Err(
            RuntimeError::new("port-range", "port must be between 1 and 65535").with_span(span),
        );
    }
    port_process_stream(Some(port as u16), None, span)
}

#[derive(Clone, Copy, Debug)]
struct ProcessStatsRecord {
    rss_kb: i64,
    vsz_kb: i64,
}

fn empty_process_stats() -> ProcessStatsRecord {
    ProcessStatsRecord {
        rss_kb: -1,
        vsz_kb: -1,
    }
}

fn process_stats_record(stats: ProcessStatsRecord) -> Value {
    Value::Record(RecordMap::from([
        (Arc::from("rss_kb"), Value::Int(stats.rss_kb)),
        (Arc::from("vsz_kb"), Value::Int(stats.vsz_kb)),
    ]))
}

pub(crate) fn listening_port_processes(span: Span) -> Result<StreamValue, RuntimeError> {
    port_process_stream(None, None, span)
}

pub(crate) fn pid_port_processes(pid: i64, span: Span) -> Result<StreamValue, RuntimeError> {
    if !(1..=i32::MAX as i64).contains(&pid) {
        return Err(
            RuntimeError::new("pid-range", "pid must be a positive process id").with_span(span),
        );
    }
    port_process_stream(None, Some(pid), span)
}

fn port_process_stream(
    port: Option<u16>,
    pid: Option<i64>,
    span: Span,
) -> Result<StreamValue, RuntimeError> {
    let records = port_process_records(port, pid, span)?;
    Ok(StreamValue::from_live(
        "process.ports",
        PortRecordStream {
            records: records.into_iter(),
        },
    ))
}

struct PortRecordStream {
    records: std::vec::IntoIter<PortProcessRecord>,
}

impl LiveStream for PortRecordStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        Ok(self.records.next().map(port_process_record_value))
    }
}

#[cfg(target_os = "linux")]
fn port_process_records(
    port: Option<u16>,
    pid: Option<i64>,
    span: Span,
) -> Result<Vec<PortProcessRecord>, RuntimeError> {
    let sockets = linux_port_sockets(port, span)?;
    let target_inodes = sockets
        .iter()
        .filter_map(|socket| socket.inode)
        .collect::<rustc_hash::FxHashSet<_>>();
    if target_inodes.is_empty() {
        return Ok(Vec::new());
    }
    let owners = match pid {
        Some(pid) => linux_socket_owners_for_pid(pid, &target_inodes),
        None => linux_socket_owners(&target_inodes, span)?,
    };
    let boot_time_ms = linux_boot_time_ms(span)?;
    let ticks_per_second = match rustix::param::clock_ticks_per_second() {
        0 => 100,
        ticks => ticks as i64,
    };
    let mut records = Vec::new();
    for socket in sockets {
        let Some(inode) = socket.inode else {
            continue;
        };
        let Some(socket_owners) = owners.get(&inode) else {
            continue;
        };
        for owner in socket_owners {
            let proc_path = std::path::PathBuf::from(format!("/proc/{}", owner.pid));
            let uid = std::fs::metadata(&proc_path)
                .map(|metadata| metadata.uid())
                .unwrap_or(0);
            let Some(process) =
                linux_process_record(owner.pid, &proc_path, boot_time_ms, ticks_per_second, uid)
            else {
                continue;
            };
            records.push(PortProcessRecord {
                pid: owner.pid,
                fd: owner.fd,
                inode: inode.min(i64::MAX as u64) as i64,
                protocol: socket.protocol,
                local_address: socket.local_address.clone(),
                local_port: socket.local_port,
                remote_address: socket.remote_address.clone(),
                remote_port: socket.remote_port,
                state: socket.state.clone(),
                process,
            });
        }
    }
    records.sort_unstable_by_key(|record| {
        (
            record.pid,
            protocol_name(record.protocol).to_string(),
            record.fd,
        )
    });
    Ok(records)
}

#[cfg(target_os = "macos")]
fn port_process_records(
    port: Option<u16>,
    pid: Option<i64>,
    span: Span,
) -> Result<Vec<PortProcessRecord>, RuntimeError> {
    if let Some(pid) = pid {
        return Ok(macos_port_process_records(pid as i32, port));
    }
    let pids = macos_all_pids("process-port", span)?;
    Ok(macos_port_process_records_parallel(&pids, port))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn port_process_records(
    _port: Option<u16>,
    _pid: Option<i64>,
    _span: Span,
) -> Result<Vec<PortProcessRecord>, RuntimeError> {
    Ok(Vec::new())
}

pub(crate) fn signal_info(signal: &str, span: Span) -> Result<SignalInfo, RuntimeError> {
    let signal = signal.trim();
    if signal.is_empty() {
        return Err(RuntimeError::new("invalid-signal", "signal cannot be empty").with_span(span));
    }
    if let Ok(number) = signal.parse::<i32>() {
        if (0..=128).contains(&number) {
            return Ok(SignalInfo {
                name: signal_name(number).unwrap_or_else(|| number.to_string()),
                number,
            });
        }
        return Err(
            RuntimeError::new("invalid-signal", "signal number is out of range").with_span(span),
        );
    }

    let upper = signal.to_ascii_uppercase();
    let name = upper.strip_prefix("SIG").unwrap_or(&upper);
    if name == "EXIT" {
        return Ok(SignalInfo {
            name: "EXIT".to_string(),
            number: 0,
        });
    }
    for (candidate, number) in SIGNALS.iter().chain(SIGNAL_ALIASES) {
        if *candidate == name {
            return Ok(SignalInfo {
                name: signal_name(*number).unwrap_or_else(|| number.to_string()),
                number: *number,
            });
        }
    }
    if let Some(number) = realtime_signal_number(name) {
        return Ok(SignalInfo {
            name: signal_name(number).unwrap_or_else(|| number.to_string()),
            number,
        });
    }
    Err(RuntimeError::new("invalid-signal", "unknown signal").with_span(span))
}

pub(crate) fn signal_record(signal: SignalInfo) -> Value {
    Value::Record(crate::runtime::value::RecordMap::from([
        (Arc::from("name"), Value::Str(signal.name.into())),
        (Arc::from("number"), Value::Int(signal.number as i64)),
    ]))
}

/// The named signals in number order, led by the pseudo-signal `EXIT` (0) and
/// closed by `RTMIN` and `RTMAX` where the platform has real-time signals.
/// Numbers between the named ones that no name covers (32 and 33 on glibc) are
/// left out.
pub(crate) fn signal_table() -> Vec<SignalInfo> {
    let mut table = vec![SignalInfo {
        name: "EXIT".to_string(),
        number: 0,
    }];
    table.extend(SIGNALS.iter().map(|(name, number)| SignalInfo {
        name: (*name).to_string(),
        number: *number,
    }));
    if let Some((min, max)) = realtime_bounds() {
        table.push(SignalInfo {
            name: "RTMIN".to_string(),
            number: min,
        });
        table.push(SignalInfo {
            name: "RTMAX".to_string(),
            number: max,
        });
    }
    table.sort_by_key(|signal| signal.number);
    table
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn realtime_bounds() -> Option<(i32, i32)> {
    Some((libc::SIGRTMIN(), libc::SIGRTMAX()))
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn realtime_bounds() -> Option<(i32, i32)> {
    None
}

/// `RTMIN`, `RTMAX`, `RTMIN+N`, and `RTMAX-N` with the `SIG` prefix removed
/// and the case folded, when the result lies inside the real-time range.
fn realtime_signal_number(name: &str) -> Option<i32> {
    let (min, max) = realtime_bounds()?;
    let (base, rest) = if let Some(rest) = name.strip_prefix("RTMIN") {
        (min, rest)
    } else {
        (max, name.strip_prefix("RTMAX")?)
    };
    let number = if rest.is_empty() {
        base
    } else {
        let (sign, digits) = rest.split_at(1);
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let offset = digits.parse::<i32>().ok()?;
        match (base == min, sign) {
            (true, "+") => min.checked_add(offset)?,
            (false, "-") => max.checked_sub(offset)?,
            _ => return None,
        }
    };
    (min..=max).contains(&number).then_some(number)
}

const SIGNALS: &[(&str, i32)] = &[
    ("HUP", libc::SIGHUP),
    ("INT", libc::SIGINT),
    ("QUIT", libc::SIGQUIT),
    ("ILL", libc::SIGILL),
    ("TRAP", libc::SIGTRAP),
    ("ABRT", libc::SIGABRT),
    ("FPE", libc::SIGFPE),
    ("KILL", libc::SIGKILL),
    ("BUS", libc::SIGBUS),
    ("SEGV", libc::SIGSEGV),
    ("SYS", libc::SIGSYS),
    ("PIPE", libc::SIGPIPE),
    ("ALRM", libc::SIGALRM),
    ("TERM", libc::SIGTERM),
    ("URG", libc::SIGURG),
    ("STOP", libc::SIGSTOP),
    ("TSTP", libc::SIGTSTP),
    ("CONT", libc::SIGCONT),
    ("CHLD", libc::SIGCHLD),
    ("TTIN", libc::SIGTTIN),
    ("TTOU", libc::SIGTTOU),
    ("IO", libc::SIGIO),
    ("XCPU", libc::SIGXCPU),
    ("XFSZ", libc::SIGXFSZ),
    ("VTALRM", libc::SIGVTALRM),
    ("PROF", libc::SIGPROF),
    ("WINCH", libc::SIGWINCH),
    ("USR1", libc::SIGUSR1),
    ("USR2", libc::SIGUSR2),
    #[cfg(any(target_os = "linux", target_os = "android"))]
    ("STKFLT", libc::SIGSTKFLT),
    #[cfg(any(target_os = "linux", target_os = "android"))]
    ("PWR", libc::SIGPWR),
];

/// Historical spellings accepted on input; the canonical name is in `SIGNALS`.
const SIGNAL_ALIASES: &[(&str, i32)] = &[
    ("CLD", libc::SIGCHLD),
    ("IOT", libc::SIGABRT),
    ("POLL", libc::SIGIO),
];

fn signal_name(number: i32) -> Option<String> {
    if number == 0 {
        return Some("EXIT".to_string());
    }
    if let Some((_, name)) = SIGNALS
        .iter()
        .find_map(|(name, candidate)| (*candidate == number).then_some((number, *name)))
    {
        return Some(name.to_string());
    }
    let (min, max) = realtime_bounds()?;
    match number {
        number if number == min => Some("RTMIN".to_string()),
        number if number == max => Some("RTMAX".to_string()),
        number if (min..max).contains(&number) => Some(format!("RTMIN+{}", number - min)),
        _ => None,
    }
}

#[derive(Clone, Debug)]
struct ProcessRecord {
    pid: i64,
    parent_pid: i64,
    command: String,
    argv: String,
    argv0: String,
    user: String,
    uid: i64,
    status: String,
    start_time_ms: i64,
    sampling: Option<ProcessSampling>,
}

#[derive(Clone, Debug)]
struct ProcessSampling {
    counters: [i64; 14],
    tty: String,
}

#[derive(Clone, Debug)]
struct ThreadRecord {
    process: ProcessRecord,
    pid: i64,
    thread_id: i64,
    thread_name: String,
    status: String,
}

#[derive(Clone, Debug)]
struct PortProcessRecord {
    pid: i64,
    fd: i64,
    inode: i64,
    protocol: SocketProtocol,
    local_address: String,
    local_port: u16,
    remote_address: String,
    remote_port: u16,
    state: String,
    process: ProcessRecord,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SocketProtocol {
    Tcp,
    Tcp6,
    Udp,
    Udp6,
}

#[cfg(target_os = "linux")]
#[derive(Clone, Debug)]
struct SocketRecord {
    protocol: SocketProtocol,
    local_address: String,
    local_port: u16,
    remote_address: String,
    remote_port: u16,
    state: String,
    inode: Option<u64>,
}

fn process_record_value(record: ProcessRecord, now_ms: i64) -> Value {
    let runtime_seconds = if record.start_time_ms > 0 {
        (now_ms.saturating_sub(record.start_time_ms) / 1000).max(0)
    } else {
        0
    };
    let start_time = if record.start_time_ms > 0 {
        format_epoch_ms_utc(record.start_time_ms)
    } else {
        String::new()
    };
    let mut fields = vec![
            Value::Str(record.argv.into()),
            Value::Str(record.argv0.into()),
            Value::Str(record.command.into()),
            Value::Int(record.parent_pid),
            Value::Int(record.pid),
            Value::Int(runtime_seconds),
            Value::Str(start_time.into()),
            Value::Int(record.start_time_ms),
            Value::Str(record.status.into()),
            Value::Int(record.uid),
            Value::Str(record.user.into()),
        ];
    match record.sampling {
        Some(sampling) => {
            fields.extend(sampling.counters.map(Value::Int));
            fields.push(Value::Str(sampling.tty.into()));
        }
        None => fields.extend(std::iter::repeat_n(Value::Null, 15)),
    }
    Value::Record(RecordMap::shaped(&PROCESS_SHAPE, fields))
}

fn thread_record_value(record: ThreadRecord, now_ms: i64) -> Value {
    let runtime_seconds = if record.process.start_time_ms > 0 {
        (now_ms.saturating_sub(record.process.start_time_ms) / 1000).max(0)
    } else {
        0
    };
    let start_time = if record.process.start_time_ms > 0 {
        format_epoch_ms_utc(record.process.start_time_ms)
    } else {
        String::new()
    };
    Value::Record(RecordMap::shaped(
        &PROCESS_THREAD_SHAPE,
        vec![
            Value::Str(record.process.argv.into()),
            Value::Str(record.process.argv0.into()),
            Value::Str(record.process.command.into()),
            Value::Int(record.process.pid),
            Value::Int(record.process.parent_pid),
            Value::Int(record.pid),
            Value::Int(runtime_seconds),
            Value::Str(start_time.into()),
            Value::Int(record.process.start_time_ms),
            Value::Str(record.status.into()),
            Value::Int(record.thread_id),
            Value::Str(record.thread_name.into()),
            Value::Int(record.process.uid),
            Value::Str(record.process.user.into()),
        ],
    ))
}

fn port_process_record_value(record: PortProcessRecord) -> Value {
    Value::Record(crate::runtime::value::RecordMap::from([
        (K_PID.clone(), Value::Int(record.pid)),
        (K_PARENT_PID.clone(), Value::Int(record.process.parent_pid)),
        (
            K_COMMAND.clone(),
            Value::Str(record.process.command.as_str().into()),
        ),
        (
            K_ARGV.clone(),
            Value::Str(record.process.argv.as_str().into()),
        ),
        (
            K_ARGV0.clone(),
            Value::Str(record.process.argv0.as_str().into()),
        ),
        (
            K_USER.clone(),
            Value::Str(record.process.user.as_str().into()),
        ),
        (K_UID.clone(), Value::Int(record.process.uid)),
        (
            Arc::from("protocol"),
            Value::Str(protocol_name(record.protocol).into()),
        ),
        (
            Arc::from("local_address"),
            Value::Str(record.local_address.as_str().into()),
        ),
        (
            Arc::from("local_port"),
            Value::Int(record.local_port as i64),
        ),
        (
            Arc::from("local"),
            Value::Str(format_endpoint(&record.local_address, record.local_port).into()),
        ),
        (
            Arc::from("remote_address"),
            Value::Str(record.remote_address.as_str().into()),
        ),
        (
            Arc::from("remote_port"),
            Value::Int(record.remote_port as i64),
        ),
        (
            Arc::from("remote"),
            Value::Str(format_endpoint(&record.remote_address, record.remote_port).into()),
        ),
        (Arc::from("state"), Value::Str(record.state.into())),
        (Arc::from("fd"), Value::Int(record.fd)),
        (Arc::from("inode"), Value::Int(record.inode)),
    ]))
}

fn protocol_name(protocol: SocketProtocol) -> &'static str {
    match protocol {
        SocketProtocol::Tcp => "tcp",
        SocketProtocol::Tcp6 => "tcp6",
        SocketProtocol::Udp => "udp",
        SocketProtocol::Udp6 => "udp6",
    }
}

fn format_endpoint(address: &str, port: u16) -> String {
    if port == 0 {
        if address.contains(':') {
            format!("[{address}]:*")
        } else {
            format!("{address}:*")
        }
    } else if address.contains(':') {
        format!("[{address}]:{port}")
    } else {
        format!("{address}:{port}")
    }
}

fn display_argv(parts: &[String], fallback: &str) -> (String, String) {
    if parts.is_empty() {
        return (fallback.to_string(), fallback.to_string());
    }
    (parts.join(" "), parts[0].clone())
}

fn uid_name(uid: u32) -> String {
    name_for_uid(uid).unwrap_or_else(|| uid.to_string())
}

#[cfg(target_os = "linux")]
fn process_stats_impl(pid: i64, span: Span) -> Result<ProcessStatsRecord, RuntimeError> {
    let proc_root = std::path::Path::new("/proc");
    let process_dir = proc_root.join(pid.to_string());
    let statm = match std::fs::read_to_string(process_dir.join("statm")) {
        Ok(statm) => statm,
        Err(error) if linux_missing_process(proc_root, pid, &error) => {
            return Err(RuntimeError::new("process-missing", "process does not exist")
                .with_host_facet(&error)
                .with_span(span));
        }
        Err(_) => return Ok(empty_process_stats()),
    };
    let fields = statm.split_whitespace().collect::<Vec<_>>();
    if fields.len() < 2 {
        return Ok(empty_process_stats());
    }
    let page_kb = match rustix::param::page_size() {
        0 => 4,
        page_size => page_size as i64 / 1024,
    };
    let pages = fields[0]
        .parse::<i64>()
        .map_err(|error| RuntimeError::new("process-stats", error.to_string()).with_span(span))?;
    let resident = fields[1]
        .parse::<i64>()
        .map_err(|error| RuntimeError::new("process-stats", error.to_string()).with_span(span))?;
    Ok(ProcessStatsRecord {
        rss_kb: resident.saturating_mul(page_kb),
        vsz_kb: pages.saturating_mul(page_kb),
    })
}

#[cfg(target_os = "linux")]
fn linux_missing_process(
    proc_root: &std::path::Path,
    pid: i64,
    statm_error: &std::io::Error,
) -> bool {
    statm_error.kind() == std::io::ErrorKind::NotFound
        && std::fs::metadata(proc_root.join("self")).is_ok()
        && std::fs::metadata(proc_root.join(pid.to_string()))
            .is_err_and(|error| linux_process_vanished(&error))
}

#[cfg(target_os = "linux")]
fn linux_socket_owners_for_pid(
    pid: i64,
    target_inodes: &rustc_hash::FxHashSet<u64>,
) -> rustc_hash::FxHashMap<u64, Vec<SocketOwner>> {
    let mut owners: rustc_hash::FxHashMap<u64, Vec<SocketOwner>> = rustc_hash::FxHashMap::default();
    let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
        return owners;
    };
    for fd_entry in fds.flatten() {
        let fd_name = fd_entry.file_name();
        let Some(fd_name) = fd_name.to_str() else {
            continue;
        };
        let Ok(fd) = fd_name.parse::<i64>() else {
            continue;
        };
        let Ok(target) = std::fs::read_link(fd_entry.path()) else {
            continue;
        };
        let Some(inode) = linux_socket_inode(&target) else {
            continue;
        };
        if !target_inodes.contains(&inode) {
            continue;
        }
        owners
            .entry(inode)
            .or_default()
            .push(SocketOwner { pid, fd });
    }
    owners
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug)]
struct SocketOwner {
    pid: i64,
    fd: i64,
}

#[cfg(target_os = "linux")]
fn linux_port_sockets(port: Option<u16>, span: Span) -> Result<Vec<SocketRecord>, RuntimeError> {
    let mut sockets = Vec::new();
    for (protocol, path) in [
        (SocketProtocol::Tcp, "/proc/net/tcp"),
        (SocketProtocol::Tcp6, "/proc/net/tcp6"),
        (SocketProtocol::Udp, "/proc/net/udp"),
        (SocketProtocol::Udp6, "/proc/net/udp6"),
    ] {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(RuntimeError::host("process-port", &error).with_span(span));
            }
        };
        for line in text.lines().skip(1).filter(|line| !line.trim().is_empty()) {
            let socket = parse_linux_socket_line(protocol, line, span)?;
            let port_matches = port.is_none_or(|port| socket.local_port == port);
            let listener = socket.state == "LISTEN"
                || matches!(socket.protocol, SocketProtocol::Udp | SocketProtocol::Udp6);
            if port_matches && listener && socket.local_port > 0 {
                sockets.push(socket);
            }
        }
    }
    Ok(sockets)
}

#[cfg(target_os = "linux")]
fn parse_linux_socket_line(
    protocol: SocketProtocol,
    line: &str,
    span: Span,
) -> Result<SocketRecord, RuntimeError> {
    let fields = line.split_whitespace().collect::<Vec<_>>();
    if fields.len() < 10 {
        return Err(
            RuntimeError::new("process-port", "malformed socket table entry").with_span(span),
        );
    }
    let (local_address, local_port) = parse_linux_socket_endpoint(protocol, fields[1], span)?;
    let (remote_address, remote_port) = parse_linux_socket_endpoint(protocol, fields[2], span)?;
    let state = parse_linux_socket_state(protocol, fields[3], span)?;
    Ok(SocketRecord {
        protocol,
        local_address,
        local_port,
        remote_address,
        remote_port,
        state,
        inode: fields[9].parse::<u64>().ok(),
    })
}

#[cfg(target_os = "linux")]
fn parse_linux_socket_endpoint(
    protocol: SocketProtocol,
    value: &str,
    span: Span,
) -> Result<(String, u16), RuntimeError> {
    let (address, port) = value.split_once(':').ok_or_else(|| {
        RuntimeError::new("process-port", "malformed socket address").with_span(span)
    })?;
    let port = u16::from_str_radix(port, 16)
        .map_err(|_| RuntimeError::new("process-port", "invalid socket port").with_span(span))?;
    let address = match protocol {
        SocketProtocol::Tcp | SocketProtocol::Udp => parse_linux_ipv4_hex(address, span)?,
        SocketProtocol::Tcp6 | SocketProtocol::Udp6 => parse_linux_ipv6_hex(address, span)?,
    };
    Ok((address, port))
}

#[cfg(target_os = "linux")]
fn parse_linux_ipv4_hex(value: &str, span: Span) -> Result<String, RuntimeError> {
    if value.len() != 8 {
        return Err(
            RuntimeError::new("process-port", "invalid IPv4 socket address").with_span(span),
        );
    }
    let raw = u32::from_str_radix(value, 16).map_err(|_| {
        RuntimeError::new("process-port", "invalid IPv4 socket address").with_span(span)
    })?;
    Ok(std::net::Ipv4Addr::from(raw.to_le_bytes()).to_string())
}

#[cfg(target_os = "linux")]
fn parse_linux_ipv6_hex(value: &str, span: Span) -> Result<String, RuntimeError> {
    if value.len() != 32 {
        return Err(
            RuntimeError::new("process-port", "invalid IPv6 socket address").with_span(span),
        );
    }
    let mut bytes = [0_u8; 16];
    for (chunk_index, chunk) in value.as_bytes().chunks(8).enumerate() {
        let word = std::str::from_utf8(chunk).map_err(|_| {
            RuntimeError::new("process-port", "invalid IPv6 socket address").with_span(span)
        })?;
        let raw = u32::from_str_radix(word, 16).map_err(|_| {
            RuntimeError::new("process-port", "invalid IPv6 socket address").with_span(span)
        })?;
        bytes[chunk_index * 4..chunk_index * 4 + 4].copy_from_slice(&raw.to_le_bytes());
    }
    Ok(std::net::Ipv6Addr::from(bytes).to_string())
}

#[cfg(target_os = "linux")]
fn parse_linux_socket_state(
    protocol: SocketProtocol,
    value: &str,
    span: Span,
) -> Result<String, RuntimeError> {
    match protocol {
        SocketProtocol::Udp | SocketProtocol::Udp6 => Ok(String::new()),
        SocketProtocol::Tcp | SocketProtocol::Tcp6 => Ok(match value {
            "01" => "ESTABLISHED",
            "02" => "SYN_SENT",
            "03" => "SYN_RECV",
            "04" => "FIN_WAIT1",
            "05" => "FIN_WAIT2",
            "06" => "TIME_WAIT",
            "07" => "CLOSE",
            "08" => "CLOSE_WAIT",
            "09" => "LAST_ACK",
            "0A" => "LISTEN",
            "0B" => "CLOSING",
            _ => {
                return Err(
                    RuntimeError::new("process-port", "unknown TCP socket state").with_span(span),
                );
            }
        }
        .to_string()),
    }
}

#[cfg(target_os = "linux")]
fn linux_socket_owners(
    target_inodes: &rustc_hash::FxHashSet<u64>,
    span: Span,
) -> Result<rustc_hash::FxHashMap<u64, Vec<SocketOwner>>, RuntimeError> {
    let mut owners: rustc_hash::FxHashMap<u64, Vec<SocketOwner>> = rustc_hash::FxHashMap::default();
    let entries = std::fs::read_dir("/proc")
        .map_err(|error| RuntimeError::host("process-port", &error).with_span(span))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Ok(pid) = name.parse::<i64>() else {
            continue;
        };
        let Ok(fds) = std::fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        for fd_entry in fds.flatten() {
            let fd_name = fd_entry.file_name();
            let Some(fd_name) = fd_name.to_str() else {
                continue;
            };
            let Ok(fd) = fd_name.parse::<i64>() else {
                continue;
            };
            let Ok(target) = std::fs::read_link(fd_entry.path()) else {
                continue;
            };
            let Some(inode) = linux_socket_inode(&target) else {
                continue;
            };
            if !target_inodes.contains(&inode) {
                continue;
            }
            owners
                .entry(inode)
                .or_default()
                .push(SocketOwner { pid, fd });
        }
    }
    Ok(owners)
}

#[cfg(target_os = "linux")]
fn linux_socket_inode(path: &std::path::Path) -> Option<u64> {
    let text = path.to_str()?;
    text.strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse::<u64>()
        .ok()
}

#[cfg(target_os = "linux")]
fn linux_stat_text(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read;
    let file = std::fs::File::open(path)?;
    let mut text = String::new();
    file.take(65_537).read_to_string(&mut text)?;
    if text.len() > 65_536 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "process stat exceeds 64 KiB"));
    }
    Ok(text)
}

#[cfg(target_os = "linux")]
fn linux_process_vanished(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound || error.raw_os_error() == Some(libc::ESRCH)
}

#[cfg(target_os = "linux")]
fn linux_process_record(
    pid: i64,
    path: &std::path::Path,
    boot_time_ms: i64,
    ticks_per_second: i64,
    uid: u32,
) -> Option<ProcessRecord> {
    let stat = linux_stat_text(&path.join("stat")).ok()?;
    let LinuxStatParse::Valid(parsed) = parse_linux_stat(&stat) else {
        return None;
    };
    Some(linux_process_from_stat(pid, path, boot_time_ms, ticks_per_second, uid, parsed))
}

#[cfg(target_os = "linux")]
fn linux_process_from_stat(
    pid: i64,
    path: &std::path::Path,
    boot_time_ms: i64,
    ticks_per_second: i64,
    uid: u32,
    mut parsed: LinuxStat,
) -> ProcessRecord {
    parsed.counters[4] = ticks_per_second;
    let is_kernel_thread = parsed.command.starts_with('[') && parsed.command.ends_with(']');
    let argv_parts = if is_kernel_thread {
        Vec::new()
    } else {
        linux_cmdline(&path.join("cmdline")).unwrap_or_default()
    };
    let command = if parsed.command.is_empty() {
        argv_parts
            .first()
            .and_then(|argv0| std::path::Path::new(argv0).file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_string()
    } else {
        parsed.command
    };
    let (argv, argv0) = display_argv(&argv_parts, &command);
    let start_time_ms = boot_time_ms.saturating_add(
        parsed
            .start_ticks
            .saturating_mul(1000)
            .saturating_div(ticks_per_second),
    );
    ProcessRecord {
        pid,
        parent_pid: parsed.parent_pid,
        command,
        argv,
        argv0,
        user: uid_name(uid),
        uid: uid as i64,
        status: parsed.status,
        start_time_ms,
        sampling: Some(ProcessSampling {
            counters: parsed.counters,
            tty: linux_tty_name(parsed.counters[9]),
        }),
    }
}

#[cfg(target_os = "linux")]
#[derive(Clone, Debug)]
struct LinuxStat {
    command: String,
    status: String,
    parent_pid: i64,
    start_ticks: i64,
    counters: [i64; 14],
}

#[cfg(target_os = "linux")]
enum LinuxStatParse {
    Exited,
    Valid(LinuxStat),
    Malformed,
}

#[cfg(target_os = "linux")]
fn parse_linux_stat(stat: &str) -> LinuxStatParse {
    let Some(open) = stat.find('(') else {
        return LinuxStatParse::Malformed;
    };
    let Some(close) = stat.rfind(") ") else {
        return LinuxStatParse::Malformed;
    };
    let command = stat[open + 1..close].to_string();
    let rest = &stat[close + 2..];
    let fields = rest.split_whitespace().collect::<Vec<_>>();
    let Some(status) = fields.first() else {
        return LinuxStatParse::Malformed;
    };
    let status = *status;
    if status == "X" {
        return LinuxStatParse::Exited;
    }
    let parsed = (|| {
        let parent_pid = fields.get(1)?.parse::<i64>().ok()?;
        let start_ticks = fields.get(19)?.parse::<i64>().ok()?;
        let integer = |index: usize| fields.get(index)?.parse::<i64>().ok();
        let user_ticks = integer(11)?;
        let system_ticks = integer(12)?;
        let rss_bytes = integer(21)?.checked_mul(rustix::param::page_size() as i64)?;
        let counters = [
            user_ticks, system_ticks, user_ticks.checked_add(system_ticks)?, start_ticks,
            0, rss_bytes, integer(20)?, integer(2)?, integer(3)?, integer(4)?,
            integer(16)?, integer(15)?, integer(17)?, integer(36)?,
        ];
        if [0, 1, 2, 3, 5, 6, 7, 8, 12, 13].into_iter().any(|index| counters[index] < 0) {
            return None;
        }
        Some(LinuxStat {
            command,
            status: status.to_string(),
            parent_pid,
            start_ticks,
            counters,
        })
    })();
    match parsed {
        Some(parsed) => LinuxStatParse::Valid(parsed),
        None => LinuxStatParse::Malformed,
    }
}

#[cfg(target_os = "linux")]
fn linux_tty_name(number: i64) -> String {
    if number == 0 { return "?".to_string(); }
    let device = number as u32;
    let major = (device >> 8) & 0xfff;
    let minor = (device & 0xff) | ((device >> 12) & 0xfff00);
    match (major, minor) {
        (4, minor) if minor < 64 => format!("tty{minor}"),
        (4, minor) => format!("ttyS{}", minor - 64),
        (136..=143, minor) => format!("pts/{}", (major - 136) * 256 + minor),
        (5, 0) => "tty".to_string(),
        (5, 1) => "console".to_string(),
        (5, 2) => "ptmx".to_string(),
        _ => format!("{major}:{minor}"),
    }
}

/// The sampling collector shares stat decoding and process metadata with
/// inventory, but fails on malformed visible records. Exited and inaccessible
/// processes can disappear between directory enumeration and stat reads.
#[cfg(target_os = "linux")]
pub(crate) fn sample_processes(root: &std::path::Path, boot_time_ms: i64, ticks_per_second: i64, span: Span) -> Result<Vec<Value>, RuntimeError> {
    let mut entries = std::fs::read_dir(root)
        .map_err(|error| RuntimeError::host("linux-sample", &error).with_span(span))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| RuntimeError::host("linux-sample", &error).with_span(span))?;
    entries.sort_unstable_by_key(|entry| entry.file_name().to_str().and_then(|name| name.parse::<i64>().ok()));
    let now_ms = now_epoch_ms();
    let mut records = Vec::new();
    for entry in entries {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<i64>().ok()) else { continue; };
        let text = match linux_stat_text(&entry.path().join("stat")) {
            Ok(text) => text,
            Err(error) if linux_process_vanished(&error) || error.kind() == std::io::ErrorKind::PermissionDenied => continue,
            Err(error) => return Err(RuntimeError::host("linux-sample", &error).with_span(span)),
        };
        let parsed = match parse_linux_stat(&text) {
            LinuxStatParse::Exited => continue,
            LinuxStatParse::Valid(parsed) => parsed,
            LinuxStatParse::Malformed => return Err(RuntimeError::new("linux-sample", format!("malformed stat for pid {pid}")).with_span(span)),
        };
        let uid = match entry.metadata() {
            Ok(metadata) => metadata.uid(),
            Err(error) if linux_process_vanished(&error) => continue,
            Err(error) => return Err(RuntimeError::host("linux-sample", &error).with_span(span)),
        };
        records.push(process_record_value(linux_process_from_stat(pid, &entry.path(), boot_time_ms, ticks_per_second, uid, parsed), now_ms));
    }
    Ok(records)
}

#[cfg(target_os = "linux")]
fn linux_cmdline(path: &std::path::Path) -> Option<Vec<String>> {
    let bytes = std::fs::read(path).ok()?;
    Some(
        bytes
            .split(|byte| *byte == 0)
            .filter(|part| !part.is_empty())
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect(),
    )
}

#[cfg(target_os = "linux")]
fn linux_boot_time_ms(span: Span) -> Result<i64, RuntimeError> {
    let stat = std::fs::read_to_string("/proc/stat")
        .map_err(|error| RuntimeError::host("process-list", &error).with_span(span))?;
    for line in stat.lines() {
        if let Some(rest) = line.strip_prefix("btime ") {
            let seconds = rest.trim().parse::<i64>().map_err(|_| {
                RuntimeError::new("process-list", "could not parse /proc/stat btime")
                    .with_span(span)
            })?;
            return Ok(seconds.saturating_mul(1000));
        }
    }
    Err(RuntimeError::new("process-list", "could not find /proc/stat btime").with_span(span))
}

#[cfg(target_os = "macos")]
fn process_stats_impl(pid: i64, span: Span) -> Result<ProcessStatsRecord, RuntimeError> {
    use std::ffi::c_void;

    const PROC_PIDTASKINFO: i32 = 4;
    let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_taskinfo>() as i32;
    let returned = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            PROC_PIDTASKINFO,
            0,
            (&mut info as *mut libc::proc_taskinfo).cast::<c_void>(),
            size,
        )
    };
    if returned != size {
        let missing = rustix::process::Pid::from_raw(pid as i32).is_some_and(|target| {
            rustix::process::test_kill_process(target) == Err(rustix::io::Errno::SRCH)
        });
        if missing {
            return Err(RuntimeError::new("process-missing", "process does not exist")
                .with_host_facet(&std::io::Error::from_raw_os_error(libc::ESRCH))
                .with_span(span));
        }
        return Ok(empty_process_stats());
    }
    Ok(ProcessStatsRecord {
        rss_kb: (info.pti_resident_size / 1024).min(i64::MAX as u64) as i64,
        vsz_kb: (info.pti_virtual_size / 1024).min(i64::MAX as u64) as i64,
    })
}

#[cfg(target_os = "macos")]
fn macos_port_process_records_parallel(pids: &[i32], port: Option<u16>) -> Vec<PortProcessRecord> {
    let jobs = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        .min(8)
        .min(pids.len().max(1));
    if jobs <= 1 || pids.len() <= 1 {
        return macos_port_process_records_for_pids(pids, port);
    }

    let chunk_size = pids.len().div_ceil(jobs);
    std::thread::scope(|scope| {
        let handles = pids
            .chunks(chunk_size)
            .map(|chunk| scope.spawn(move || macos_port_process_records_for_pids(chunk, port)))
            .collect::<Vec<_>>();
        let mut records = Vec::new();
        for handle in handles {
            records.extend(handle.join().expect("macOS port worker panicked"));
        }
        records
    })
}

#[cfg(target_os = "macos")]
fn macos_port_process_records_for_pids(pids: &[i32], port: Option<u16>) -> Vec<PortProcessRecord> {
    let mut records = Vec::new();
    for pid in pids {
        records.extend(macos_port_process_records(*pid, port));
    }
    records
}

#[cfg(target_os = "macos")]
fn macos_port_process_records(pid: i32, port: Option<u16>) -> Vec<PortProcessRecord> {
    let sockets = macos_process_port_sockets(pid, port);
    if sockets.is_empty() {
        return Vec::new();
    }
    let Some(process) = macos_process_record(pid) else {
        return Vec::new();
    };
    sockets
        .into_iter()
        .map(|socket| PortProcessRecord {
            pid: pid as i64,
            fd: socket.fd,
            inode: socket.inode,
            protocol: socket.protocol,
            local_address: socket.local_address,
            local_port: socket.local_port,
            remote_address: socket.remote_address,
            remote_port: socket.remote_port,
            state: socket.state,
            process: process.clone(),
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn macos_process_port_sockets(pid: i32, port: Option<u16>) -> Vec<MacPortSocket> {
    use std::ffi::c_void;

    let needed =
        unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    if needed <= 0 {
        return Vec::new();
    }
    let fd_count = needed as usize / std::mem::size_of::<libc::proc_fdinfo>() + 16;
    let mut fds: Vec<libc::proc_fdinfo> = vec![
        libc::proc_fdinfo {
            proc_fd: 0,
            proc_fdtype: 0,
        };
        fd_count
    ];
    let returned = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDLISTFDS,
            0,
            fds.as_mut_ptr().cast::<c_void>(),
            (fds.len() * std::mem::size_of::<libc::proc_fdinfo>()) as i32,
        )
    };
    if returned <= 0 {
        return Vec::new();
    }
    fds.truncate(returned as usize / std::mem::size_of::<libc::proc_fdinfo>());
    let mut sockets = Vec::new();
    for fd in fds {
        if fd.proc_fdtype != libc::PROX_FDTYPE_SOCKET as u32 {
            continue;
        }
        let Some(socket) = macos_socket_for_fd(pid, fd.proc_fd, port) else {
            continue;
        };
        sockets.push(socket);
    }
    sockets
}

#[cfg(target_os = "macos")]
#[derive(Clone, Debug)]
struct MacPortSocket {
    fd: i64,
    inode: i64,
    protocol: SocketProtocol,
    local_address: String,
    local_port: u16,
    remote_address: String,
    remote_port: u16,
    state: String,
}

#[cfg(target_os = "macos")]
fn macos_socket_for_fd(pid: i32, fd: i32, port: Option<u16>) -> Option<MacPortSocket> {
    use std::ffi::c_void;

    const PROC_PIDFDSOCKETINFO: i32 = 3;
    let mut buffer = vec![0u8; 2048];
    let returned = unsafe {
        libc::proc_pidfdinfo(
            pid,
            fd,
            PROC_PIDFDSOCKETINFO,
            buffer.as_mut_ptr().cast::<c_void>(),
            buffer.len() as i32,
        )
    };
    let socket_header_offset = std::mem::size_of::<MacProcFileInfo>();
    let proto_offset = socket_header_offset + std::mem::size_of::<MacSocketInfoHeader>();
    if returned < proto_offset as i32 {
        return None;
    }
    let header =
        unsafe { &*(buffer.as_ptr().add(socket_header_offset) as *const MacSocketInfoHeader) };
    let protocol = match (header.soi_family, header.soi_protocol) {
        (libc::AF_INET, libc::IPPROTO_TCP) => SocketProtocol::Tcp,
        (libc::AF_INET6, libc::IPPROTO_TCP) => SocketProtocol::Tcp6,
        (libc::AF_INET, libc::IPPROTO_UDP) => SocketProtocol::Udp,
        (libc::AF_INET6, libc::IPPROTO_UDP) => SocketProtocol::Udp6,
        _ => return None,
    };
    let (info, state) = match header.soi_kind {
        MAC_SOCKINFO_TCP
            if returned as usize >= proto_offset + std::mem::size_of::<MacTcpSockInfo>() =>
        {
            let tcp = unsafe { &*(buffer.as_ptr().add(proto_offset) as *const MacTcpSockInfo) };
            (&tcp.tcpsi_ini, macos_tcp_state(tcp.tcpsi_state).to_string())
        }
        MAC_SOCKINFO_IN
            if returned as usize >= proto_offset + std::mem::size_of::<MacInSockInfo>() =>
        {
            let info = unsafe { &*(buffer.as_ptr().add(proto_offset) as *const MacInSockInfo) };
            (info, String::new())
        }
        _ => return None,
    };
    let local_port = macos_socket_port(info.insi_lport);
    let port_matches = port.is_none_or(|port| local_port == port);
    let listener =
        state == "LISTEN" || matches!(protocol, SocketProtocol::Udp | SocketProtocol::Udp6);
    if !port_matches || !listener || local_port == 0 {
        return None;
    }
    let remote_port = macos_socket_port(info.insi_fport);
    let (local_address, remote_address) = macos_socket_addresses(protocol, info);
    Some(MacPortSocket {
        fd: fd as i64,
        inode: header.soi_so.min(i64::MAX as u64) as i64,
        protocol,
        local_address,
        local_port,
        remote_address,
        remote_port,
        state,
    })
}

#[cfg(target_os = "macos")]
fn macos_socket_port(value: i32) -> u16 {
    u16::from_be((value as u32 & 0xffff) as u16)
}

#[cfg(target_os = "macos")]
fn macos_socket_addresses(protocol: SocketProtocol, info: &MacInSockInfo) -> (String, String) {
    match protocol {
        SocketProtocol::Tcp | SocketProtocol::Udp => unsafe {
            (
                macos_ipv4_addr(info.insi_laddr.ina_46.i46a_addr4),
                macos_ipv4_addr(info.insi_faddr.ina_46.i46a_addr4),
            )
        },
        SocketProtocol::Tcp6 | SocketProtocol::Udp6 => unsafe {
            (
                macos_ipv6_addr(info.insi_laddr.ina_6),
                macos_ipv6_addr(info.insi_faddr.ina_6),
            )
        },
    }
}

#[cfg(target_os = "macos")]
fn macos_ipv4_addr(addr: libc::in_addr) -> String {
    std::net::Ipv4Addr::from(u32::from_be(addr.s_addr)).to_string()
}

#[cfg(target_os = "macos")]
fn macos_ipv6_addr(addr: libc::in6_addr) -> String {
    std::net::Ipv6Addr::from(addr.s6_addr).to_string()
}

#[cfg(target_os = "macos")]
fn macos_tcp_state(state: i32) -> &'static str {
    match state {
        0 => "CLOSED",
        1 => "LISTEN",
        2 => "SYN_SENT",
        3 => "SYN_RECV",
        4 => "ESTABLISHED",
        5 => "CLOSE_WAIT",
        6 => "FIN_WAIT1",
        7 => "CLOSING",
        8 => "LAST_ACK",
        9 => "FIN_WAIT2",
        10 => "TIME_WAIT",
        _ => "",
    }
}

#[cfg(target_os = "macos")]
const MAC_SOCKINFO_IN: i32 = 1;
#[cfg(target_os = "macos")]
const MAC_SOCKINFO_TCP: i32 = 2;

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct MacProcFileInfo {
    fi_openflags: u32,
    fi_status: u32,
    fi_offset: i64,
    fi_type: i32,
    fi_guardflags: u32,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct MacVinfoStat {
    vst_dev: u32,
    vst_mode: u16,
    vst_nlink: u16,
    vst_ino: u64,
    vst_uid: u32,
    vst_gid: u32,
    vst_atime: i64,
    vst_atimensec: i64,
    vst_mtime: i64,
    vst_mtimensec: i64,
    vst_ctime: i64,
    vst_ctimensec: i64,
    vst_birthtime: i64,
    vst_birthtimensec: i64,
    vst_size: i64,
    vst_blocks: i64,
    vst_blksize: i32,
    vst_flags: u32,
    vst_gen: u32,
    vst_rdev: u32,
    vst_qspare: [i64; 2],
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct MacSockbufInfo {
    sbi_cc: u32,
    sbi_hiwat: u32,
    sbi_mbcnt: u32,
    sbi_mbmax: u32,
    sbi_lowat: u32,
    sbi_flags: i16,
    sbi_timeo: i16,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct MacSocketInfoHeader {
    soi_stat: MacVinfoStat,
    soi_so: u64,
    soi_pcb: u64,
    soi_type: i32,
    soi_protocol: i32,
    soi_family: i32,
    soi_options: i16,
    soi_linger: i16,
    soi_state: i16,
    soi_qlen: i16,
    soi_incqlen: i16,
    soi_qlimit: i16,
    soi_timeo: i16,
    soi_error: u16,
    soi_oobmark: u32,
    soi_rcv: MacSockbufInfo,
    soi_snd: MacSockbufInfo,
    soi_kind: i32,
    rfu_1: u32,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct MacIn4In6Addr {
    i46a_pad32: [u32; 3],
    i46a_addr4: libc::in_addr,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
union MacInAddr {
    ina_46: MacIn4In6Addr,
    ina_6: libc::in6_addr,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct MacInSockV4 {
    in4_tos: u8,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct MacInSockV6 {
    in6_hlim: u8,
    in6_cksum: i32,
    in6_ifindex: u16,
    in6_hops: i16,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct MacInSockInfo {
    insi_fport: i32,
    insi_lport: i32,
    insi_gencnt: u64,
    insi_flags: u32,
    insi_flow: u32,
    insi_vflag: u8,
    insi_ip_ttl: u8,
    rfu_1: u32,
    insi_faddr: MacInAddr,
    insi_laddr: MacInAddr,
    insi_v4: MacInSockV4,
    insi_v6: MacInSockV6,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct MacTcpSockInfo {
    tcpsi_ini: MacInSockInfo,
    tcpsi_state: i32,
    tcpsi_timer: [i32; 4],
    tcpsi_mss: i32,
    tcpsi_flags: u32,
    rfu_1: u32,
    tcpsi_tp: u64,
}

#[cfg(target_os = "macos")]
fn macos_process_record(pid: i32) -> Option<ProcessRecord> {
    use std::ffi::c_void;

    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    let returned = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast::<c_void>(),
            size,
        )
    };
    if returned != size {
        return None;
    }
    let command = first_non_empty([
        c_chars_to_string(&info.pbi_comm),
        c_chars_to_string(&info.pbi_name),
        macos_proc_path(pid)
            .and_then(|path| {
                std::path::Path::new(&path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_default(),
    ]);
    let argv_parts = macos_proc_args(pid).unwrap_or_else(|| {
        macos_proc_path(pid)
            .map(|path| vec![path])
            .unwrap_or_else(|| vec![command.clone()])
    });
    let (argv, argv0) = display_argv(&argv_parts, &command);
    let start_time_ms = (info.pbi_start_tvsec as i64)
        .saturating_mul(1000)
        .saturating_add((info.pbi_start_tvusec as i64) / 1000);
    Some(ProcessRecord {
        pid: pid as i64,
        parent_pid: info.pbi_ppid as i64,
        command,
        argv,
        argv0,
        user: uid_name(info.pbi_uid),
        uid: info.pbi_uid as i64,
        status: macos_status(info.pbi_status),
        start_time_ms,
        sampling: None,
    })
}

#[cfg(target_os = "macos")]
const KINFO_PROC_SIZE: usize = 648;

/// Reads a `KERN_PROC_ALL` snapshot with headroom for a table that grows
/// between the size query and the read. macOS answers `ENOMEM` when it grew
/// past the buffer, so re-query and widen a bounded number of times.
#[cfg(target_os = "macos")]
fn macos_process_table_bytes(
    mut query_size: impl FnMut() -> std::io::Result<usize>,
    mut read: impl FnMut(&mut [u8]) -> std::io::Result<usize>,
) -> std::io::Result<Vec<u8>> {
    const ATTEMPTS: usize = 4;
    let mut attempt = 0;
    loop {
        let size = query_size()?;
        let capacity = size.saturating_add((size / 4).max(KINFO_PROC_SIZE));
        let mut buffer = vec![0u8; capacity];
        match read(&mut buffer) {
            Ok(returned) => {
                buffer.truncate(returned);
                return Ok(buffer);
            }
            Err(error) if error.raw_os_error() == Some(libc::ENOMEM) && attempt + 1 < ATTEMPTS => {}
            Err(error) => return Err(error),
        }
        attempt += 1;
    }
}

#[cfg(target_os = "macos")]
fn macos_process_records(span: Span) -> Result<Vec<ProcessRecord>, RuntimeError> {
    use std::ffi::c_void;
    use std::process::Command;

    // KERN_PROC_ALL provides stable metadata for every visible process in one
    // snapshot. macOS does not expose the complete command line through that
    // record, so ps supplies the same full-width command field used by the
    // host pstree implementation.
    const PID_OFFSET: usize = 40;
    const STATUS_OFFSET: usize = 36;
    const UID_OFFSET: usize = 420;
    const START_TIME_SECONDS_OFFSET: usize = 0;
    const START_TIME_MICROSECONDS_OFFSET: usize = 8;

    let mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_ALL, 0];
    let buffer = macos_process_table_bytes(
        || {
            let mut size = 0usize;
            // SAFETY: `mib` is an initialized four-integer control array and
            // `size` is a live out-parameter; no output buffer is written.
            let result = unsafe {
                libc::sysctl(
                    mib.as_ptr().cast_mut(),
                    mib.len() as u32,
                    std::ptr::null_mut(),
                    &mut size,
                    std::ptr::null_mut(),
                    0,
                )
            };
            if result != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(size)
        },
        |buffer| {
            let mut returned_size = buffer.len();
            // SAFETY: `mib` is initialized and `buffer` owns `returned_size`
            // writable bytes that sysctl fills up to that length.
            let result = unsafe {
                libc::sysctl(
                    mib.as_ptr().cast_mut(),
                    mib.len() as u32,
                    buffer.as_mut_ptr().cast::<c_void>(),
                    &mut returned_size,
                    std::ptr::null_mut(),
                    0,
                )
            };
            if result != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(returned_size)
        },
    )
    .map_err(|error| RuntimeError::host("process-list", &error).with_span(span))?;

    let mut metadata = Vec::with_capacity(buffer.len() / KINFO_PROC_SIZE);
    for row in buffer.as_chunks::<KINFO_PROC_SIZE>().0 {
        let pid = i32::from_ne_bytes(row[PID_OFFSET..PID_OFFSET + 4].try_into().unwrap());
        if pid <= 0 {
            continue;
        }
        let uid = u32::from_ne_bytes(row[UID_OFFSET..UID_OFFSET + 4].try_into().unwrap());
        let start_seconds = i64::from_ne_bytes(
            row[START_TIME_SECONDS_OFFSET..START_TIME_SECONDS_OFFSET + 8]
                .try_into()
                .unwrap(),
        );
        let start_microseconds = i64::from_ne_bytes(
            row[START_TIME_MICROSECONDS_OFFSET..START_TIME_MICROSECONDS_OFFSET + 8]
                .try_into()
                .unwrap(),
        );
        metadata.push(MacProcessMetadata {
            pid,
            uid: uid as i64,
            status: macos_status(row[STATUS_OFFSET] as u32),
            start_time_ms: start_seconds
                .saturating_mul(1000)
                .saturating_add(start_microseconds / 1000),
        });
    }
    metadata.sort_unstable_by_key(|record| record.pid);

    let output = Command::new("/bin/ps")
        .args(["-axwwo", "user=,pid=,ppid=,pgid=,command="])
        .output()
        .map_err(|error| RuntimeError::host("process-list", &error).with_span(span))?;
    if !output.status.success() {
        return Err(RuntimeError::new(
            "process-list",
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        )
        .with_span(span));
    }

    let mut records = Vec::with_capacity(metadata.len());
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Some((user, rest)) = macos_ps_field(line) else {
            continue;
        };
        let Some((pid, rest)) = macos_ps_field(rest) else {
            continue;
        };
        let Some((parent_pid, rest)) = macos_ps_field(rest) else {
            continue;
        };
        let Some((_process_group_id, command)) = macos_ps_field(rest) else {
            continue;
        };
        let Ok(pid) = pid.parse::<i32>() else {
            continue;
        };
        let Some(metadata) = metadata
            .binary_search_by_key(&pid, |record| record.pid)
            .ok()
            .map(|index| &metadata[index])
        else {
            continue;
        };
        let Ok(parent_pid) = parent_pid.parse::<i32>() else {
            continue;
        };
        let argv = command.trim_end().to_string();
        let argv0 = argv.split_whitespace().next().unwrap_or("").to_string();
        let command = std::path::Path::new(&argv0)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_default();
        records.push(ProcessRecord {
            pid: pid as i64,
            parent_pid: parent_pid as i64,
            command,
            argv,
            argv0,
            user: user.to_string(),
            uid: metadata.uid,
            status: metadata.status.clone(),
            start_time_ms: metadata.start_time_ms,
            sampling: None,
        });
    }
    records.sort_unstable_by_key(|record| record.pid);
    Ok(records)
}

#[cfg(target_os = "macos")]
#[derive(Clone, Debug)]
struct MacProcessMetadata {
    pid: i32,
    uid: i64,
    status: String,
    start_time_ms: i64,
}

#[cfg(target_os = "macos")]
fn macos_ps_field(input: &str) -> Option<(&str, &str)> {
    let input = input.trim_start();
    let end = input.find(char::is_whitespace)?;
    Some((&input[..end], &input[end..]))
}

#[cfg(target_os = "macos")]
fn macos_thread_ids(pid: i32) -> Vec<u64> {
    use std::ffi::c_void;

    const PROC_PIDLISTTHREADS: i32 = 6;
    let mut ids = vec![0u64; 256];
    loop {
        let returned = unsafe {
            libc::proc_pidinfo(
                pid,
                PROC_PIDLISTTHREADS,
                0,
                ids.as_mut_ptr().cast::<c_void>(),
                (ids.len() * std::mem::size_of::<u64>()) as i32,
            )
        };
        if returned <= 0 {
            return Vec::new();
        }
        let count = returned as usize / std::mem::size_of::<u64>();
        if count < ids.len() {
            ids.truncate(count);
            break;
        }
        ids.resize(ids.len() * 2, 0);
    }
    ids.into_iter().filter(|id| *id > 0).collect()
}

#[cfg(target_os = "macos")]
fn macos_thread_info(pid: i32, thread_id: u64) -> Option<libc::proc_threadinfo> {
    use std::ffi::c_void;

    let mut info: libc::proc_threadinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_threadinfo>() as i32;
    let returned = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTHREADINFO,
            thread_id,
            (&mut info as *mut libc::proc_threadinfo).cast::<c_void>(),
            size,
        )
    };
    (returned == size).then_some(info)
}

#[cfg(target_os = "macos")]
fn macos_proc_path(pid: i32) -> Option<String> {
    use std::ffi::c_void;

    let mut buffer = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let returned = unsafe {
        libc::proc_pidpath(
            pid,
            buffer.as_mut_ptr().cast::<c_void>(),
            buffer.len() as u32,
        )
    };
    if returned <= 0 {
        return None;
    }
    Some(String::from_utf8_lossy(&buffer[..returned as usize]).into_owned())
}

#[cfg(target_os = "macos")]
fn macos_proc_args(pid: i32) -> Option<Vec<String>> {
    use std::ffi::c_void;

    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size = 0usize;
    let result = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            mib.len() as u32,
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if result != 0 || size <= std::mem::size_of::<libc::c_int>() {
        return None;
    }
    let mut buffer = vec![0u8; size];
    let result = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            mib.len() as u32,
            buffer.as_mut_ptr().cast::<c_void>(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if result != 0 || size <= std::mem::size_of::<libc::c_int>() {
        return None;
    }
    buffer.truncate(size);
    let argc = i32::from_ne_bytes(buffer[..4].try_into().ok()?).max(0) as usize;
    let mut index = 4usize;
    while index < buffer.len() && buffer[index] != 0 {
        index += 1;
    }
    while index < buffer.len() && buffer[index] == 0 {
        index += 1;
    }
    let mut args = Vec::new();
    for _ in 0..argc {
        if index >= buffer.len() {
            break;
        }
        let start = index;
        while index < buffer.len() && buffer[index] != 0 {
            index += 1;
        }
        if index > start {
            args.push(String::from_utf8_lossy(&buffer[start..index]).into_owned());
        }
        while index < buffer.len() && buffer[index] == 0 {
            index += 1;
        }
    }
    (!args.is_empty()).then_some(args)
}

#[cfg(target_os = "macos")]
fn c_chars_to_string(chars: &[libc::c_char]) -> String {
    let bytes = chars
        .iter()
        .map(|ch| *ch as u8)
        .take_while(|byte| *byte != 0)
        .collect::<Vec<_>>();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(target_os = "macos")]
fn first_non_empty(values: [String; 3]) -> String {
    values
        .into_iter()
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn macos_status(status: u32) -> String {
    match status {
        1 => "I",
        2 => "R",
        3 => "S",
        4 => "T",
        5 => "Z",
        _ => "?",
    }
    .to_string()
}

#[cfg(target_os = "macos")]
fn macos_thread_status(state: i32) -> String {
    match state {
        1 => "R".to_string(),
        2 => "S".to_string(),
        3 => "W".to_string(),
        4 => "U".to_string(),
        5 => "H".to_string(),
        _ => state.to_string(),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn list_processes_impl(span: Span) -> Result<Vec<Value>, RuntimeError> {
    Err(RuntimeError::new(
        "unsupported-platform",
        "process.list is implemented on Linux and macOS",
    )
    .with_span(span))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn list_threads_impl(_pid: Option<i64>, span: Span) -> Result<Vec<Value>, RuntimeError> {
    Err(RuntimeError::new(
        "unsupported-platform",
        "process.threads is implemented on Linux and macOS",
    )
    .with_span(span))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn process_stats_impl(_pid: i64, _span: Span) -> Result<ProcessStatsRecord, RuntimeError> {
    Ok(empty_process_stats())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn port_processes_impl(
    _port: Option<u16>,
    _pid: Option<i64>,
    span: Span,
) -> Result<Vec<Value>, RuntimeError> {
    Err(RuntimeError::new(
        "unsupported-platform",
        "process.port and process.ports are implemented on Linux and macOS",
    )
    .with_span(span))
}

#[cfg(all(test, target_os = "linux"))]
mod linux_sample_process_tests {
    use super::{
        linux_missing_process, linux_process_vanished, linux_stat_text, sample_processes,
    };
    use crate::runtime::value::Value;
    use crate::source::{SourceId, Span};
    use std::fs::{self, File};
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::symlink;
    use std::path::Path;
    use std::process::{Child, Command};

    const EXITED_STAT: &str = "28197 (true) X 0 -1 -1 0 -1 4227084 74 0 0 0 0 0 0 0 20 0 0 0 38168742 0 0 0 0 0 0 0 0 0 0 0 0 1 0 0 17 13 0 0 0 0 0 0 0 0 0 0 0 0 0\n";

    fn write_stat_fixture(root: &Path, stat: &str) {
        let process_root = root.join("28197");
        fs::create_dir(&process_root).expect("create process fixture");
        fs::write(process_root.join("stat"), stat).expect("write process stat fixture");
    }

    struct ChildGuard(Child);

    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn sample_processes_skips_esrch_from_a_held_proc_stat_file() {
        let root = tempfile::tempdir().expect("create proc fixture");
        let child = Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .expect("spawn proc fixture child");
        let mut child = ChildGuard(child);
        let pid = child.0.id();
        let stat = File::open(format!("/proc/{pid}/stat")).expect("open live child stat");
        let process_root = root.path().join(pid.to_string());
        fs::create_dir(&process_root).expect("create process fixture");
        let stat_link = process_root.join("stat");
        symlink(format!("/proc/self/fd/{}", stat.as_raw_fd()), &stat_link)
            .expect("link process stat to held proc descriptor");
        child.0.kill().expect("stop proc fixture child");
        child.0.wait().expect("reap proc fixture child");

        let error = linux_stat_text(&stat_link).expect_err("dead proc stat reports ESRCH");
        assert_eq!(error.raw_os_error(), Some(libc::ESRCH));

        let records = sample_processes(root.path(), 0, 100, Span::new(SourceId::new(0), 0, 0))
            .expect("vanished process is skipped");
        assert!(records.is_empty());
    }

    #[test]
    fn sample_processes_skips_exited_stat_with_invalid_process_group_fields() {
        let root = tempfile::tempdir().expect("create proc fixture");
        write_stat_fixture(root.path(), EXITED_STAT);

        let records = sample_processes(root.path(), 0, 100, Span::new(SourceId::new(0), 0, 0))
            .expect("exited process is skipped");
        assert!(records.is_empty());
    }

    #[test]
    fn sample_processes_rejects_invalid_process_group_fields_for_live_stat() {
        let root = tempfile::tempdir().expect("create proc fixture");
        let live_stat = EXITED_STAT.replacen(") X ", ") S ", 1);
        write_stat_fixture(root.path(), &live_stat);

        let error = sample_processes(root.path(), 0, 100, Span::new(SourceId::new(0), 0, 0))
            .expect_err("live malformed process stat stays an error");
        assert_eq!(error.kind, "linux-sample");
    }

    #[test]
    fn sample_processes_keeps_valid_live_stat() {
        let root = tempfile::tempdir().expect("create proc fixture");
        let live_stat = EXITED_STAT.replace(") X 0 -1 -1 ", ") S 0 1 1 ");
        write_stat_fixture(root.path(), &live_stat);

        let records = sample_processes(root.path(), 0, 100, Span::new(SourceId::new(0), 0, 0))
            .expect("valid live process stat");
        assert_eq!(records.len(), 1);
    }

    #[test]
    fn linux_process_vanished_matches_only_not_found_and_esrch() {
        assert!(linux_process_vanished(&std::io::Error::from(std::io::ErrorKind::NotFound)));
        assert!(linux_process_vanished(&std::io::Error::from_raw_os_error(libc::ESRCH)));
        assert!(!linux_process_vanished(&std::io::Error::from(std::io::ErrorKind::PermissionDenied)));
        assert!(!linux_process_vanished(&std::io::Error::from_raw_os_error(libc::EIO)));
    }

    #[test]
    fn process_stats_only_classifies_confirmed_absent_pid_as_missing() {
        let root = tempfile::tempdir().expect("create proc fixture");
        fs::create_dir(root.path().join("self")).expect("create proc self");
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert!(linux_missing_process(root.path(), 12345, &missing));

        let existing = root.path().join("12345");
        fs::create_dir(&existing).expect("create existing process directory");
        assert!(!linux_missing_process(root.path(), 12345, &missing));
        assert!(!linux_missing_process(
            root.path(),
            12345,
            &std::io::Error::from(std::io::ErrorKind::PermissionDenied),
        ));

        let no_procfs = tempfile::tempdir().expect("create unavailable proc fixture");
        assert!(!linux_missing_process(no_procfs.path(), 12345, &missing));
    }

    #[test]
    fn sample_processes_propagates_unexpected_stat_io_errors() {
        let root = tempfile::tempdir().expect("create proc fixture");
        let process_root = root.path().join("123");
        fs::create_dir_all(process_root.join("stat")).expect("create invalid stat file type");

        let error = sample_processes(root.path(), 0, 100, Span::new(SourceId::new(0), 0, 0))
            .expect_err("unexpected process stat I/O error stays an error");
        assert_eq!(error.kind, "linux-sample");
        assert!(matches!(error.payload.get("errno"), Some(Value::Int(errno)) if *errno == libc::EISDIR as i64));
    }
}

#[cfg(all(test, target_os = "macos"))]
mod macos_process_table_tests {
    use super::macos_process_table_bytes;

    #[test]
    fn retries_with_wider_headroom_when_the_table_grew() {
        let mut sizes = [100usize, 1000].into_iter();
        let mut capacities = Vec::new();
        let bytes = macos_process_table_bytes(
            || Ok(sizes.next().unwrap_or(1000)),
            |buffer| {
                capacities.push(buffer.len());
                if buffer.len() < 1000 {
                    Err(std::io::Error::from_raw_os_error(libc::ENOMEM))
                } else {
                    Ok(1000)
                }
            },
        )
        .expect("the second snapshot fits the grown table");
        assert_eq!(bytes.len(), 1000);
        assert_eq!(capacities.len(), 2);
        assert!(capacities[1] >= 1000);
    }

    #[test]
    fn reports_enomem_after_bounded_attempts() {
        let error = macos_process_table_bytes(
            || Ok(10),
            |_| Err(std::io::Error::from_raw_os_error(libc::ENOMEM)),
        )
        .expect_err("persistent ENOMEM is reported");
        assert_eq!(error.raw_os_error(), Some(libc::ENOMEM));
    }

    #[test]
    fn reports_other_errors_without_retrying() {
        let mut reads = 0;
        let error = macos_process_table_bytes(
            || Ok(10),
            |_| {
                reads += 1;
                Err(std::io::Error::from_raw_os_error(libc::EPERM))
            },
        )
        .expect_err("other failures are reported");
        assert_eq!(error.raw_os_error(), Some(libc::EPERM));
        assert_eq!(reads, 1);
    }
}
