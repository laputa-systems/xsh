//! The API-to-effect table, generated from
//! `formal/Xsh/Effects/ApiClassification.lean` by
//! `formal/scripts/ExportEffects.lean`. Do not edit: change the Lean
//! definition and run the script.

use super::{Functions, MethodRow, ModuleCallRow};
use crate::syntax::node::Effect;
use xsh_registry::signature::MethodReceiver;

/// The module-call rows; the first row that applies wins (`moduleCallRows`).
pub(super) const MODULE_CALL_ROWS: [ModuleCallRow; 36] = [
    ModuleCallRow {
        modules: &["fs", "sqlite", "archive", "compression", "fat", "diff", "elf", "patch", "user", "group", "module"],
        functions: Functions::Any,
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["bytes"],
        functions: Functions::Named(&["resize", "read_at", "write_at", "zero_at", "copy", "copy_file"]),
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["io"],
        functions: Functions::Any,
        linux_only: false,
        effects: &[Effect::Io],
    },
    ModuleCallRow {
        modules: &["tui"],
        functions: Functions::Named(&["read_secret"]),
        linux_only: false,
        effects: &[Effect::Io],
    },
    ModuleCallRow {
        modules: &["net"],
        functions: Functions::Named(&["validate_root_bundle", "parse_request_head", "parse_url"]),
        linux_only: false,
        effects: &[],
    },
    ModuleCallRow {
        modules: &["net", "dns"],
        functions: Functions::Any,
        linux_only: false,
        effects: &[Effect::Net],
    },
    ModuleCallRow {
        modules: &["env", "random"],
        functions: Functions::Any,
        linux_only: false,
        effects: &[Effect::Env],
    },
    ModuleCallRow {
        modules: &["crypto"],
        functions: Functions::Named(&["sae_p256_start"]),
        linux_only: false,
        effects: &[Effect::Env],
    },
    ModuleCallRow {
        modules: &["cpu"],
        functions: Functions::Named(&["count"]),
        linux_only: false,
        effects: &[Effect::Env],
    },
    ModuleCallRow {
        modules: &["error"],
        functions: Functions::Any,
        linux_only: false,
        effects: &[Effect::Error],
    },
    ModuleCallRow {
        modules: &["time"],
        functions: Functions::Named(&["millis", "seconds"]),
        linux_only: false,
        effects: &[],
    },
    ModuleCallRow {
        modules: &["time"],
        functions: Functions::Any,
        linux_only: false,
        effects: &[Effect::Time],
    },
    ModuleCallRow {
        modules: &["system"],
        functions: Functions::Named(&["parse_long_double", "format_long_double", "long_double_precision"]),
        linux_only: false,
        effects: &[],
    },
    ModuleCallRow {
        modules: &["system"],
        functions: Functions::Any,
        linux_only: false,
        effects: &[Effect::Env],
    },
    ModuleCallRow {
        modules: &["applet"],
        functions: Functions::Any,
        linux_only: false,
        effects: &[Effect::Process],
    },
    ModuleCallRow {
        modules: &["process", "unix", "linux"],
        functions: Functions::Named(&["command_argv", "argv_words"]),
        linux_only: false,
        effects: &[],
    },
    ModuleCallRow {
        modules: &["linux"],
        functions: Functions::Named(&["sample"]),
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["unix"],
        functions: Functions::Named(&["uptime_seconds"]),
        linux_only: true,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["linux"],
        functions: Functions::Named(&["socket", "connect", "bind", "listen", "accept", "sendto", "recvfrom", "link_up", "link_down", "set_ipv4_address", "flush_ipv4_addresses", "add_default_ipv4_route", "del_default_ipv4_route"]),
        linux_only: false,
        effects: &[Effect::Process, Effect::Net],
    },
    ModuleCallRow {
        modules: &["unix"],
        functions: Functions::Named(&["connect_stream", "listen_stream", "accept_stream", "read_fd", "write_fd", "write_all_fd", "notify_ready", "poll_fds"]),
        linux_only: false,
        effects: &[Effect::Process, Effect::Net],
    },
    ModuleCallRow {
        modules: &["process", "unix", "linux", "darwin"],
        functions: Functions::Any,
        linux_only: false,
        effects: &[Effect::Process],
    },
    ModuleCallRow {
        modules: &["codec"],
        functions: Functions::Named(&["read", "read_as", "read_all", "write"]),
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["json", "yaml", "toml", "ini", "csv"],
        functions: Functions::Named(&["read", "write"]),
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["json"],
        functions: Functions::Named(&["write_lines"]),
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["mime"],
        functions: Functions::Named(&["lookup_ext", "lookup_path"]),
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["path"],
        functions: Functions::Named(&["absolute", "resolve"]),
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["hash"],
        functions: Functions::Named(&["digest_file", "checksum", "md5", "sha1", "sha256", "sha512", "verify_file"]),
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["hash"],
        functions: Functions::Named(&["digest_stdin", "checksum_stdin"]),
        linux_only: false,
        effects: &[Effect::Io],
    },
    ModuleCallRow {
        modules: &["ssh"],
        functions: Functions::Named(&["connect", "connect_all", "exec"]),
        linux_only: false,
        effects: &[Effect::Fs, Effect::Net],
    },
    ModuleCallRow {
        modules: &["ssh"],
        functions: Functions::Named(&["close"]),
        linux_only: false,
        effects: &[Effect::Net],
    },
    ModuleCallRow {
        modules: &["ssh"],
        functions: Functions::Named(&["info"]),
        linux_only: false,
        effects: &[],
    },
    ModuleCallRow {
        modules: &["test"],
        functions: Functions::Named(&["temp_dir", "temp_file", "linux_fake", "unix_fake"]),
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["test"],
        functions: Functions::Named(&["run_script", "run_xsh", "run_xsht_trace", "expect"]),
        linux_only: false,
        effects: &[Effect::Fs, Effect::Process],
    },
    ModuleCallRow {
        modules: &["test"],
        functions: Functions::Named(&["timeout", "temp_path", "mock", "calls"]),
        linux_only: false,
        effects: &[],
    },
    ModuleCallRow {
        modules: &["hash"],
        functions: Functions::Named(&["digest_stream"]),
        linux_only: false,
        effects: &[],
    },
    ModuleCallRow {
        modules: &["utils"],
        functions: Functions::Named(&["cache"]),
        linux_only: false,
        effects: &[],
    },
];

/// The method rows; the first row that applies wins (`methodRows`).
pub(super) const METHOD_ROWS: [MethodRow; 5] = [
    MethodRow {
        receivers: &[MethodReceiver::Path],
        impure_only: true,
        effects: &[Effect::Fs],
    },
    MethodRow {
        receivers: &[MethodReceiver::EnvPathList],
        impure_only: false,
        effects: &[Effect::Env],
    },
    MethodRow {
        receivers: &[MethodReceiver::ProcessHandle],
        impure_only: false,
        effects: &[Effect::Process],
    },
    MethodRow {
        receivers: &[MethodReceiver::NetJob, MethodReceiver::TcpListener, MethodReceiver::TcpConnection, MethodReceiver::UdpSocket, MethodReceiver::HttpStream, MethodReceiver::Http2Connection],
        impure_only: false,
        effects: &[Effect::Net],
    },
    MethodRow {
        receivers: &[MethodReceiver::FsRoot, MethodReceiver::FsFile, MethodReceiver::SharedMap, MethodReceiver::SqliteDb],
        impure_only: false,
        effects: &[Effect::Fs],
    },
];
