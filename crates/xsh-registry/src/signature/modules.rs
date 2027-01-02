use crate::records::{linux_sample_type, linux_module_plan_type, linux_blockdev_info_type, linux_privileges_type, linux_namespace_type};
use crate::records::{hv_gic_config_type, hv_perms_type};
use crate::records::linux_system_v_semaphore_element_type;

use super::methods::{bytes_copy_type, cli_token_type};
use super::streams::fs_entry_stream;
use super::{
    ApiArgCheck, ApiDocs, ApiSpec, CodecSchemaIntrinsic, ImplBinding, ParamSig, LabelRule, BTreeMap, ModuleEntry, ModuleFnSig, ModuleSig, RuntimeOp, Type,
    archive_entry_type, btree_map, default_param, diff_result_type, dns_host_type, dns_lookup_type,
    elf_info_type, env_entry_type, env_path_entry_type, env_raw_entry_type, fs_copy_tree_result_type,
    fs_file_type, fs_filesystem_stats_type, fs_lock_type, fs_shared_map_type, fs_mount_type, fs_remove_manifest_result_type,
    fs_root_type, group_record_type, hash_check_line_type, linux_blkid_type,
    linux_block_device_type, linux_disk_usage_type, linux_file_attrs_type, linux_fsck_type,
    linux_loop_device_type, linux_meminfo_type, linux_modinfo_type,
    linux_module_type, linux_network_dump_type, linux_open_file_type, linux_partition_table_type,
    linux_rfkill_type, linux_uevent_type, measured_command_type, mime_info_type,
    mime_parse_type, labeled_param, module_sig, net_pool_type, net_response_type, param, patch_result_type,
    process_entry_type, process_port_type, process_stats_type, process_thread_type,
    process_capture_type, process_wait_any_type, result, script_sig, script_sig_with_arg_check, sig, sig_with_arg_check,
    signal_record_type, spawn_record_type, system_execution_units_type, system_memory_type,
    system_os_release_type, uname_record_type, unix_child_event_type, unix_id_type,
    unix_kill_all_result_type, unix_logged_process_group_type, unix_pid1_event_type,
    unix_pid1_shutdown_type, unix_spawned_child_type, unix_tty_attrs_type, user_record_type,
    value_methods,
};
#[cfg(feature = "native-tests")]
use super::{test_call_type, test_context_type, test_script_output_type};

pub(in crate::signature) fn build_api_spec() -> ApiSpec {
    ApiSpec::from_signatures(
        vec![
            ModuleEntry {
                name: "applet",
                sig: applet_module(),
            },
            ModuleEntry {
                name: "archive",
                sig: archive_module(),
            },
            ModuleEntry {
                name: "bytes",
                sig: bytes_module(),
            },
            ModuleEntry {
                name: "cli",
                sig: cli_module(),
            },
            ModuleEntry { name: "codec", sig: codec_module() },
            ModuleEntry { name: "csv", sig: csv_module() },
            ModuleEntry {
                name: "compression",
                sig: compression_module(),
            },
            ModuleEntry {
                name: "crypto",
                sig: crypto_module(),
            },
            ModuleEntry {
                name: "cpu",
                sig: cpu_module(),
            },
            ModuleEntry {
                name: "darwin",
                sig: darwin_module(),
            },
            ModuleEntry {
                name: "diff",
                sig: diff_module(),
            },
            ModuleEntry {
                name: "dns",
                sig: dns_module(),
            },
            ModuleEntry {
                name: "elf",
                sig: elf_module(),
            },
            ModuleEntry {
                name: "env",
                sig: env_module(),
            },
            ModuleEntry {
                name: "error",
                sig: error_module(),
            },
            ModuleEntry {
                name: "fs",
                sig: fs_module(),
            },
            ModuleEntry {
                name: "group",
                sig: group_module(),
            },
            ModuleEntry {
                name: "hash",
                sig: hash_module(),
            },
            ModuleEntry {
                name: "ini",
                sig: ini_module(),
            },
            ModuleEntry {
                name: "io",
                sig: io_module(),
            },
            ModuleEntry {
                name: "json",
                sig: json_module(),
            },
            ModuleEntry {
                name: "linux",
                sig: linux_module(),
            },
            ModuleEntry {
                name: "map",
                sig: map_module(),
            },
            ModuleEntry {
                name: "mime",
                sig: mime_module(),
            },
            ModuleEntry {
                name: "module",
                sig: module_module(),
            },
            ModuleEntry {
                name: "net",
                sig: net_module(),
            },
            ModuleEntry {
                name: "patch",
                sig: patch_module(),
            },
            ModuleEntry {
                name: "path",
                sig: path_module(),
            },
            ModuleEntry {
                name: "process",
                sig: process_module(),
            },
            ModuleEntry {
                name: "system",
                sig: system_module(),
            },
            ModuleEntry {
                name: "random",
                sig: random_module(),
            },
            ModuleEntry {
                name: "regex",
                sig: regex_module(),
            },
            ModuleEntry {
                name: "shlex",
                sig: shlex_module(),
            },
            ModuleEntry {
                name: "set",
                sig: set_module(),
            },
            ModuleEntry {
                name: "ssh",
                sig: ssh_module(),
            },
            #[cfg(feature = "tools")]
            ModuleEntry { name: "syntax", sig: syntax_module() },
            #[cfg(feature = "native-tests")]
            ModuleEntry {
                name: "test",
                sig: test_module(),
            },
            ModuleEntry {
                name: "template",
                sig: template_module(),
            },
            ModuleEntry {
                name: "time",
                sig: time_module(),
            },
            ModuleEntry { name: "toml", sig: toml_module() },
            ModuleEntry {
                name: "tui",
                sig: tui_module(),
            },
            ModuleEntry {
                name: "unix",
                sig: unix_module(),
            },
            ModuleEntry {
                name: "user",
                sig: user_module(),
            },
            ModuleEntry {
                name: "utils",
                sig: utils_module(),
            },
            ModuleEntry { name: "yaml", sig: yaml_module() },
            ModuleEntry {
                name: "sqlite",
                sig: sqlite_module(),
            },
        ],
        value_methods(),
    )
}
/// Target-aware implementation binding for Linux uptime policy.
///
/// The paired signatures are identical; only Linux runs embedded XSH.
#[cfg(target_os = "linux")]
fn linux_uptime_entry(
    script: super::ModuleFnSig,
    _native: super::ModuleFnSig,
) -> super::ModuleFnSig {
    script
}

#[cfg(not(target_os = "linux"))]
fn linux_uptime_entry(
    _script: super::ModuleFnSig,
    native: super::ModuleFnSig,
) -> super::ModuleFnSig {
    native
}

fn error_module() -> ModuleSig {
    module_sig(vec![
        (
            "fail",
            sig(
                vec![param("message", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::ResultContext,
            ),
        ),
        (
            "failure",
            sig(
                vec![param("message", Type::Str)],
                Type::Error,
                true,
                RuntimeOp::ErrorFailure,
            ),
        ),
    ])
}

fn applet_user_type() -> Type {
    Type::Record(btree_map(vec![
        ("name".to_string(), Type::Str),
        ("uid".to_string(), Type::Int),
        ("gid".to_string(), Type::Int),
        ("home".to_string(), Type::Path),
        ("shell".to_string(), Type::Str),
    ]))
}

fn applet_module() -> ModuleSig {
    let user = || param("user", applet_user_type());
    module_sig(vec![
        (
            "hash_password",
            sig(
                vec![param("password", Type::Str), param("algorithm", Type::Str)],
                result(Type::Str),
                false,
                RuntimeOp::AppletHashPassword,
            ),
        ),
        (
            "verify_password",
            sig(
                vec![param("password", Type::Str), param("hash", Type::Str)],
                Type::Bool,
                false,
                RuntimeOp::AppletVerifyPassword,
            ),
        ),
        (
            "current_euid",
            sig(Vec::new(), Type::Int, false, RuntimeOp::AppletCurrentEuid),
        ),
        (
            "test_host",
            sig(Vec::new(), Type::Bool, true, RuntimeOp::AppletTestHost),
        ),
        (
            "current_exe",
            sig(
                Vec::new(),
                result(Type::Path),
                false,
                RuntimeOp::AppletCurrentExe,
            ),
        ),
        (
            "login_session",
            sig(
                vec![
                    user(),
                    param("preserve_env", Type::Bool),
                    param("host", Type::Str),
                ],
                result(Type::Int),
                false,
                RuntimeOp::AppletLoginSession,
            ),
        ),
        (
            "su_session",
            sig(
                vec![
                    user(),
                    param("login", Type::Bool),
                    param("preserve_env", Type::Bool),
                    param("shell", Type::Optional(Box::new(Type::Path))),
                    param("command", Type::Str),
                    param("extra_args", Type::List(Box::new(Type::Str))),
                ],
                result(Type::Int),
                false,
                RuntimeOp::AppletSuSession,
            ),
        ),
        (
            "sulogin_session",
            sig(
                vec![user()],
                result(Type::Int),
                false,
                RuntimeOp::AppletSuloginSession,
            ),
        ),
    ])
}

/// The one union with a stream member: a registered operation reads an archive
/// from any of these sources and never tests a stream's items.
pub fn archive_source_type() -> Type {
    Type::Union(vec![
        Type::Path,
        Type::Bytes,
        Type::Stream(Box::new(Type::Bytes)),
    ])
}

pub(in crate::signature) fn net_result(ok: Type) -> Type {
    Type::Result(Box::new(ok), Box::new(Type::ErrorFamily("NetError")))
}

pub(in crate::signature) fn archive_result(ok: Type) -> Type {
    Type::Result(Box::new(ok), Box::new(Type::ErrorFamily("ArchiveError")))
}

pub(in crate::signature) fn archive_enum(name: &'static str) -> Type {
    Type::Enum(name)
}

fn archive_module() -> ModuleSig {
    use crate::enums::{
        ARCHIVE_COLLISION, ARCHIVE_COMPRESSION, ARCHIVE_FORMAT, ARCHIVE_LINKS, ARCHIVE_MODES,
        ARCHIVE_OWNERSHIP, ARCHIVE_SPECIAL,
    };
    let optional_uint = || Type::Optional(Box::new(Type::UInt));
    module_sig(vec![
        (
            "list",
            sig(
                vec![
                    param("source", archive_source_type()),
                    param("format", archive_enum(ARCHIVE_FORMAT)),
                    default_param("compression", archive_enum(ARCHIVE_COMPRESSION)),
                    default_param("members", Type::List(Box::new(Type::Path))),
                    default_param("max_output", optional_uint()),
                    default_param("max_entry", optional_uint()),
                    default_param("max_entries", optional_uint()),
                ],
                archive_result(Type::Stream(Box::new(archive_entry_type()))),
                false,
                RuntimeOp::ArchiveList,
            ),
        ),
        (
            "extract",
            sig(
                vec![
                    param("source", archive_source_type()),
                    param("dest", Type::Path),
                    param("format", archive_enum(ARCHIVE_FORMAT)),
                    default_param("compression", archive_enum(ARCHIVE_COMPRESSION)),
                    default_param("members", Type::List(Box::new(Type::Path))),
                    default_param("strip_components", Type::UInt),
                    default_param("collision", archive_enum(ARCHIVE_COLLISION)),
                    default_param("links", archive_enum(ARCHIVE_LINKS)),
                    default_param("special", archive_enum(ARCHIVE_SPECIAL)),
                    default_param("modes", archive_enum(ARCHIVE_MODES)),
                    default_param("ownership", archive_enum(ARCHIVE_OWNERSHIP)),
                    default_param("max_output", optional_uint()),
                    default_param("max_entry", optional_uint()),
                    default_param("max_entries", optional_uint()),
                ],
                archive_result(Type::Unit),
                false,
                RuntimeOp::ArchiveExtract,
            ),
        ),
        (
            "create",
            sig(
                vec![
                    param("dest", Type::Path),
                    param("root", Type::Path),
                    param("entries", Type::List(Box::new(Type::Path))),
                    param("format", archive_enum(ARCHIVE_FORMAT)),
                    default_param("compression", archive_enum(ARCHIVE_COMPRESSION)),
                    default_param("level", Type::Optional(Box::new(Type::Int))),
                    default_param("collision", archive_enum(ARCHIVE_COLLISION)),
                ],
                archive_result(Type::Unit),
                false,
                RuntimeOp::ArchiveCreate,
            ),
        ),
        (
            "compress",
            sig(
                vec![
                    param("source", Type::Path),
                    param("dest", Type::Path),
                    default_param("format", archive_enum(ARCHIVE_COMPRESSION)),
                    default_param("level", Type::Optional(Box::new(Type::Int))),
                    default_param("collision", archive_enum(ARCHIVE_COLLISION)),
                ],
                archive_result(Type::Unit),
                false,
                RuntimeOp::ArchiveCompress,
            ),
        ),
        (
            "decompress",
            sig(
                vec![
                    param("source", Type::Path),
                    param("dest", Type::Path),
                    default_param("format", archive_enum(ARCHIVE_COMPRESSION)),
                    default_param("collision", archive_enum(ARCHIVE_COLLISION)),
                ],
                archive_result(Type::Unit),
                false,
                RuntimeOp::ArchiveDecompress,
            ),
        ),
        (
            "decompress_bytes",
            sig(
                vec![
                    param("source", Type::Path),
                    default_param("format", archive_enum(ARCHIVE_COMPRESSION)),
                    default_param("max_bytes", optional_uint()),
                ],
                archive_result(Type::Bytes),
                false,
                RuntimeOp::ArchiveDecompressBytes,
            ),
        ),
    ])
}

fn elf_module() -> ModuleSig {
    module_sig(vec![(
        "inspect",
        sig(
            vec![param("path", Type::Path)],
            result(elf_info_type()),
            false,
            RuntimeOp::ElfInspect,
        ),
    )])
}

fn cli_module() -> ModuleSig {
    module_sig(vec![
        (
            "parse",
            sig(
                vec![
                    param("argv", Type::List(Box::new(Type::Str))),
                    param("schema", Type::Record(BTreeMap::new())),
                    default_param("command", Type::Str),
                ],
                result(Type::Record(BTreeMap::new())),
                true,
                RuntimeOp::CliParse,
            ),
        ),
        (
            "parse_full",
            sig(
                vec![
                    param("argv", Type::List(Box::new(Type::Str))),
                    param("schema", Type::Record(BTreeMap::new())),
                    default_param("env", Type::Record(BTreeMap::new())),
                    default_param("command", Type::Str),
                ],
                result(Type::Record(BTreeMap::from(
                    crate::types::cli_full_fields(
                        Type::Record(BTreeMap::new()),
                        Type::Record(BTreeMap::new()),
                        Type::List(Box::new(Type::Str)),
                    )
                    .map(|(name, ty)| (name.to_string(), ty)),
                ))),
                true,
                RuntimeOp::CliParseFull,
            ),
        ),
        (
            "applet",
            sig(
                vec![
                    param("argv", Type::List(Box::new(Type::Str))),
                    param("schema", Type::Record(BTreeMap::new())),
                    default_param("command", Type::Str),
                ],
                result(Type::Record(BTreeMap::new())),
                true,
                RuntimeOp::CliApplet,
            ),
        ),
        (
            "usage",
            sig(
                vec![
                    param("schema", Type::Record(BTreeMap::new())),
                    default_param("command", Type::Str),
                ],
                Type::Str,
                true,
                RuntimeOp::CliUsage,
            ),
        ),
        (
            "commands",
            sig(
                vec![
                    param("argv", Type::List(Box::new(Type::Str))),
                    param("commands", Type::Record(BTreeMap::new())),
                ],
                result(Type::Record(BTreeMap::new())),
                true,
                RuntimeOp::CliCommands,
            ),
        ),
        (
            "commands",
            sig(
                vec![
                    param("argv", Type::List(Box::new(Type::Str))),
                    param("rootless_default", Type::Str),
                    param("commands", Type::Record(BTreeMap::new())),
                    default_param("fallback_command", Type::Record(BTreeMap::new())),
                ],
                result(Type::Record(BTreeMap::new())),
                true,
                RuntimeOp::CliCommands,
            ),
        ),
        (
            "tokens",
            sig(
                vec![
                    param("argv", Type::List(Box::new(Type::Str))),
                    default_param("value_flags", Type::List(Box::new(Type::Str))),
                ],
                result(Type::List(Box::new(cli_token_type()))),
                true,
                RuntimeOp::CliTokens,
            ),
        ),
    ])
}

fn io_module() -> ModuleSig {
    module_sig(vec![
        (
            "stdin_read",
            sig(
                vec![param("max_bytes", Type::Int)],
                result(Type::Bytes),
                false,
                RuntimeOp::IoStdinRead,
            ),
        ),
        (
            "write_stderr",
            sig(
                vec![param("text", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::IoWriteStderr,
            ),
        ),
        (
            "write_stderr_bytes",
            sig(
                vec![param("data", Type::Bytes)],
                result(Type::Unit),
                false,
                RuntimeOp::IoWriteStderrBytes,
            ),
        ),
        (
            "flush_stderr",
            sig(Vec::new(), result(Type::Unit), false, RuntimeOp::IoFlushStderr),
        ),
        (
            "stdin_bytes",
            sig(
                Vec::new(),
                result(Type::Bytes),
                false,
                RuntimeOp::IoStdinBytes,
            ),
        ),
        (
            "stdin_text",
            sig(Vec::new(), result(Type::Str), false, RuntimeOp::IoStdinText),
        ),
        (
            "stdin_line",
            sig(Vec::new(), result(Type::Str), false, RuntimeOp::IoStdinLine),
        ),
        (
            "write_stdout",
            sig(
                vec![param("text", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::IoWriteStdout,
            ),
        ),
        (
            "write_stdout_bytes",
            sig(
                vec![param("data", Type::Bytes)],
                result(Type::Unit),
                false,
                RuntimeOp::IoWriteStdoutBytes,
            ),
        ),
        (
            "flush_stdout",
            sig(
                Vec::new(),
                result(Type::Unit),
                false,
                RuntimeOp::IoFlushStdout,
            ),
        ),
    ])
}

fn ini_module() -> ModuleSig {
    let record = || Type::Record(BTreeMap::new());
    module_sig(vec![
        (
            "decode",
            sig(
                vec![param("text", Type::Str)],
                result(record()),
                true,
                RuntimeOp::IniDecode,
            ),
        ),
        (
            "read",
            sig(
                vec![param("path", Type::Path)],
                result(record()),
                false,
                RuntimeOp::IniRead,
            ),
        ),
        (
            "encode",
            sig(
                vec![param("value", record())],
                result(Type::Str),
                true,
                RuntimeOp::IniEncode,
            ),
        ),
        (
            "write",
            sig(
                vec![
                    param("path", Type::Path),
                    param("value", record()),
                    default_param("overwrite", Type::Bool),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::IniWrite,
            ),
        ),
    ])
}

fn bytes_module() -> ModuleSig {
    module_sig(vec![
        (
            "zero",
            sig(
                vec![param("length", Type::Int)],
                result(Type::Bytes),
                true,
                RuntimeOp::BytesZero,
            ),
        ),
        (
            "from_ints",
            sig(
                vec![param("values", Type::List(Box::new(Type::Int)))],
                result(Type::Bytes),
                true,
                RuntimeOp::BytesFromInts,
            ),
        ),
        (
            "squeeze",
            sig(
                vec![param("data", Type::Bytes), param("byte", Type::Int)],
                result(Type::Bytes),
                true,
                RuntimeOp::BytesSqueeze,
            ),
        ),
        (
            "repeat_prefix_count",
            sig(
                vec![param("data", Type::Bytes), param("pattern", Type::Bytes)],
                result(Type::Int),
                true,
                RuntimeOp::BytesRepeatPrefixCount,
            ),
        ),
        (
            "from_text",
            sig(
                vec![param("text", Type::Str)],
                Type::Bytes,
                true,
                RuntimeOp::BytesFromText,
            ),
        ),
        (
            "concat",
            sig(
                vec![param("chunks", Type::List(Box::new(Type::Bytes)))],
                Type::Bytes,
                true,
                RuntimeOp::BytesConcat,
            ),
        ),
        (
            "human",
            sig(
                vec![param("size", Type::Int)],
                Type::Str,
                true,
                RuntimeOp::BytesHuman,
            ),
        ),
        (
            "pack_le",
            sig(
                vec![param("value", Type::Int), param("width", Type::Int)],
                result(Type::Bytes),
                true,
                RuntimeOp::BytesPackLe,
            ),
        ),
        (
            "pack_be",
            sig(
                vec![param("value", Type::Int), param("width", Type::Int)],
                result(Type::Bytes),
                true,
                RuntimeOp::BytesPackBe,
            ),
        ),
        (
            "unpack_le",
            sig(
                vec![
                    param("data", Type::Bytes),
                    param("width", Type::Int),
                    default_param("offset", Type::UInt),
                ],
                result(Type::Int),
                true,
                RuntimeOp::BytesUnpackLe,
            ),
        ),
        (
            "unpack_be",
            sig(
                vec![
                    param("data", Type::Bytes),
                    param("width", Type::Int),
                    default_param("offset", Type::UInt),
                ],
                result(Type::Int),
                true,
                RuntimeOp::BytesUnpackBe,
            ),
        ),
        (
            "read_le",
            sig(
                vec![
                    param("data", Type::Bytes),
                    param("width", Type::Int),
                    default_param("offset", Type::UInt),
                ],
                Type::Optional(Box::new(Type::Int)),
                true,
                RuntimeOp::BytesReadLe,
            ),
        ),
        (
            "read_be",
            sig(
                vec![
                    param("data", Type::Bytes),
                    param("width", Type::Int),
                    default_param("offset", Type::UInt),
                ],
                Type::Optional(Box::new(Type::Int)),
                true,
                RuntimeOp::BytesReadBe,
            ),
        ),
        (
            "with_le",
            sig(
                vec![
                    param("data", Type::Bytes),
                    param("value", Type::Int),
                    param("width", Type::Int),
                    default_param("offset", Type::UInt),
                ],
                Type::Optional(Box::new(Type::Bytes)),
                true,
                RuntimeOp::BytesWithLe,
            ),
        ),
        (
            "with_be",
            sig(
                vec![
                    param("data", Type::Bytes),
                    param("value", Type::Int),
                    param("width", Type::Int),
                    default_param("offset", Type::UInt),
                ],
                Type::Optional(Box::new(Type::Bytes)),
                true,
                RuntimeOp::BytesWithBe,
            ),
        ),
        (
            "with_bytes",
            sig(
                vec![
                    param("data", Type::Bytes),
                    param("offset", Type::UInt),
                    param("patch", Type::Bytes),
                ],
                Type::Optional(Box::new(Type::Bytes)),
                true,
                RuntimeOp::BytesWithBytes,
            ),
        ),
        (
            "pack_signed",
            sig(
                vec![
                    param("value", Type::Int),
                    param("width", Type::Int),
                    param("endian", Type::Str),
                ],
                result(Type::Bytes),
                true,
                RuntimeOp::BytesPackSigned,
            ),
        ),
        (
            "mix_signed",
            sig(
                vec![
                    param("blocks", Type::List(Box::new(Type::Bytes))),
                    param("gain", Type::Float),
                    param("width", Type::Int),
                    param("endian", Type::Str),
                ],
                result(Type::Bytes),
                true,
                RuntimeOp::BytesMixSigned,
            ),
        ),
        (
            "unpack_signed",
            sig(
                vec![
                    param("data", Type::Bytes),
                    param("offset", Type::Int),
                    param("width", Type::Int),
                    param("endian", Type::Str),
                ],
                result(Type::Int),
                true,
                RuntimeOp::BytesUnpackSigned,
            ),
        ),
        (
            "read_signed",
            sig(
                vec![
                    param("data", Type::Bytes),
                    param("offset", Type::Int),
                    param("width", Type::Int),
                    param("endian", Type::Str),
                ],
                Type::Optional(Box::new(Type::Int)),
                true,
                RuntimeOp::BytesReadSigned,
            ),
        ),
        (
            "pack_float",
            sig(
                vec![
                    param("value", Type::Float),
                    param("format", Type::Str),
                    param("endian", Type::Str),
                ],
                result(Type::Bytes),
                true,
                RuntimeOp::BytesPackFloat,
            ),
        ),
        (
            "unpack_float",
            sig(
                vec![
                    param("data", Type::Bytes),
                    param("offset", Type::Int),
                    param("format", Type::Str),
                    param("endian", Type::Str),
                ],
                result(Type::Float),
                true,
                RuntimeOp::BytesUnpackFloat,
            ),
        ),
        ("resize", sig(vec![param("path", Type::Path), param("size", Type::Int), default_param("create", Type::Bool), default_param("exclusive", Type::Bool), default_param("regular", Type::Bool)], result(Type::Unit), false, RuntimeOp::BytesResize)),
        (
            "read_at",
            sig(
                vec![
                    param("path", Type::Path),
                    param("offset", Type::UInt),
                    param("length", Type::Int),
                    default_param("regular", Type::Bool),
                ],
                result(Type::Bytes),
                false,
                RuntimeOp::BytesReadAt,
            ),
        ),
        (
            "write_at",
            sig(
                vec![
                    param("path", Type::Path),
                    param("offset", Type::UInt),
                    param("data", Type::Bytes),
                    default_param("create", Type::Bool),
                    default_param("regular", Type::Bool),
                ],
                result(Type::Int),
                false,
                RuntimeOp::BytesWriteAt,
            ),
        ),
        (
            "zero_at",
            sig(
                vec![
                    param("path", Type::Path),
                    param("offset", Type::UInt),
                    param("length", Type::Int),
                    default_param("create", Type::Bool),
                    default_param("regular", Type::Bool),
                ],
                result(Type::Int),
                false,
                RuntimeOp::BytesZeroAt,
            ),
        ),
        (
            "copy",
            sig(
                vec![
                    param("source", Type::Path),
                    param("dest", Type::Path),
                    default_param("block_size", Type::Int),
                    default_param("count", Type::Int),
                    default_param("skip", Type::Int),
                    default_param("seek", Type::Int),
                    default_param("overwrite", Type::Bool),
                ],
                result(bytes_copy_type()),
                false,
                RuntimeOp::BytesCopy,
            ),
        ),
        (
            "copy_file",
            sig(
                vec![
                    param("source", Type::Path),
                    param("dest", Type::Path),
                    default_param("source_offset", Type::Int),
                    default_param("dest_offset", Type::Int),
                    default_param("length", Type::Int),
                    default_param("create", Type::Bool),
                    default_param("truncate", Type::Bool),
                ],
                result(bytes_copy_type()),
                false,
                RuntimeOp::BytesCopyFile,
            ),
        ),
    ])
}

fn cpu_module() -> ModuleSig {
    module_sig(vec![(
        "count",
        sig(Vec::new(), Type::Int, false, RuntimeOp::CpuCount),
    )])
}

fn dns_module() -> ModuleSig {
    module_sig(vec![
        (
            "lookup",
            sig(
                vec![
                    param("name", Type::Str),
                    default_param("record", Type::Str),
                    default_param("server", Type::Str),
                    default_param("timeout", Type::Duration),
                ],
                result(Type::List(Box::new(dns_lookup_type()))),
                false,
                RuntimeOp::DnsLookup,
            ),
        ),
        (
            "resolve_host",
            sig(
                vec![param("name", Type::Str), default_param("family", Type::Str)],
                result(Type::List(Box::new(dns_host_type()))),
                false,
                RuntimeOp::DnsResolveHost,
            ),
        ),
        (
            "reverse",
            sig(
                vec![param("addr", Type::Str)],
                result(Type::List(Box::new(Type::Str))),
                false,
                RuntimeOp::DnsReverse,
            ),
        ),
        (
            "nameservers",
            sig(
                Vec::new(),
                result(Type::List(Box::new(Type::Str))),
                false,
                RuntimeOp::DnsNameservers,
            ),
        ),
    ])
}

fn diff_module() -> ModuleSig {
    module_sig(vec![(
        "unified",
        sig(
            vec![
                param("original", Type::Path),
                param("modified", Type::Path),
                default_param("context", Type::Int),
            ],
            result(diff_result_type()),
            false,
            RuntimeOp::DiffUnified,
        ),
    )])
}

fn patch_module() -> ModuleSig {
    module_sig(vec![(
        "apply",
        sig(
            vec![
                param("root", Type::Path),
                param("text", Type::Str),
                default_param("strip_components", Type::Int),
                default_param("overwrite", Type::Bool),
            ],
            result(patch_result_type()),
            false,
            RuntimeOp::PatchApply,
        ),
    )])
}

fn map_module() -> ModuleSig {
    let map_unknown = || {
        Type::Map(
            Box::new(Type::BuiltinParameter(
                crate::types::BuiltinTypeParameter::Key,
            )),
            Box::new(Type::BuiltinParameter(
                crate::types::BuiltinTypeParameter::Value,
            )),
        )
    };
    module_sig(vec![(
        "empty",
        sig(Vec::new(), map_unknown(), true, RuntimeOp::MapEmpty),
    )])
}

fn set_module() -> ModuleSig {
    let element = || Type::BuiltinParameter(crate::types::BuiltinTypeParameter::Element);
    let set_type = || Type::Set(Box::new(element()));
    module_sig(vec![
        (
            "empty",
            sig(Vec::new(), set_type(), true, RuntimeOp::SetEmpty),
        ),
        (
            "from",
            sig(
                vec![param("items", Type::List(Box::new(element())))],
                set_type(),
                true,
                RuntimeOp::SetFrom,
            ),
        ),
    ])
}

fn mime_module() -> ModuleSig {
    module_sig(vec![
        (
            "lookup_ext",
            sig(
                vec![param("ext", Type::Str)],
                Type::Optional(Box::new(mime_info_type())),
                false,
                RuntimeOp::MimeLookupExt,
            ),
        ),
        (
            "lookup_path",
            sig(
                vec![param("path", Type::Path)],
                Type::Optional(Box::new(mime_info_type())),
                false,
                RuntimeOp::MimeLookupPath,
            ),
        ),
        (
            "parse",
            sig(
                vec![param("value", Type::Str)],
                result(mime_parse_type()),
                true,
                RuntimeOp::MimeParse,
            ),
        ),
    ])
}

fn regex_module() -> ModuleSig {
    module_sig(vec![
        ("captures_bytes", sig(vec![param("pattern", Type::Str), param("input", Type::Bytes), default_param("offset", Type::Int), default_param("extended", Type::Bool), default_param("ignore_case", Type::Bool)], result(Type::List(Box::new(Type::Optional(Box::new(Type::Record(btree_map(vec![("start", Type::Int), ("end", Type::Int)]))))))), true, RuntimeOp::RegexCapturesBytes)),
        ("captures_host_bytes", sig(vec![param("pattern", Type::Str), param("input", Type::Bytes), default_param("offset", Type::Int), default_param("extended", Type::Bool), default_param("ignore_case", Type::Bool)], result(Type::List(Box::new(Type::Optional(Box::new(Type::Record(btree_map(vec![("start", Type::Int), ("end", Type::Int)]))))))), true, RuntimeOp::RegexCapturesHostBytes)),
        ("find_bytes", sig(vec![param("pattern", Type::Str), param("input", Type::Bytes), default_param("extended", Type::Bool), default_param("ignore_case", Type::Bool)], result(Type::List(Box::new(Type::Record(btree_map(vec![("start", Type::Int), ("end", Type::Int)]))))), true, RuntimeOp::RegexFindBytes)),
        (
        "compile",
        sig(
            vec![param("pattern", Type::Str)],
            result(Type::Regex),
            true,
            RuntimeOp::RegexCompile,
        ),
    )])
}

fn compression_module() -> ModuleSig {
    module_sig(vec![
        ("transform", sig(vec![default_param("source", Type::Optional(Box::new(Type::Path))), default_param("destination", Type::Optional(Box::new(Type::Path))), default_param("format", Type::Str), default_param("decode", Type::Bool), default_param("level", Type::Int), default_param("test", Type::Bool), default_param("metadata", Type::Bool), default_param("overwrite", Type::Bool), default_param("pass_through", Type::Bool)], result(Type::Unit), false, RuntimeOp::CompressionTransform)),
        ("gzip_name", sig(vec![param("source", Type::Path)], result(Type::Optional(Box::new(Type::Path))), false, RuntimeOp::CompressionGzipName)),
        ("compress", sig(vec![param("data", Type::Bytes), param("format", Type::Enum(crate::enums::COMPRESSION_FORMAT)), default_param("level", Type::Int), default_param("prefix", Type::Bytes)], archive_result(Type::Bytes), true, RuntimeOp::CompressionCompress)),
        ("decompress", sig(vec![param("data", Type::Bytes), param("format", Type::Enum(crate::enums::COMPRESSION_FORMAT)), param("max_bytes", Type::UInt), default_param("prefix", Type::Bytes)], archive_result(Type::Bytes), true, RuntimeOp::CompressionDecompress)),
    ])
}

fn crypto_module() -> ModuleSig {
    module_sig(vec![
        (
            "ed25519_verify",
            sig(
                vec![
                    param("message", Type::Bytes),
                    param("public_key", Type::Bytes),
                    param("signature", Type::Bytes),
                ],
                result(Type::Bool),
                true,
                RuntimeOp::CryptoEd25519Verify,
            ),
        ),
        (
            "ed25519_public",
            sig(
                vec![param("secret", Type::Bytes)],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoEd25519Public,
            ),
        ),
        (
            "ed25519_sign",
            sig(
                vec![param("secret", Type::Bytes), param("message", Type::Bytes)],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoEd25519Sign,
            ),
        ),
        (
            "sae_p256_start",
            sig(
                vec![
                    param("password", Type::Bytes),
                    param("ssid", Type::Bytes),
                    param("local", Type::Bytes),
                    param("peer", Type::Bytes),
                    param("h2e", Type::Bool),
                ],
                result(Type::Record(btree_map(vec![("commit", Type::Bytes), ("state", Type::Bytes)]))),
                false,
                RuntimeOp::CryptoSaeP256Start,
            ),
        ),
        (
            "sae_p256_confirm",
            sig(
                vec![
                    param("state", Type::Bytes),
                    param("peer_commit", Type::Bytes),
                    param("counter", Type::Int),
                ],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoSaeP256Confirm,
            ),
        ),
        (
            "sae_p256_finish",
            sig(
                vec![
                    param("state", Type::Bytes),
                    param("peer_commit", Type::Bytes),
                    param("counter", Type::Int),
                    param("tag", Type::Bytes),
                ],
                result(Type::Record(btree_map(vec![("pmk", Type::Bytes), ("pmkid", Type::Bytes)]))),
                true,
                RuntimeOp::CryptoSaeP256Finish,
            ),
        ),
        (
            "aes128_cmac",
            sig(
                vec![
                    param("key", Type::Bytes),
                    param("message", Type::Bytes),
                ],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoAes128Cmac,
            ),
        ),
        (
            "constant_time_equal",
            sig(
                vec![param("a", Type::Bytes), param("b", Type::Bytes)],
                Type::Bool,
                true,
                RuntimeOp::CryptoConstantTimeEqual,
            ),
        ),
        (
            "hmac_sha1",
            sig(
                vec![
                    param("key", Type::Bytes),
                    param("message", Type::Bytes),
                ],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoHmacSha1,
            ),
        ),
        (
            "hmac_sha1_128_verify",
            sig(
                vec![
                    param("key", Type::Bytes),
                    param("message", Type::Bytes),
                    param("tag", Type::Bytes),
                ],
                result(Type::Bool),
                true,
                RuntimeOp::CryptoHmacSha1_128Verify,
            ),
        ),
        (
            "pbkdf2_hmac_sha1",
            sig(
                vec![
                    param("password", Type::Bytes),
                    param("salt", Type::Bytes),
                    param("iterations", Type::Int),
                    param("length", Type::Int),
                ],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoPbkdf2HmacSha1,
            ),
        ),
        (
            "aes128_key_unwrap",
            sig(
                vec![
                    param("key", Type::Bytes),
                    param("wrapped", Type::Bytes),
                ],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoAes128KeyUnwrap,
            ),
        ),
        (
            "hmac_sha256",
            sig(
                vec![param("key", Type::Bytes), param("message", Type::Bytes)],
                result(Type::Digest),
                true,
                RuntimeOp::CryptoHmacSha256,
            ),
        ),
        (
            "hmac_sha256_verify",
            sig(
                vec![param("key", Type::Bytes), param("message", Type::Bytes), param("tag", Type::Bytes)],
                result(Type::Bool),
                true,
                RuntimeOp::CryptoHmacSha256Verify,
            ),
        ),
        (
            "pbkdf2_hmac_sha256",
            sig(
                vec![
                    param("password", Type::Bytes),
                    param("salt", Type::Bytes),
                    param("iterations", Type::Int),
                    param("length", Type::Int),
                ],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoPbkdf2HmacSha256,
            ),
        ),
        (
            "p256_public",
            sig(
                vec![param("secret", Type::Bytes)],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoP256Public,
            ),
        ),
        (
            "p256_ecdsa_sign",
            sig(
                vec![param("secret", Type::Bytes), param("message", Type::Bytes)],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoP256EcdsaSign,
            ),
        ),
        (
            "p256_ecdsa_verify",
            sig(
                vec![
                    param("public_key", Type::Bytes),
                    param("message", Type::Bytes),
                    param("signature", Type::Bytes),
                ],
                result(Type::Bool),
                true,
                RuntimeOp::CryptoP256EcdsaVerify,
            ),
        ),
        (
            "p256_ecdh",
            sig(
                vec![param("secret", Type::Bytes), param("peer_public", Type::Bytes)],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoP256Ecdh,
            ),
        ),
        (
            "aes128_gcm_seal",
            sig(
                vec![
                    param("key", Type::Bytes),
                    param("nonce", Type::Bytes),
                    param("aad", Type::Bytes),
                    param("plaintext", Type::Bytes),
                ],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoAes128GcmSeal,
            ),
        ),
        (
            "aes128_gcm_open",
            sig(
                vec![
                    param("key", Type::Bytes),
                    param("nonce", Type::Bytes),
                    param("aad", Type::Bytes),
                    param("sealed", Type::Bytes),
                ],
                result(Type::Optional(Box::new(Type::Bytes))),
                true,
                RuntimeOp::CryptoAes128GcmOpen,
            ),
        ),
        (
            "x25519_public",
            sig(
                vec![param("secret", Type::Bytes)],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoX25519Public,
            ),
        ),
        (
            "x25519_shared",
            sig(
                vec![param("secret", Type::Bytes), param("peer_public", Type::Bytes)],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoX25519Shared,
            ),
        ),
        (
            "chacha20poly1305_seal",
            sig(
                vec![
                    param("key", Type::Bytes),
                    param("nonce", Type::Bytes),
                    param("aad", Type::Bytes),
                    param("plaintext", Type::Bytes),
                ],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoChaCha20Poly1305Seal,
            ),
        ),
        (
            "chacha20poly1305_open",
            sig(
                vec![
                    param("key", Type::Bytes),
                    param("nonce", Type::Bytes),
                    param("aad", Type::Bytes),
                    param("sealed", Type::Bytes),
                ],
                result(Type::Optional(Box::new(Type::Bytes))),
                true,
                RuntimeOp::CryptoChaCha20Poly1305Open,
            ),
        ),
        (
            "xchacha20poly1305_seal",
            sig(
                vec![
                    param("key", Type::Bytes),
                    param("nonce", Type::Bytes),
                    param("aad", Type::Bytes),
                    param("plaintext", Type::Bytes),
                ],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoXChaCha20Poly1305Seal,
            ),
        ),
        (
            "xchacha20poly1305_open",
            sig(
                vec![
                    param("key", Type::Bytes),
                    param("nonce", Type::Bytes),
                    param("aad", Type::Bytes),
                    param("sealed", Type::Bytes),
                ],
                result(Type::Optional(Box::new(Type::Bytes))),
                true,
                RuntimeOp::CryptoXChaCha20Poly1305Open,
            ),
        ),
        (
            "hkdf_sha256_extract",
            sig(
                vec![param("salt", Type::Bytes), param("ikm", Type::Bytes)],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoHkdfSha256Extract,
            ),
        ),
        (
            "hkdf_sha256_expand",
            sig(
                vec![param("prk", Type::Bytes), param("info", Type::Bytes), param("length", Type::Int)],
                result(Type::Bytes),
                true,
                RuntimeOp::CryptoHkdfSha256Expand,
            ),
        ),
        (
            "rsa_verify_pkcs1_sha256",
            sig(
                vec![
                    param("public_key", Type::Bytes),
                    param("message", Type::Bytes),
                    param("signature", Type::Bytes),
                ],
                result(Type::Bool),
                true,
                RuntimeOp::CryptoRsaVerifyPkcs1Sha256,
            ),
        ),
    ])
}

fn shlex_module() -> ModuleSig {
    module_sig(vec![
        (
            "quote",
            sig(
                vec![param("value", Type::Str)],
                Type::Str,
                true,
                RuntimeOp::ShlexQuote,
            ),
        ),
        (
            "join",
            sig(
                vec![param("argv", Type::List(Box::new(Type::Str)))],
                Type::Str,
                true,
                RuntimeOp::ShlexJoin,
            ),
        ),
        (
            "split",
            sig(
                vec![param("text", Type::Str)],
                result(Type::List(Box::new(Type::Str))),
                true,
                RuntimeOp::ShlexSplit,
            ),
        ),
    ])
}

fn module_module() -> ModuleSig {
    module_sig(vec![(
        "load",
        sig(
            vec![param("path", Type::Path)],
            result(Type::Module(BTreeMap::new())),
            false,
            RuntimeOp::ModuleLoad,
        ),
    ), (
        "path",
        sig(Vec::new(), Type::Optional(Box::new(Type::Path)), true, RuntimeOp::ModulePath),
    )])
}

fn net_module() -> ModuleSig {
    module_sig(vec![
        (
            "listen",
            sig(
                vec![param("host", Type::Str), param("port", Type::Int)],
                net_result(Type::TcpListener),
                false,
                RuntimeOp::NetListen,
            ),
        ),
        (
            "connect",
            sig(
                vec![
                    param("host", Type::Str),
                    param("port", Type::Int),
                    default_param("timeout", Type::Duration),
                ],
                net_result(Type::TcpConnection),
                false,
                RuntimeOp::NetConnect,
            ),
        ),
        (
            "wait_ready",
            sig(
                vec![
                    param("readable", Type::List(Box::new(Type::TcpConnection))),
                    default_param("writable", Type::List(Box::new(Type::TcpConnection))),
                    default_param("listeners", Type::List(Box::new(Type::TcpListener))),
                    default_param("timeout", Type::Duration),
                    default_param("http2", Type::List(Box::new(Type::Http2Connection))),
                ],
                net_result(crate::records::net_ready_type()),
                false,
                RuntimeOp::NetWaitReady,
            ),
        ),
        (
            "wait_any",
            sig(
                vec![
                    param("udp", Type::List(Box::new(Type::UdpSocket))),
                    default_param("udp_writable", Type::List(Box::new(Type::UdpSocket))),
                    default_param("tls_readable", Type::List(Box::new(Type::TcpConnection))),
                    default_param("tls_writable", Type::List(Box::new(Type::TcpConnection))),
                    default_param("listeners", Type::List(Box::new(Type::TcpListener))),
                    default_param("files", Type::List(Box::new(Type::FsFile))),
                    default_param("timeout", Type::Duration),
                ],
                net_result(crate::records::net_wait_any_type()),
                false,
                RuntimeOp::NetWaitAny,
            ),
        ),
        (
            "udp_bind",
            sig(
                vec![
                    param("host", Type::Str),
                    param("port", Type::Int),
                    default_param("interface", Type::Str),
                    default_param("broadcast", Type::Bool),
                ],
                net_result(Type::UdpSocket),
                false,
                RuntimeOp::NetUdpBind,
            ),
        ),
        (
            "validate_root_bundle",
            sig(
                vec![param("pem", Type::Bytes)],
                result(Type::Unit),
                true,
                RuntimeOp::NetValidateRootBundle,
            ),
        ),
        (
            "parse_request_head",
            sig(
                vec![param("bytes", Type::Bytes)],
                net_result(Type::Optional(Box::new(crate::records::net_request_head_type()))),
                true,
                RuntimeOp::NetParseRequestHead,
            ),
        ),
        (
            "parse_url",
            sig(
                vec![param("text", Type::Str), default_param("base", Type::Optional(Box::new(Type::Str)))],
                net_result(crate::records::net_url_type()),
                true,
                RuntimeOp::NetParseUrl,
            ),
        ),
        (
            "request",
            sig(
                vec![param("request", Type::Record(BTreeMap::new()))],
                result(net_response_type(true)),
                false,
                RuntimeOp::NetRequest,
            ),
        ),
        (
            "start",
            sig(
                vec![param("request", Type::Record(BTreeMap::new()))],
                result(Type::NetJob),
                false,
                RuntimeOp::NetStart,
            ),
        ),
        (
            "open",
            sig(
                vec![param("request", Type::Record(BTreeMap::new()))],
                net_result(Type::HttpStream),
                false,
                RuntimeOp::NetOpen,
            ),
        ),
        (
            "request_many",
            sig(
                vec![param("batch", Type::Record(BTreeMap::new()))],
                result(Type::List(Box::new(result(net_response_type(true))))),
                false,
                RuntimeOp::NetRequestMany,
            ),
        ),
        (
            "download",
            sig(
                vec![param("request", Type::Record(BTreeMap::new()))],
                result(net_response_type(false)),
                false,
                RuntimeOp::NetDownload,
            ),
        ),
        (
            "download_at",
            sig(
                vec![param("root", fs_root_type()), param("dest", Type::RelPath), param("request", Type::Record(BTreeMap::new()))],
                result(net_response_type(false)),
                false,
                RuntimeOp::NetDownloadAt,
            ),
        ),
        (
            "download_many",
            sig(
                vec![param("batch", Type::Record(BTreeMap::new()))],
                result(Type::List(Box::new(result(net_response_type(false))))),
                false,
                RuntimeOp::NetDownloadMany,
            ),
        ),
        (
            "upload",
            sig(
                vec![param("request", Type::Record(BTreeMap::new()))],
                result(net_response_type(false)),
                false,
                RuntimeOp::NetUpload,
            ),
        ),
        (
            "pool",
            sig(
                vec![
                    default_param("name", Type::Str),
                    default_param("max_idle_per_host", Type::Int),
                    default_param("idle_timeout", Type::Duration),
                ],
                result(net_pool_type()),
                false,
                RuntimeOp::NetPool,
            ),
        ),
        (
            "close_pool",
            sig(
                vec![default_param("name", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::NetClosePool,
            ),
        ),
        (
            "close_all_pools",
            sig(
                Vec::new(),
                result(Type::Unit),
                false,
                RuntimeOp::NetCloseAllPools,
            ),
        ),
    ])
}

pub(in crate::signature) fn sqlite_result(ok: Type) -> Type {
    Type::Result(Box::new(ok), Box::new(Type::ErrorFamily("SqliteError")))
}

pub(in crate::signature) fn sqlite_cell(input: bool) -> Type {
    let mut members = vec![Type::Int, Type::Float, Type::Str, Type::Bytes];
    if input { members.push(Type::Bool); }
    Type::Optional(Box::new(Type::Union(members)))
}

pub(in crate::signature) fn sqlite_table() -> Type {
    Type::Record(BTreeMap::from([
        ("columns".to_owned(), Type::List(Box::new(Type::Str))),
        ("rows".to_owned(), Type::List(Box::new(Type::List(Box::new(sqlite_cell(false)))))),
    ]))
}

fn sqlite_steps() -> Type {
    Type::List(Box::new(Type::List(Box::new(Type::Str))))
}

fn sqlite_module() -> ModuleSig {
    module_sig(vec![
        ("open", sig(vec![
            param("path", Type::Path),
            default_param("mode", Type::Enum(crate::enums::SQLITE_OPEN_MODE)),
            default_param("busy_timeout", Type::Duration),
        ], sqlite_result(Type::SqliteDb), false, RuntimeOp::SqliteOpen)),
        ("memory", sig(vec![
            default_param("busy_timeout", Type::Duration),
        ], sqlite_result(Type::SqliteDb), false, RuntimeOp::SqliteMemory)),
        ("rows", script_sig(vec![
            param("db", Type::SqliteDb),
            param("sql", Type::Str),
            default_param("params", Type::List(Box::new(sqlite_cell(true)))),
        ], sqlite_result(Type::List(Box::new(Type::Map(Box::new(Type::Str), Box::new(Type::Any))))), false, RuntimeOp::SqliteRows, "sqlite", "rows")),
        ("migrate", script_sig(vec![
            param("db", Type::SqliteDb),
            param("steps", sqlite_steps()),
        ], sqlite_result(Type::Unit), false, RuntimeOp::SqliteMigrate, "sqlite", "migrate")),
        ("check", script_sig(vec![
            param("steps", sqlite_steps()),
            param("statements", Type::List(Box::new(Type::Record(BTreeMap::from([
                ("sql".to_owned(), Type::Str),
                ("params".to_owned(), Type::Int),
            ]))))),
        ], sqlite_result(Type::List(Box::new(Type::Str))), false, RuntimeOp::SqliteCheck, "sqlite", "check")),
    ])
}

fn ssh_result(ok: Type) -> Type {
    Type::Result(Box::new(ok), Box::new(Type::ErrorFamily("SshError")))
}

fn ssh_info_type() -> Type {
    Type::Record(BTreeMap::from([
        ("host".to_owned(), Type::Str),
        ("port".to_owned(), Type::Int),
        ("user".to_owned(), Type::Str),
        ("usable".to_owned(), Type::Bool),
        ("host_key".to_owned(), Type::Str),
        ("kex".to_owned(), Type::Str),
        ("host_key_algorithm".to_owned(), Type::Str),
        ("cipher_client_to_server".to_owned(), Type::Str),
        ("cipher_server_to_client".to_owned(), Type::Str),
    ]))
}

fn ssh_result_type() -> Type {
    Type::Record(BTreeMap::from([
        ("exit_code".to_owned(), Type::Int),
        ("signal".to_owned(), Type::Str),
        ("missing".to_owned(), Type::Bool),
        ("stdout".to_owned(), Type::Bytes),
        ("stderr".to_owned(), Type::Bytes),
    ]))
}

fn ssh_module() -> ModuleSig {
    module_sig(vec![
        (
            "connect",
            sig(
                vec![param("options", Type::Record(BTreeMap::new()))],
                ssh_result(Type::SshSession),
                false,
                RuntimeOp::SshConnect,
            ),
        ),
        (
            "connect_all",
            sig(
                vec![param("options", Type::Record(BTreeMap::new()))],
                ssh_result(Type::List(Box::new(ssh_result(Type::SshSession)))),
                false,
                RuntimeOp::SshConnectAll,
            ),
        ),
        (
            "exec",
            sig(
                vec![
                    param("session", Type::SshSession),
                    param("command", Type::Str),
                    param("options", Type::Record(BTreeMap::new())),
                ],
                ssh_result(ssh_result_type()),
                false,
                RuntimeOp::SshExec,
            ),
        ),
        (
            "info",
            sig(
                vec![param("session", Type::SshSession)],
                ssh_result(ssh_info_type()),
                false,
                RuntimeOp::SshInfo,
            ),
        ),
        (
            "certainty",
            sig(
                vec![param("error", Type::ErrorFamily("SshError"))],
                Type::Enum(crate::enums::SSH_CERTAINTY),
                true,
                RuntimeOp::SshCertainty,
            ),
        ),
        (
            "close",
            sig(
                vec![param("session", Type::SshSession)],
                ssh_result(Type::Unit),
                false,
                RuntimeOp::SshClose,
            ),
        ),
    ])
}

fn random_module() -> ModuleSig {
    module_sig(vec![
        ("bytes", sig(vec![param("count", Type::Int)], result(Type::Bytes), false, RuntimeOp::RandomBytes)),
        ("secure_bytes", sig(vec![param("count", Type::Int)], result(Type::Bytes), false, RuntimeOp::RandomSecureBytes)),
    ])
}

fn env_module() -> ModuleSig {
    module_sig(vec![
        (
            "get",
            sig(
                vec![param("name", Type::Str)],
                result(Type::Str),
                false,
                RuntimeOp::EnvGet,
            ),
        ),
        (
            "get_or",
            sig(
                vec![
                    param("name", Type::Str),
                    default_param("fallback", Type::Str),
                ],
                result(Type::Str),
                false,
                RuntimeOp::EnvGetOr,
            ),
        ),
        (
            "bool",
            sig(
                vec![
                    param("name", Type::Str),
                    default_param("fallback", Type::Bool),
                ],
                result(Type::Bool),
                false,
                RuntimeOp::EnvBool,
            ),
        ),
        (
            "path",
            sig(
                vec![
                    param("name", Type::Str),
                    default_param("fallback", Type::Path),
                ],
                result(Type::Path),
                false,
                RuntimeOp::EnvPath,
            ),
        ),
        (
            "int",
            sig(
                vec![
                    param("name", Type::Str),
                    default_param("fallback", Type::Int),
                ],
                result(Type::Int),
                false,
                RuntimeOp::EnvInt,
            ),
        ),
        (
            "list",
            sig(
                Vec::new(),
                result(Type::List(Box::new(env_entry_type()))),
                false,
                RuntimeOp::EnvList,
            ),
        ),
        (
            "entries",
            sig(
                Vec::new(),
                result(Type::List(Box::new(env_raw_entry_type()))),
                false,
                RuntimeOp::EnvEntries,
            ),
        ),
        (
            "path_list",
            sig(
                vec![param("name", Type::Str)],
                result(Type::List(Box::new(Type::Path))),
                false,
                RuntimeOp::EnvPathList,
            ),
        ),
        (
            "path_entries",
            sig(
                vec![param("name", Type::Str)],
                result(Type::List(Box::new(env_path_entry_type()))),
                false,
                RuntimeOp::EnvPathEntries,
            ),
        ),
    ])
}

fn fs_found_type() -> Type {
    Type::Record(BTreeMap::from([
        ("error".to_owned(), Type::Optional(Box::new(Type::Str))),
        ("kind".to_owned(), Type::Str),
        ("path".to_owned(), Type::Path),
    ]))
}

fn fs_removed_type() -> Type {
    Type::Record(BTreeMap::from([
        ("failed".to_owned(), Type::Int),
        ("failure".to_owned(), Type::Optional(Box::new(Type::Str))),
        ("removed".to_owned(), Type::Int),
        ("skipped".to_owned(), Type::Int),
        ("tree".to_owned(), Type::FsTree),
    ]))
}

fn fs_module() -> ModuleSig {
    module_sig(vec![
        (
            "watch",
            sig(
                vec![
                    param("trees", Type::List(Box::new(Type::Path))),
                    param("files", Type::List(Box::new(Type::Path))),
                    param("timeout", Type::Duration),
                ],
                result(Type::Stream(Box::new(Type::Bool))),
                false,
                RuntimeOp::FsWatch,
            ),
        ),
        (
            "walk",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("gitignore", Type::Bool),
                    default_param("stat", Type::Bool),
                    default_param("hidden", Type::Bool),
                    default_param("ignore_names", Type::List(Box::new(Type::Str))),
                ],
                result(fs_entry_stream()),
                false,
                RuntimeOp::FsWalk,
            ),
        ),
        (
            "files",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("gitignore", Type::Bool),
                    default_param("stat", Type::Bool),
                    default_param("exts", Type::List(Box::new(Type::Str))),
                    default_param("hidden", Type::Bool),
                ],
                result(fs_entry_stream()),
                false,
                RuntimeOp::FsFiles,
            ),
        ),
        (
            "dirs",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("gitignore", Type::Bool),
                    default_param("stat", Type::Bool),
                    default_param("hidden", Type::Bool),
                ],
                result(fs_entry_stream()),
                false,
                RuntimeOp::FsDirs,
            ),
        ),
        (
            "children",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("stat", Type::Bool),
                    default_param("ordered", Type::Bool),
                ],
                result(fs_entry_stream()),
                false,
                RuntimeOp::FsChildren,
            ),
        ),
        (
            "scan",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("exclude", Type::List(Box::new(Type::Path))),
                ],
                result(Type::FsTree),
                false,
                RuntimeOp::FsScan,
            ),
        ),
        (
            "remove_scanned",
            sig(
                vec![param("tree", Type::FsTree), param("nodes", Type::List(Box::new(Type::Int)))],
                result(fs_removed_type()),
                false,
                RuntimeOp::FsRemoveScanned,
            ),
        ),
        (
            "discover",
            sig(
                vec![
                    param("path", Type::Path),
                    param("names", Type::List(Box::new(Type::Str))),
                    default_param("skip", Type::List(Box::new(Type::Str))),
                    default_param("keep", Type::List(Box::new(Type::Str))),
                    default_param("one_file_system", Type::Bool),
                    default_param("ignore_files", Type::Bool),
                    default_param("gitignore", Type::Bool),
                    default_param("hidden", Type::Bool),
                    default_param("exclude_dirs", Type::List(Box::new(Type::Str))),
                    default_param("pattern", Type::Str),
                ],
                result(Type::List(Box::new(fs_found_type()))),
                false,
                RuntimeOp::FsDiscover,
            ),
        ),
        (
            "tree_is_stale",
            sig(
                vec![
                    param("path", Type::Path),
                    param("before_ns", Type::Int),
                    param("uid", Type::Int),
                    default_param("without", Type::List(Box::new(Type::Str))),
                ],
                result(Type::Bool),
                false,
                RuntimeOp::FsTreeIsStale,
            ),
        ),
        (
            "filesystem_stats",
            sig(
                vec![param("path", Type::Path)],
                result(fs_filesystem_stats_type()),
                false,
                RuntimeOp::FsFilesystemStats,
            ),
        ),
        (
            "mounts",
            sig(
                Vec::new(),
                result(Type::Stream(Box::new(fs_mount_type()))),
                false,
                RuntimeOp::FsMounts,
            ),
        ),
        (
            "mount_for",
            sig(
                vec![param("path", Type::Path)],
                result(fs_mount_type()),
                false,
                RuntimeOp::FsMountFor,
            ),
        ),
        (
            "cwd",
            sig(Vec::new(), result(Type::Path), false, RuntimeOp::FsCwd),
        ),
        (
            "executable",
            sig(
                vec![param("mode", Type::Int)],
                Type::Bool,
                true,
                RuntimeOp::FsExecutable,
            ),
        ),
        (
            "world_writable",
            sig(
                vec![param("mode", Type::Int)],
                Type::Bool,
                true,
                RuntimeOp::FsWorldWritable,
            ),
        ),
        (
            "sticky",
            sig(
                vec![param("mode", Type::Int)],
                Type::Bool,
                true,
                RuntimeOp::FsSticky,
            ),
        ),
        (
            "setuid",
            sig(
                vec![param("mode", Type::Int)],
                Type::Bool,
                true,
                RuntimeOp::FsSetuid,
            ),
        ),
        (
            "setgid",
            sig(
                vec![param("mode", Type::Int)],
                Type::Bool,
                true,
                RuntimeOp::FsSetgid,
            ),
        ),
        (
            "owner_executable",
            sig(
                vec![param("mode", Type::Int)],
                Type::Bool,
                true,
                RuntimeOp::FsOwnerExecutable,
            ),
        ),
        (
            "group_executable",
            sig(
                vec![param("mode", Type::Int)],
                Type::Bool,
                true,
                RuntimeOp::FsGroupExecutable,
            ),
        ),
        (
            "other_executable",
            sig(
                vec![param("mode", Type::Int)],
                Type::Bool,
                true,
                RuntimeOp::FsOtherExecutable,
            ),
        ),
        (
            "open_root",
            sig(
                vec![param("path", Type::Path)],
                result(fs_root_type()),
                false,
                RuntimeOp::FsOpenRoot,
            ),
        ),
        (
            "root_install_file",
            sig(
                vec![
                    param("source_root", fs_root_type()),
                    param("source", Type::RelPath),
                    param("dest_root", fs_root_type()),
                    param("dest", Type::RelPath),
                    param("mode", Type::Int),
                    default_param("parents", Type::Bool),
                    default_param("overwrite", Type::Bool),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::FsRootInstallFile,
            ),
        ),
        (
            "root_install_file_sha256",
            sig(
                vec![
                    param("source_root", fs_root_type()),
                    param("source", Type::RelPath),
                    param("dest_root", fs_root_type()),
                    param("dest", Type::RelPath),
                    param("mode", Type::Int),
                    default_param("parents", Type::Bool),
                    default_param("overwrite", Type::Bool),
                ],
                result(Type::Digest),
                false,
                RuntimeOp::FsRootInstallFileSha256,
            ),
        ),
        (
            "copy_tree",
            sig(
                vec![
                    param("source", Type::Path),
                    param("dest", Type::Path),
                    default_param("parents", Type::Bool),
                    default_param("overwrite", Type::Bool),
                    default_param("follow_symlinks", Type::Bool),
                ],
                result(fs_copy_tree_result_type()),
                false,
                RuntimeOp::FsCopyTree,
            ),
        ),
        (
            "remove_manifest",
            sig(
                vec![
                    param("root", Type::Path),
                    param("manifest", Type::List(Box::new(Type::Path))),
                    default_param("missing_ok", Type::Bool),
                    default_param("prune_dirs", Type::Bool),
                ],
                result(fs_remove_manifest_result_type()),
                false,
                RuntimeOp::FsRemoveManifest,
            ),
        ),
        (
            "install",
            sig(
                vec![
                    param("source", Type::Path),
                    param("dest", Type::Path),
                    param("mode", Type::Int),
                    default_param("parents", Type::Bool),
                    default_param("overwrite", Type::Bool),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::FsInstall,
            ),
        ),
        (
            "install_as",
            sig(
                vec![
                    param("source", Type::Path),
                    param("dest", Type::Path),
                    param("mode", Type::Int),
                    param("owner", user_record_type()),
                    param("group", group_record_type()),
                    default_param("parents", Type::Bool),
                    default_param("overwrite", Type::Bool),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::FsInstallAs,
            ),
        ),
        (
            "chown",
            sig(
                vec![
                    param("path", Type::Path),
                    param("owner", user_record_type()),
                    default_param("follow_symlinks", Type::Bool),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::FsChown,
            ),
        ),
        (
            "chgrp",
            sig(
                vec![
                    param("path", Type::Path),
                    param("group", group_record_type()),
                    default_param("follow_symlinks", Type::Bool),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::FsChgrp,
            ),
        ),
        (
            "mkfifo",
            sig(
                vec![param("path", Type::Path), param("mode", Type::Int)],
                result(Type::Unit),
                false,
                RuntimeOp::FsMkfifo,
            ),
        ),
        (
            "stat",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("follow_symlinks", Type::Bool),
                ],
                result(crate::records::fs_stat_type()),
                false,
                RuntimeOp::FsStat,
            ),
        ),
        (
            "set_owner",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("uid", Type::Optional(Box::new(Type::Int))),
                    default_param("gid", Type::Optional(Box::new(Type::Int))),
                    default_param("follow_symlinks", Type::Bool),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::FsSetOwner,
            ),
        ),
        (
            "set_times",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("atime_ns", Type::Optional(Box::new(Type::Int))),
                    default_param("mtime_ns", Type::Optional(Box::new(Type::Int))),
                    default_param("atime_now", Type::Bool),
                    default_param("mtime_now", Type::Bool),
                    default_param("follow_symlinks", Type::Bool),
                    default_param("atime_sec", Type::Optional(Box::new(Type::Int))),
                    default_param("atime_nsec", Type::Optional(Box::new(Type::Int))),
                    default_param("mtime_sec", Type::Optional(Box::new(Type::Int))),
                    default_param("mtime_nsec", Type::Optional(Box::new(Type::Int))),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::FsSetTimes,
            ),
        ),
        (
            "mknod",
            sig(
                vec![
                    param("path", Type::Path),
                    param("kind", Type::Str),
                    param("mode", Type::Int),
                    default_param("major", Type::Int),
                    default_param("minor", Type::Int),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::FsMknod,
            ),
        ),
        (
            "makedev",
            sig(
                vec![param("major", Type::Int), param("minor", Type::Int)],
                Type::Int,
                true,
                RuntimeOp::FsMakedev,
            ),
        ),
        (
            "dev_major",
            sig(
                vec![param("dev", Type::Int)],
                Type::Int,
                true,
                RuntimeOp::FsDevMajor,
            ),
        ),
        (
            "dev_minor",
            sig(
                vec![param("dev", Type::Int)],
                Type::Int,
                true,
                RuntimeOp::FsDevMinor,
            ),
        ),
        (
            "link",
            sig(
                vec![
                    param("source", Type::Path),
                    param("dest", Type::Path),
                    default_param("follow_symlinks", Type::Bool),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::FsLink,
            ),
        ),
        (
            "umask",
            sig(Vec::new(), result(Type::Int), false, RuntimeOp::FsUmask),
        ),
        (
            "statvfs",
            sig(
                vec![param("path", Type::Path)],
                result(crate::records::fs_statvfs_type()),
                false,
                RuntimeOp::FsStatvfs,
            ),
        ),
        (
            "xattr_list",
            sig(
                vec![param("path", Type::Path), default_param("follow_symlinks", Type::Bool)],
                result(Type::List(Box::new(Type::Str))),
                false,
                RuntimeOp::FsXattrList,
            ),
        ),
        (
            "xattr_get",
            sig(
                vec![param("path", Type::Path), param("name", Type::Str), default_param("follow_symlinks", Type::Bool)],
                result(Type::Bytes),
                false,
                RuntimeOp::FsXattrGet,
            ),
        ),
        (
            "xattr_set",
            sig(
                vec![param("path", Type::Path), param("name", Type::Str), param("value", Type::Bytes), default_param("mode", Type::Str), default_param("follow_symlinks", Type::Bool)],
                result(Type::Unit),
                false,
                RuntimeOp::FsXattrSet,
            ),
        ),
        (
            "xattr_remove",
            sig(
                vec![param("path", Type::Path), param("name", Type::Str), default_param("follow_symlinks", Type::Bool)],
                result(Type::Unit),
                false,
                RuntimeOp::FsXattrRemove,
            ),
        ),
        (
            "sync_path",
            sig(
                vec![param("path", Type::Path), default_param("mode", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::FsSyncPath,
            ),
        ),
        (
            "rename_exchange",
            sig(
                vec![param("source", Type::Path), param("dest", Type::Path)],
                result(Type::Unit),
                false,
                RuntimeOp::FsRenameExchange,
            ),
        ),
        (
            "access",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("read", Type::Bool),
                    default_param("write", Type::Bool),
                    default_param("execute", Type::Bool),
                    default_param("follow_symlinks", Type::Bool),
                ],
                result(Type::Bool),
                false,
                RuntimeOp::FsAccess,
            ),
        ),
        (
            "path_limits",
            sig(
                vec![param("path", Type::Path)],
                result(Type::Record(btree_map(vec![("name_max", Type::Int), ("path_max", Type::Int)]))),
                false,
                RuntimeOp::FsPathLimits,
            ),
        ),
        (
            "rename_noreplace",
            sig(
                vec![param("source", Type::Path), param("dest", Type::Path)],
                result(Type::Unit),
                false,
                RuntimeOp::FsRenameNoreplace,
            ),
        ),
        (
            "data_ranges",
            sig(
                vec![param("path", Type::Path)],
                result(Type::List(Box::new(crate::records::fs_data_range_type()))),
                false,
                RuntimeOp::FsDataRanges,
            ),
        ),
        (
            "copy_file",
            sig(
                vec![
                    param("source", Type::Path),
                    param("dest", Type::Path),
                    default_param("sparse", Type::Str),
                    default_param("reflink", Type::Str),
                    default_param("overwrite", Type::Bool),
                    default_param("mode", Type::Optional(Box::new(Type::Int))),
                    default_param("force", Type::Bool),
                ],
                result(crate::records::fs_copy_file_result_type()),
                false,
                RuntimeOp::FsCopyFile,
            ),
        ),
        (
            "fsync",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("durability", Type::Enum(crate::enums::FS_DURABILITY)),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::FsFsync,
            ),
        ),
        (
            "gitroot",
            sig(Vec::new(), result(Type::Path), false, RuntimeOp::FsGitroot),
        ),
        (
            "temp_sibling",
            sig(
                vec![param("path", Type::Path)],
                result(Type::Path),
                false,
                RuntimeOp::FsTempSibling,
            ),
        ),
        (
            "sync",
            sig(Vec::new(), result(Type::Unit), false, RuntimeOp::FsSync),
        ),
        (
            "symlink",
            sig(
                vec![param("target", Type::Path), param("path", Type::Path)],
                result(Type::Unit),
                false,
                RuntimeOp::FsSymlink,
            ),
        ),
        (
            "lock",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("shared", Type::Bool),
                    default_param("nonblocking", Type::Bool),
                    default_param("mode", Type::Int),
                ],
                result(fs_lock_type()),
                false,
                RuntimeOp::FsLock,
            ),
        ),
        (
            "open_file",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("writable", Type::Bool),
                    default_param("create", Type::Bool),
                    default_param("exclusive", Type::Bool),
                ],
                result(fs_file_type()),
                false,
                RuntimeOp::FsOpenFile,
            ),
        ),
        (
            "map_shared",
            sig(
                vec![param("file", fs_file_type()), param("length", Type::UInt)],
                result(fs_shared_map_type()),
                false,
                RuntimeOp::FsMapShared,
            ),
        ),
        (
            "set_range",
            sig(
                vec![
                    param("file", fs_file_type()),
                    param("offset", Type::UInt),
                    param("length", Type::UInt),
                    param("mode", Type::Enum(crate::enums::FS_RANGE_MODE)),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::FsSetRange,
            ),
        ),
        (
            "range_blocked",
            sig(
                vec![
                    param("file", fs_file_type()),
                    param("offset", Type::UInt),
                    param("length", Type::UInt),
                    param("mode", Type::Enum(crate::enums::FS_RANGE_MODE)),
                ],
                result(Type::Bool),
                false,
                RuntimeOp::FsRangeBlocked,
            ),
        ),
        (
            "rewrite_locked",
            sig(
                vec![param("lock", fs_lock_type()), param("data", Type::Bytes)],
                result(Type::Unit),
                false,
                RuntimeOp::FsRewriteLocked,
            ),
        ),
        (
            "lock_identity",
            sig(
                vec![param("lock", fs_lock_type())],
                result(Type::Record(btree_map(vec![
                    ("dev".to_string(), Type::Int),
                    ("ino".to_string(), Type::Int),
                ]))),
                false,
                RuntimeOp::FsLockIdentity,
            ),
        ),
        (
            "unlock",
            sig(
                vec![param("lock", fs_lock_type())],
                result(Type::Unit),
                false,
                RuntimeOp::FsUnlock,
            ),
        ),
        (
            "tempfile",
            sig(
                Vec::new(),
                result(Type::Record(btree_map(vec![
                    ("root".to_string(), fs_root_type()),
                    ("path".to_string(), Type::Path),
                ]))),
                false,
                RuntimeOp::FsTempFile,
            ),
        ),
        (
            "tempdir",
            sig(
                Vec::new(),
                result(fs_root_type()),
                false,
                RuntimeOp::FsTempDir,
            ),
        ),
        (
            "tempdir_in",
            sig(
                vec![param("directory", Type::Path)],
                result(fs_root_type()),
                false,
                RuntimeOp::FsTempDirIn,
            ),
        ),
        (
            "project_root",
            sig(
                vec![
                    param("kind", Type::Str),
                    param("qualifier", Type::Str),
                    param("organization", Type::Str),
                    param("application", Type::Str),
                ],
                result(fs_root_type()),
                false,
                RuntimeOp::FsProjectRoot,
            ),
        ),
        (
            "user_root",
            sig(
                vec![param("kind", Type::Str)],
                result(fs_root_type()),
                false,
                RuntimeOp::FsUserRoot,
            ),
        ),
    ])
}

fn group_module() -> ModuleSig {
    module_sig(vec![
        (
            "current",
            sig(
                Vec::new(),
                result(group_record_type()),
                false,
                RuntimeOp::GroupCurrent,
            ),
        ),
        (
            "lookup",
            sig(
                vec![param("name", Type::Str)],
                result(group_record_type()),
                false,
                RuntimeOp::GroupLookup,
            ),
        ),
        (
            "by_gid",
            sig(
                vec![param("gid", Type::Int)],
                result(group_record_type()),
                false,
                RuntimeOp::GroupByGid,
            ),
        ),
        (
            "add",
            sig(
                vec![param("name", Type::Str), default_param("gid", Type::Int)],
                result(group_record_type()),
                false,
                RuntimeOp::GroupAdd,
            ),
        ),
        (
            "remove",
            sig(
                vec![param("name", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::GroupRemove,
            ),
        ),
    ])
}

fn hash_module() -> ModuleSig {
    let checksum_type = Type::Record(btree_map(vec![
        ("checksum", Type::Int), ("size", Type::Int),
    ]));
    module_sig(vec![
        (
            "digest_file",
            sig(vec![param("path", Type::Path), param("algorithm", Type::Str), default_param("length", Type::Int)],
                result(Type::Digest), false, RuntimeOp::HashDigestFile),
        ),
        (
            "digest_stdin",
            sig(vec![param("algorithm", Type::Str), default_param("length", Type::Int)],
                result(Type::Digest), false, RuntimeOp::HashDigestStdin),
        ),
        (
            "digest_stream",
            sig(vec![param("chunks", Type::Stream(Box::new(Type::Bytes))), param("algorithm", Type::Str), default_param("length", Type::Int)],
                result(Type::Digest), false, RuntimeOp::HashDigestStream),
        ),
        (
            "checksum",
            sig(vec![param("path", Type::Path), param("algorithm", Type::Str)],
                result(checksum_type.clone()), false, RuntimeOp::HashChecksum),
        ),
        (
            "checksum_stdin",
            sig(vec![param("algorithm", Type::Str)],
                result(checksum_type), false, RuntimeOp::HashChecksumStdin),
        ),
        (
            "md5",
            sig(
                vec![param("data", Type::Bytes)],
                Type::Digest,
                true,
                RuntimeOp::HashMd5,
            ),
        ),
        (
            "md5",
            sig(
                vec![param("path", Type::Path)],
                result(Type::Digest),
                false,
                RuntimeOp::HashMd5,
            ),
        ),
        (
            "sha1",
            sig(
                vec![param("data", Type::Bytes)],
                Type::Digest,
                true,
                RuntimeOp::HashSha1,
            ),
        ),
        (
            "sha1",
            sig(
                vec![param("path", Type::Path)],
                result(Type::Digest),
                false,
                RuntimeOp::HashSha1,
            ),
        ),
        (
            "sha256",
            sig(
                vec![param("data", Type::Bytes)],
                Type::Digest,
                true,
                RuntimeOp::HashSha256,
            ),
        ),
        (
            "sha256",
            sig(
                vec![param("path", Type::Path)],
                result(Type::Digest),
                false,
                RuntimeOp::HashSha256,
            ),
        ),
        (
            "sha512",
            sig(
                vec![param("data", Type::Bytes)],
                Type::Digest,
                true,
                RuntimeOp::HashSha512,
            ),
        ),
        (
            "sha512",
            sig(
                vec![param("path", Type::Path)],
                result(Type::Digest),
                false,
                RuntimeOp::HashSha512,
            ),
        ),
        (
            "crc32",
            sig(
                vec![param("data", Type::Bytes)],
                Type::Int,
                true,
                RuntimeOp::HashCrc32,
            ),
        ),
        (
            "crc32c",
            sig(
                vec![param("data", Type::Bytes)],
                Type::Int,
                true,
                RuntimeOp::HashCrc32c,
            ),
        ),
        (
            "parse_check_line",
            sig(
                vec![param("line", Type::Str)],
                result(hash_check_line_type()),
                true,
                RuntimeOp::HashParseCheckLine,
            ),
        ),
        (
            "verify_file",
            // The checksum argument's *name* selects the algorithm, and the
            // lowering preserves that by calling the implementation with the
            // name as a third argument; see `ApiArgCheck::HashVerifyFile` and
            // `stdlib/hash.xsh`.
            script_sig_with_arg_check(
                vec![
                    param("path", Type::Path),
                    default_param("sha256", Type::Str),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::HashVerifyFile,
                ApiArgCheck::HashVerifyFile,
                "hash",
                "verify_file",
            ),
        ),
    ])
}

fn declared_keys_sig(op: RuntimeOp, path_item: Type) -> ModuleFnSig {
    sig(vec![param("text", Type::Str), default_param("path", Type::List(Box::new(path_item)))], codec_result(Type::List(Box::new(Type::Str))), true, op)
}

fn json_module() -> ModuleSig {
    let mut schema = sig(vec![], Type::Map(Box::new(Type::Str), Box::new(Type::Any)), true, RuntimeOp::JsonSchema);
    schema.binding = ImplBinding::TypeConstant;
    module_sig(vec![
        ("schema", schema),
        ("declared_keys", declared_keys_sig(RuntimeOp::JsonDeclaredKeys, Type::Union(vec![Type::Str, Type::Int]))),
        (
            "decode",
            sig(
                vec![param("s", Type::Str)],
                result(Type::Any),
                true,
                RuntimeOp::JsonDecode,
            ),
        ),
        (
            "project",
            sig(
                vec![param("data", Type::Bytes), param("fields", Type::List(Box::new(Type::Str)))],
                result(Type::Any),
                true,
                RuntimeOp::JsonProject,
            ),
        ),
        (
            "encode",
            sig_with_arg_check(
                vec![
                    param("value", Type::Any),
                    default_param("pretty", Type::Bool),
                    default_param("ensure_ascii", Type::Bool),
                    default_param("spaced", Type::Bool),
                    default_param("field_order", Type::List(Box::new(Type::Str))),
                ],
                result(Type::Str),
                true,
                RuntimeOp::JsonEncode,
                ApiArgCheck::JsonCompatible,
            ),
        ),
        (
            "encode_lines",
            script_sig_with_arg_check(
                vec![param("values", Type::List(Box::new(Type::Any)))],
                result(Type::Str),
                true,
                RuntimeOp::JsonEncodeLines,
                ApiArgCheck::JsonCompatible,
                "json",
                "encode_lines",
            ),
        ),
        (
            "get",
            sig(
                vec![
                    param("value", Type::Any),
                    param("path", Type::List(Box::new(Type::Any))),
                ],
                result(Type::Any),
                true,
                RuntimeOp::JsonGet,
            ),
        ),
        (
            "get",
            sig(
                vec![
                    param("value", Type::Any),
                    param("path", Type::List(Box::new(Type::Any))),
                    param("fallback", Type::Any),
                ],
                Type::Any,
                true,
                RuntimeOp::JsonGet,
            ),
        ),
        (
            "read",
            sig(
                vec![param("path", Type::Path)],
                result(Type::Any),
                false,
                RuntimeOp::JsonRead,
            ),
        ),
        (
            "remove",
            sig(
                vec![
                    param("value", Type::Any),
                    param("path", Type::List(Box::new(Type::Any))),
                ],
                result(Type::Any),
                true,
                RuntimeOp::JsonRemove,
            ),
        ),
        (
            "set",
            sig_with_arg_check(
                vec![
                    param("value", Type::Any),
                    param("path", Type::List(Box::new(Type::Any))),
                    param("replacement", Type::Any),
                ],
                result(Type::Any),
                true,
                RuntimeOp::JsonSet,
                ApiArgCheck::JsonCompatible,
            ),
        ),
        (
            "write",
            sig_with_arg_check(
                vec![
                    param("path", Type::Path),
                    param("value", Type::Any),
                    default_param("pretty", Type::Bool),
                    default_param("ensure_ascii", Type::Bool),
                    default_param("spaced", Type::Bool),
                    default_param("field_order", Type::List(Box::new(Type::Str))),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::JsonWrite,
                ApiArgCheck::JsonCompatible,
            ),
        ),
        (
            "write_lines",
            sig_with_arg_check(
                vec![
                    param("path", Type::Path),
                    param("values", Type::List(Box::new(Type::Any))),
                    default_param("ensure_ascii", Type::Bool),
                    default_param("field_order", Type::List(Box::new(Type::Str))),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::JsonWriteLines,
                ApiArgCheck::JsonCompatible,
            ),
        ),
    ])
}

fn confinement_authorities_type() -> Type {
    Type::Union(vec![
        Type::List(Box::new(Type::Union(vec![Type::Path, Type::FsRoot]))),
        Type::List(Box::new(Type::Path)),
        Type::List(Box::new(Type::FsRoot)),
    ])
}


fn hv_result(ok: Type) -> Type {
    Type::Result(Box::new(ok), Box::new(Type::ErrorFamily("HvError")))
}

fn darwin_module() -> ModuleSig {
    let reg = || Type::Enum(crate::enums::HV_REG);
    let sys_reg = || Type::Enum(crate::enums::HV_SYS_REG);
    let simd_reg = || Type::Enum(crate::enums::HV_SIMD_REG);
    let interrupt = || Type::Enum(crate::enums::HV_INTERRUPT);
    module_sig(vec![
        ("hv_vm_create", sig(vec![], hv_result(Type::Int), false, RuntimeOp::DarwinHvVmCreate)),
        ("hv_vm_destroy", sig(vec![param("vm", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvVmDestroy)),
        ("hv_max_vcpu_count", sig(vec![], hv_result(Type::Int), false, RuntimeOp::DarwinHvMaxVcpuCount)),
        ("hv_page_size", sig(vec![], hv_result(Type::Int), false, RuntimeOp::DarwinHvPageSize)),
        (
            "hv_vm_map",
            sig(
                vec![
                    param("vm", Type::Int),
                    param("memory", fs_shared_map_type()),
                    param("offset", Type::Int),
                    param("length", Type::Int),
                    param("ipa", Type::Int),
                    param("perms", hv_perms_type()),
                ],
                hv_result(Type::Unit),
                false,
                RuntimeOp::DarwinHvVmMap,
            ),
        ),
        ("hv_vm_unmap", sig(vec![param("vm", Type::Int), param("ipa", Type::Int), param("length", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvVmUnmap)),
        ("hv_vcpu_create", sig(vec![param("vm", Type::Int)], hv_result(Type::Int), false, RuntimeOp::DarwinHvVcpuCreate)),
        ("hv_vcpu_destroy", sig(vec![param("vcpu", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvVcpuDestroy)),
        ("hv_resume", sig(vec![param("vcpu", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvResume)),
        ("hv_exited", sig(vec![param("vcpu", Type::Int)], hv_result(Type::Int), false, RuntimeOp::DarwinHvExited)),
        ("hv_take_exit", sig(vec![param("vcpu", Type::Int)], hv_result(Type::Enum(crate::enums::HV_EXIT)), false, RuntimeOp::DarwinHvTakeExit)),
        ("hv_stop", sig(vec![param("vm", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvStop)),
        ("hv_get_reg", sig(vec![param("vcpu", Type::Int), param("reg", reg())], hv_result(Type::Int), false, RuntimeOp::DarwinHvGetReg)),
        ("hv_set_reg", sig(vec![param("vcpu", Type::Int), param("reg", reg()), param("value", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvSetReg)),
        ("hv_get_sys_reg", sig(vec![param("vcpu", Type::Int), param("reg", sys_reg())], hv_result(Type::Int), false, RuntimeOp::DarwinHvGetSysReg)),
        ("hv_set_sys_reg", sig(vec![param("vcpu", Type::Int), param("reg", sys_reg()), param("value", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvSetSysReg)),
        ("hv_get_simd_reg", sig(vec![param("vcpu", Type::Int), param("reg", simd_reg())], hv_result(Type::Bytes), false, RuntimeOp::DarwinHvGetSimdReg)),
        ("hv_set_simd_reg", sig(vec![param("vcpu", Type::Int), param("reg", simd_reg()), param("value", Type::Bytes)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvSetSimdReg)),
        ("hv_registers", sig(vec![], hv_result(Type::List(Box::new(reg()))), false, RuntimeOp::DarwinHvRegisters)),
        ("hv_sys_registers", sig(vec![], hv_result(Type::List(Box::new(sys_reg()))), false, RuntimeOp::DarwinHvSysRegisters)),
        ("hv_simd_registers", sig(vec![], hv_result(Type::List(Box::new(simd_reg()))), false, RuntimeOp::DarwinHvSimdRegisters)),
        ("hv_set_pending_interrupt", sig(vec![param("vcpu", Type::Int), param("kind", interrupt()), param("pending", Type::Bool)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvSetPendingInterrupt)),
        ("hv_get_vtimer_mask", sig(vec![param("vcpu", Type::Int)], hv_result(Type::Bool), false, RuntimeOp::DarwinHvGetVtimerMask)),
        ("hv_set_vtimer_mask", sig(vec![param("vcpu", Type::Int), param("masked", Type::Bool)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvSetVtimerMask)),
        ("hv_get_vtimer_offset", sig(vec![param("vcpu", Type::Int)], hv_result(Type::Int), false, RuntimeOp::DarwinHvGetVtimerOffset)),
        ("hv_set_vtimer_offset", sig(vec![param("vcpu", Type::Int), param("offset", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvSetVtimerOffset)),
        ("hv_get_exec_time", sig(vec![param("vcpu", Type::Int)], hv_result(Type::Int), false, RuntimeOp::DarwinHvGetExecTime)),
        ("hv_gic_config", sig(vec![], hv_result(hv_gic_config_type()), false, RuntimeOp::DarwinHvGicConfig)),
        ("hv_gic_create", sig(vec![param("vm", Type::Int), param("distributor_base", Type::Int), param("redistributor_base", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvGicCreate)),
        ("hv_gic_destroy", sig(vec![param("vm", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvGicDestroy)),
        ("hv_set_spi", sig(vec![param("vm", Type::Int), param("intid", Type::Int), param("level", Type::Bool)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvSetSpi)),
        ("hv_set_irq", sig(vec![param("vm", Type::Int), param("intid", Type::Int), param("level", Type::Bool)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvSetIrq)),
        ("hv_gic_get_distributor_reg", sig(vec![param("reg", Type::Int)], hv_result(Type::Int), false, RuntimeOp::DarwinHvGicGetDistributorReg)),
        ("hv_gic_set_distributor_reg", sig(vec![param("reg", Type::Int), param("value", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvGicSetDistributorReg)),
        ("hv_gic_get_redistributor_reg", sig(vec![param("vcpu", Type::Int), param("reg", Type::Int)], hv_result(Type::Int), false, RuntimeOp::DarwinHvGicGetRedistributorReg)),
        ("hv_gic_set_redistributor_reg", sig(vec![param("vcpu", Type::Int), param("reg", Type::Int), param("value", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvGicSetRedistributorReg)),
        ("hv_gic_get_icc_reg", sig(vec![param("vcpu", Type::Int), param("reg", Type::Int)], hv_result(Type::Int), false, RuntimeOp::DarwinHvGicGetIccReg)),
        ("hv_gic_set_icc_reg", sig(vec![param("vcpu", Type::Int), param("reg", Type::Int), param("value", Type::Int)], hv_result(Type::Unit), false, RuntimeOp::DarwinHvGicSetIccReg)),
    ])
}

fn linux_module() -> ModuleSig {
    let list_str = || Type::List(Box::new(Type::Str));
    let list_path = || Type::List(Box::new(Type::Path));
    let mut entries = vec![
        ("block_signatures", sig(vec![param("path", Type::Path)], result(Type::List(Box::new(Type::Record(btree_map(vec![("offset", Type::UInt), ("type", Type::Str), ("kind", Type::Str), ("magic", Type::Bytes)]))))), false, RuntimeOp::LinuxBlockSignatures)),
        ("wipe_block_signatures", sig(vec![param("path", Type::Path), param("offsets", Type::List(Box::new(Type::UInt)))], result(Type::Unit), false, RuntimeOp::LinuxWipeBlockSignatures)),
        ("file_project", sig(vec![param("path", Type::Path)], result(Type::Int), false, RuntimeOp::LinuxFileProject)),
        ("set_file_project", sig(vec![param("path", Type::Path), param("project", Type::Int)], result(Type::Unit), false, RuntimeOp::LinuxSetFileProject)),
        ("sample", sig(vec![default_param("proc_root", Type::Optional(Box::new(Type::Path)))], result(linux_sample_type()), false, RuntimeOp::LinuxSample)),

        ("module_plan", sig(vec![param("name", Type::Str), default_param("params", Type::Str), default_param("remove", Type::Bool)], result(Type::List(Box::new(linux_module_plan_type()))), false, RuntimeOp::LinuxModulePlan)),

        ("umount", sig(vec![param("target", Type::Path), default_param("lazy", Type::Bool), default_param("force", Type::Bool)], result(Type::Unit), false, RuntimeOp::LinuxUmount)),

        ("blockdev_info", sig(vec![param("path", Type::Path)], result(linux_blockdev_info_type()), false, RuntimeOp::LinuxBlockdevInfo)),

        ("blockdev_set_read_only", sig(vec![param("path", Type::Path), param("read_only", Type::Bool)], result(Type::Unit), false, RuntimeOp::LinuxBlockdevSetReadOnly)),

        ("blockdev_flush", sig(vec![param("path", Type::Path)], result(Type::Unit), false, RuntimeOp::LinuxBlockdevFlush)),

        ("blockdev_reread_partition_table", sig(vec![param("path", Type::Path)], result(Type::Unit), false, RuntimeOp::LinuxBlockdevRereadPartitionTable)),

        ("fstrim", sig(vec![param("path", Type::Path), default_param("offset", Type::UInt), default_param("length", Type::Optional(Box::new(Type::UInt))), default_param("minlen", Type::UInt)], result(Type::UInt), false, RuntimeOp::LinuxFstrim)),

        ("fsfreeze", sig(vec![param("path", Type::Path), param("freeze", Type::Bool)], result(Type::Unit), false, RuntimeOp::LinuxFsfreeze)),
        ("net_constants", sig(Vec::new(), crate::records::linux_net_constants_type(), true, RuntimeOp::LinuxNetConstants)),
        ("socket", sig(vec![param("family", Type::Int), param("kind", Type::Int), default_param("protocol", Type::Int)], result(Type::Int), false, RuntimeOp::LinuxSocket)),
        ("connect", sig(vec![param("fd", Type::Int), param("address", crate::records::linux_socket_address_argument_type())], result(Type::Unit), false, RuntimeOp::LinuxConnect)),
        ("bind", sig(vec![param("fd", Type::Int), param("address", crate::records::linux_socket_address_argument_type())], result(Type::Unit), false, RuntimeOp::LinuxBind)),
        ("listen", sig(vec![param("fd", Type::Int), default_param("backlog", Type::Int)], result(Type::Unit), false, RuntimeOp::LinuxListen)),
        ("accept", sig(vec![param("fd", Type::Int), default_param("nonblock", Type::Bool)], result(crate::records::linux_accepted_socket_type()), false, RuntimeOp::LinuxAccept)),
        ("sendto", sig(vec![param("fd", Type::Int), param("data", Type::Bytes), default_param("address", Type::Optional(Box::new(crate::records::linux_socket_address_argument_type()))), default_param("flags", Type::Int), default_param("rights", Type::List(Box::new(Type::Int))), default_param("credentials", Type::Bool)], result(Type::Int), false, RuntimeOp::LinuxSendto)),
        ("recvfrom", sig(vec![param("fd", Type::Int), param("max_bytes", Type::Int), default_param("flags", Type::Int), default_param("rights", Type::Str)], result(crate::records::linux_received_message_type()), false, RuntimeOp::LinuxRecvfrom)),
        ("shutdown", sig(vec![param("fd", Type::Int), param("how", Type::Int)], result(Type::Unit), false, RuntimeOp::LinuxShutdown)),
        ("getsockname", sig(vec![param("fd", Type::Int)], result(crate::records::linux_socket_address_type()), false, RuntimeOp::LinuxGetsockname)),
        ("getpeername", sig(vec![param("fd", Type::Int)], result(crate::records::linux_socket_address_type()), false, RuntimeOp::LinuxGetpeername)),
        ("setsockopt_int", sig(vec![param("fd", Type::Int), param("level", Type::Int), param("option", Type::Int), param("value", Type::Int)], result(Type::Unit), false, RuntimeOp::LinuxSetsockoptInt)),
        ("getsockopt_int", sig(vec![param("fd", Type::Int), param("level", Type::Int), param("option", Type::Int)], result(Type::Int), false, RuntimeOp::LinuxGetsockoptInt)),
        ("setsockopt_bytes", sig(vec![param("fd", Type::Int), param("level", Type::Int), param("option", Type::Int), param("value", Type::Bytes)], result(Type::Unit), false, RuntimeOp::LinuxSetsockoptBytes)),
        ("getsockopt_bytes", sig(vec![param("fd", Type::Int), param("level", Type::Int), param("option", Type::Int), param("length", Type::Int)], result(Type::Bytes), false, RuntimeOp::LinuxGetsockoptBytes)),
        ("set_socket_timeout", sig(vec![param("fd", Type::Int), param("option", Type::Int), param("timeout_ms", Type::Int)], result(Type::Unit), false, RuntimeOp::LinuxSetSocketTimeout)),
        ("netlink_open", sig(vec![param("protocol", Type::Int), default_param("groups", Type::Int)], result(Type::Int), false, RuntimeOp::LinuxNetlinkOpen)),
        ("netlink_request", sig(vec![param("fd", Type::Int), param("message_type", Type::Int), param("flags", Type::Int), param("payload", Type::Bytes), default_param("seq", Type::Int), default_param("timeout_ms", Type::Int)], result(Type::List(Box::new(crate::records::linux_netlink_message_type()))), false, RuntimeOp::LinuxNetlinkRequest)),
        ("netlink_route_request", sig(vec![param("message_type", Type::Int), param("flags", Type::Int), param("payload", Type::Bytes), param("timeout_ms", Type::Int)], result(crate::records::linux_netlink_ack_type()), false, RuntimeOp::LinuxNetlinkRouteRequest)),
        ("genl_family_id", sig(vec![param("name", Type::Str)], result(Type::Int), false, RuntimeOp::LinuxGenlFamilyId)),
        ("ioctl", sig(vec![param("fd", Type::Int), param("request", Type::Int), param("input", Type::Bytes), param("out_len", Type::Int)], result(Type::Bytes), false, RuntimeOp::LinuxIoctl)),
        ("kvm_set_memory", sig(vec![param("vm", Type::Int), param("slot", Type::UInt), param("guest_address", Type::UInt), param("memory", fs_shared_map_type()), param("offset", Type::UInt), param("length", Type::UInt), default_param("log_dirty", Type::Bool), default_param("read_only", Type::Bool)], result(Type::Unit), false, RuntimeOp::LinuxKvmSetMemory)),
        ("kvm_dirty_log", sig(vec![param("vm", Type::Int), param("slot", Type::UInt), param("pages", Type::UInt)], result(Type::Bytes), false, RuntimeOp::LinuxKvmDirtyLog)),
        ("kvm_map_vcpu", sig(vec![param("kvm", Type::Int), param("vcpu", Type::Int)], result(fs_shared_map_type()), false, RuntimeOp::LinuxKvmMapVcpu)),
        ("kvm_exit_fd", sig(vec![param("page", fs_shared_map_type())], result(Type::Int), false, RuntimeOp::LinuxKvmExitDescriptor)),
        ("kvm_run", sig(vec![param("page", fs_shared_map_type())], result(Type::Unit), false, RuntimeOp::LinuxKvmRun)),
        ("kvm_take_exit", sig(vec![param("page", fs_shared_map_type())], result(Type::Bool), false, RuntimeOp::LinuxKvmTakeExit)),
        ("kvm_stop", sig(vec![param("page", fs_shared_map_type())], result(Type::Bool), false, RuntimeOp::LinuxKvmStop)),
        ("set_seccomp_filter", sig(vec![param("program", Type::Bytes)], result(Type::Unit), false, RuntimeOp::LinuxSetSeccompFilter)),

        ("privileges", sig(vec![], result(linux_privileges_type()), false, RuntimeOp::LinuxPrivileges)),
        ("set_capabilities", sig(vec![labeled_param("effective", Type::List(Box::new(Type::Int))), labeled_param("permitted", Type::List(Box::new(Type::Int))), labeled_param("inheritable", Type::List(Box::new(Type::Int)))], result(Type::Unit), false, RuntimeOp::LinuxSetCapabilities)),
        ("drop_bounding_capability", sig(vec![param("capability", Type::Int)], result(Type::Unit), false, RuntimeOp::LinuxDropBoundingCapability)),
        ("set_ambient_capability", sig(vec![param("capability", Type::Int), param("enabled", Type::Bool)], result(Type::Unit), false, RuntimeOp::LinuxSetAmbientCapability)),
        ("set_securebits", sig(vec![param("flags", list_str())], result(Type::Unit), false, RuntimeOp::LinuxSetSecurebits)),
        ("set_no_new_privs", sig(vec![], result(Type::Unit), false, RuntimeOp::LinuxSetNoNewPrivs)),
        ("set_keep_capabilities", sig(vec![param("enabled", Type::Bool)], result(Type::Unit), false, RuntimeOp::LinuxSetKeepCapabilities)),
        ("set_parent_death_signal", sig(vec![param("signal", Type::Int)], result(Type::Unit), false, RuntimeOp::LinuxSetParentDeathSignal)),
        ("set_ptracer", sig(vec![param("pid", Type::Int)], result(Type::Unit), false, RuntimeOp::LinuxSetPtracer)),
        ("namespaces", sig(vec![default_param("pid", Type::Optional(Box::new(Type::Int)))], result(Type::List(Box::new(linux_namespace_type()))), false, RuntimeOp::LinuxNamespaces)),

        (
            "run_in_namespaces",
            sig(
                vec![
                    param("command", Type::Command),
                    default_param("unshare", list_str()),
                    default_param("join", list_path()),
                    default_param("map_root_user", Type::Bool),
                    default_param("propagation", Type::Str),
                    default_param("mount_proc", Type::Optional(Box::new(Type::Path))),
                    default_param("fork", Type::Bool),
                    default_param("root", Type::Optional(Box::new(Type::Path))),
                    default_param("cwd", Type::Optional(Box::new(Type::Path))),
                    default_param("uid", Type::Optional(Box::new(Type::Int))),
                    default_param("gid", Type::Optional(Box::new(Type::Int))),
                    default_param("drop_groups", Type::Bool),
                ],
                Type::Result(Box::new(Type::Status), Box::new(Type::ProcessError)),
                false,
                RuntimeOp::LinuxRunInNamespaces,
            ),
        ),
        (
            "run_confined",
            sig(
                vec![
                    param("command", Type::Command),
                    default_param("read", confinement_authorities_type()),
                    default_param("write", confinement_authorities_type()),
                    default_param("tcp", Type::Bool),
                ],
                Type::Result(Box::new(Type::Status), Box::new(Type::ProcessError)),
                false,
                RuntimeOp::LinuxRunConfined,
            ),
        ),

        (
            "write_device",
            sig(
                vec![param("device", Type::Path), param("source", Type::Path)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxWriteDevice,
            ),
        ),
        (
            "read_device",
            sig(
                vec![
                    param("device", Type::Path),
                    param("dest", Type::Path),
                    param("bytes", Type::Int),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxReadDevice,
            ),
        ),
        (
            "uevent_stream",
            sig(
                Vec::new(),
                result(Type::Stream(Box::new(linux_uevent_type()))),
                false,
                RuntimeOp::LinuxUeventStream,
            ),
        ),
        (
            "mount",
            sig(
                vec![
                    param("source", Type::Bytes),
                    param("target", Type::Path),
                    default_param("fstype", Type::Str),
                    default_param("options", list_str()),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxMount,
            ),
        ),
        (
            "mount_all",
            sig(
                Vec::new(),
                result(Type::Unit),
                false,
                RuntimeOp::LinuxMountAll,
            ),
        ),
        (
            "umount_all",
            sig(
                vec![default_param("types", list_str())],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxUmountAll,
            ),
        ),
        (
            "swapon_all",
            sig(
                Vec::new(),
                result(Type::Unit),
                false,
                RuntimeOp::LinuxSwaponAll,
            ),
        ),
        (
            "swapoff_all",
            sig(
                Vec::new(),
                result(Type::Unit),
                false,
                RuntimeOp::LinuxSwapoffAll,
            ),
        ),
        (
            "root_device",
            sig(
                Vec::new(),
                result(Type::Str),
                false,
                RuntimeOp::LinuxRootDevice,
            ),
        ),
        (
            "link_up",
            sig(
                vec![param("interface", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxLinkUp,
            ),
        ),
        (
            "link_down",
            sig(
                vec![param("interface", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxLinkDown,
            ),
        ),
        (
            "set_ipv4_address",
            sig(
                vec![
                    param("interface", Type::Str),
                    param("address", Type::Str),
                    param("netmask", Type::Str),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxSetIpv4Address,
            ),
        ),
        (
            "flush_ipv4_addresses",
            sig(
                vec![param("interface", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxFlushIpv4Addresses,
            ),
        ),
        (
            "add_default_ipv4_route",
            sig(
                vec![
                    param("gateway", Type::Str),
                    default_param("interface", Type::Str),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxAddDefaultIpv4Route,
            ),
        ),
        (
            "del_default_ipv4_route",
            sig(
                vec![param("gateway", Type::Str), param("interface", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxDelDefaultIpv4Route,
            ),
        ),
        (
            "network_dump",
            sig(
                Vec::new(),
                result(linux_network_dump_type()),
                false,
                RuntimeOp::LinuxNetworkDump,
            ),
        ),
        (
            "meminfo",
            sig(
                Vec::new(),
                result(linux_meminfo_type()),
                false,
                RuntimeOp::LinuxMemInfo,
            ),
        ),
        (
            "modules",
            sig(
                Vec::new(),
                result(Type::Stream(Box::new(linux_module_type()))),
                false,
                RuntimeOp::LinuxModules,
            ),
        ),
        (
            "dmesg",
            sig(
                Vec::new(),
                result(Type::Stream(Box::new(Type::Str))),
                false,
                RuntimeOp::LinuxDmesg,
            ),
        ),
        (
            "is_mountpoint",
            sig(
                vec![param("path", Type::Path)],
                result(Type::Bool),
                false,
                RuntimeOp::LinuxIsMountpoint,
            ),
        ),
        (
            "posix_semaphore_value",
            sig(vec![param("name", Type::Bytes)], result(Type::Int), false, RuntimeOp::LinuxPosixSemaphoreValue),
        ),
        (
            "posix_message_queue_messages",
            sig(vec![param("name", Type::Bytes)], result(Type::Int), false, RuntimeOp::LinuxPosixMessageQueueMessages),
        ),
        (
            "system_v_semaphore_element",
            sig(vec![param("id", Type::Int), param("index", Type::Int)], result(linux_system_v_semaphore_element_type()), false, RuntimeOp::LinuxSystemVSemaphoreElement),
        ),
        (
            "disk_usage",
            sig(
                vec![default_param("path", Type::Path)],
                result(Type::Stream(Box::new(linux_disk_usage_type()))),
                false,
                RuntimeOp::LinuxDiskUsage,
            ),
        ),
        (
            "block_devices",
            sig(
                Vec::new(),
                result(Type::Stream(Box::new(linux_block_device_type()))),
                false,
                RuntimeOp::LinuxBlockDevices,
            ),
        ),
        (
            "sysctl_get",
            sig(
                vec![param("key", Type::Str)],
                result(Type::Str),
                false,
                RuntimeOp::LinuxSysctlGet,
            ),
        ),
        (
            "sysctl_set",
            sig(
                vec![param("key", Type::Str), param("value", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxSysctlSet,
            ),
        ),
        (
            "file_attrs",
            sig(
                vec![param("path", Type::Path)],
                result(linux_file_attrs_type()),
                false,
                RuntimeOp::LinuxFileAttrs,
            ),
        ),
        (
            "set_file_attrs",
            sig(
                vec![param("path", Type::Path), param("flags", Type::Int)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxSetFileAttrs,
            ),
        ),
        (
            "file_version",
            sig(
                vec![param("path", Type::Path)],
                result(Type::Int),
                false,
                RuntimeOp::LinuxFileVersion,
            ),
        ),
        (
            "set_file_version",
            sig(
                vec![param("path", Type::Path), param("version", Type::Int)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxSetFileVersion,
            ),
        ),
        (
            "sysctl_load_dirs",
            sig(
                vec![
                    param("dirs", list_path()),
                    default_param("fallback", Type::Path),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxSysctlLoadDirs,
            ),
        ),
        (
            "kill_all",
            sig(
                vec![
                    default_param("signal", Type::Str),
                    default_param("except_pid1", Type::Bool),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxKillAll,
            ),
        ),
        (
            "chroot",
            sig(
                vec![param("path", Type::Path)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxChroot,
            ),
        ),
        (
            "mknod",
            sig(
                vec![
                    param("path", Type::Path),
                    param("kind", Type::Str),
                    param("major", Type::Int),
                    param("minor", Type::Int),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxMknod,
            ),
        ),
        (
            "insmod",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("params", Type::Str),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxInsmod,
            ),
        ),
        (
            "rmmod",
            sig(
                vec![param("name", Type::Str), default_param("force", Type::Bool)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxRmmod,
            ),
        ),
        (
            "pivot_root",
            sig(
                vec![param("new_root", Type::Path), param("put_old", Type::Path)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxPivotRoot,
            ),
        ),
        (
            "switch_root",
            sig(
                vec![param("new_root", Type::Path), param("init", Type::Path)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxSwitchRoot,
            ),
        ),
        (
            "hwclock",
            sig(
                Vec::new(),
                result(Type::Int),
                false,
                RuntimeOp::LinuxHwclock,
            ),
        ),
        (
            "set_hwclock",
            sig(
                vec![param("epoch_ms", Type::Int)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxSetHwclock,
            ),
        ),
        (
            "set_system_clock",
            sig(
                vec![param("epoch_ms", Type::Int)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxSetSystemClock,
            ),
        ),
        (
            "rfkill_list",
            sig(
                Vec::new(),
                result(Type::Stream(Box::new(linux_rfkill_type()))),
                false,
                RuntimeOp::LinuxRfkillList,
            ),
        ),
        (
            "rfkill_block",
            sig(
                vec![param("id", Type::Int)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxRfkillBlock,
            ),
        ),
        (
            "rfkill_unblock",
            sig(
                vec![param("id", Type::Int)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxRfkillUnblock,
            ),
        ),
        (
            "loop_attach",
            sig(
                vec![
                    param("file", Type::Path),
                    default_param("device", Type::Path),
                ],
                result(Type::Path),
                false,
                RuntimeOp::LinuxLoopAttach,
            ),
        ),
        (
            "loop_detach",
            sig(
                vec![param("device", Type::Path)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxLoopDetach,
            ),
        ),
        (
            "loop_list",
            sig(
                Vec::new(),
                result(Type::Stream(Box::new(linux_loop_device_type()))),
                false,
                RuntimeOp::LinuxLoopList,
            ),
        ),
        (
            "mkswap",
            sig(
                vec![param("device", Type::Path)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxMkswap,
            ),
        ),
        (
            "swapon",
            sig(
                vec![
                    param("device", Type::Path),
                    default_param("priority", Type::Int),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxSwapon,
            ),
        ),
        (
            "swapoff",
            sig(
                vec![param("device", Type::Path)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxSwapoff,
            ),
        ),
        (
            "blkid",
            sig(
                vec![param("device", Type::Path)],
                result(linux_blkid_type()),
                false,
                RuntimeOp::LinuxBlkid,
            ),
        ),
        (
            "modinfo",
            sig(
                vec![param("name", Type::Union(vec![Type::Str, Type::Path]))],
                result(linux_modinfo_type()),
                false,
                RuntimeOp::LinuxModinfo,
            ),
        ),
        (
            "modprobe",
            sig(
                vec![param("name", Type::Str), default_param("params", Type::Str), default_param("remove", Type::Bool)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxModprobe,
            ),
        ),
        (
            "depmod",
            sig(
                vec![default_param("version", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxDepmod,
            ),
        ),
        (
            "open_files",
            sig(
                vec![default_param("pid", Type::Int)],
                result(Type::Stream(Box::new(linux_open_file_type()))),
                false,
                RuntimeOp::LinuxOpenFiles,
            ),
        ),
        (
            "partition_table",
            sig(
                vec![param("device", Type::Path)],
                result(linux_partition_table_type()),
                false,
                RuntimeOp::LinuxPartitionTable,
            ),
        ),
        (
            "write_partition_table",
            sig(
                vec![
                    param("device", Type::Path),
                    param("table", Type::Record(BTreeMap::new())),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::LinuxWritePartitionTable,
            ),
        ),
        (
            "fsck",
            sig(
                vec![
                    param("device", Type::Path),
                    default_param("fstype", Type::Str),
                    default_param("repair", Type::Bool),
                ],
                result(linux_fsck_type()),
                false,
                RuntimeOp::LinuxFsck,
            ),
        ),
        (
            "halt",
            sig(Vec::new(), result(Type::Unit), false, RuntimeOp::LinuxHalt),
        ),
        (
            "poweroff",
            sig(
                Vec::new(),
                result(Type::Unit),
                false,
                RuntimeOp::LinuxPoweroff,
            ),
        ),
        (
            "reboot",
            sig(
                Vec::new(),
                result(Type::Unit),
                false,
                RuntimeOp::LinuxReboot,
            ),
        ),
    ];
    entries.extend(super::linux_storage::entries());
    module_sig(entries)
}

fn path_module() -> ModuleSig {
    module_sig(vec![(
        "absolute",
        sig(
            vec![param("path", Type::Path)],
            result(Type::Path),
            false,
            RuntimeOp::PathAbsolute,
        ),
    )])
}

fn unix_module() -> ModuleSig {
    module_sig(vec![
        ("daemon_start", sig(vec![param("command", Type::Command), param("signals", Type::List(Box::new(Type::Str)))], result(Type::Optional(Box::new(Type::Status))), false, RuntimeOp::UnixDaemonStart)),
        ("signal_setup", sig(vec![param("signals", Type::List(Box::new(Type::Str)))], result(Type::Unit), false, RuntimeOp::UnixSignalSetup)),
        ("take_signals", sig(Vec::new(), result(Type::List(Box::new(Type::Str))), false, RuntimeOp::UnixTakeSignals)),
        ("cpu_features", sig(Vec::new(), Type::List(Box::new(Type::Str)), false, RuntimeOp::UnixCpuFeatures)),
        ("connect_stream", sig(vec![param("path", Type::Path), param("timeout", Type::Duration)], result(Type::Int), false, RuntimeOp::UnixConnectStream)),
        ("listen_stream", sig(vec![param("path", Type::Path)], result(Type::Int), false, RuntimeOp::UnixListenStream)),
        ("accept_stream", sig(vec![param("fd", Type::Int), param("timeout", Type::Duration)], result(Type::Int), false, RuntimeOp::UnixAcceptStream)),
        ("read_fd", sig(vec![param("fd", Type::Int), param("max_bytes", Type::Int)], result(Type::Bytes), false, RuntimeOp::UnixReadFd)),
        ("write_fd", sig(vec![param("fd", Type::Int), param("data", Type::Bytes)], result(Type::Int), false, RuntimeOp::UnixWriteFd)),
        ("write_all_fd", sig(vec![param("fd", Type::Int), param("data", Type::Bytes)], result(Type::Unit), false, RuntimeOp::UnixWriteAllFd)),
        ("seek_fd", sig(vec![param("fd", Type::Int), param("offset", Type::Int), default_param("whence", Type::Str)], result(Type::Int), false, RuntimeOp::UnixSeekFd)),
        ("read_at_fd", sig(vec![param("fd", Type::Int), param("offset", Type::Int), param("length", Type::Int)], result(Type::Bytes), false, RuntimeOp::UnixReadAtFd)),
        ("write_at_fd", sig(vec![param("fd", Type::Int), param("offset", Type::Int), param("data", Type::Bytes)], result(Type::Int), false, RuntimeOp::UnixWriteAtFd)),
        ("fsync_fd", sig(vec![param("fd", Type::Int)], result(Type::Unit), false, RuntimeOp::UnixFsyncFd)),
        ("sync_disk_cache_fd", sig(vec![param("fd", Type::Int)], result(Type::Unit), false, RuntimeOp::UnixSyncDiskCacheFd)),
        ("fadvise", sig(vec![param("fd", Type::Int), param("offset", Type::Int), param("length", Type::Int), param("advice", Type::Str)], result(Type::Unit), false, RuntimeOp::UnixFadvise)),

        (
            "reap_child_events",
            sig(
                Vec::new(),
                result(Type::Stream(Box::new(unix_child_event_type()))),
                false,
                RuntimeOp::UnixReapChildEvents,
            ),
        ),
        (
            "pid1_setup",
            sig(
                vec![
                    param("signals", Type::List(Box::new(Type::Str))),
                    default_param("subreaper", Type::Bool),
                    default_param("allow_non_pid1", Type::Bool),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::UnixPid1Setup,
            ),
        ),
        (
            "wait_pid1_event",
            sig(
                vec![
                    default_param("timeout", Type::Duration),
                    default_param("wake_fd", Type::Optional(Box::new(Type::Int))),
                    default_param("ready_fds", Type::List(Box::new(Type::Int))),
                ],
                result(unix_pid1_event_type()),
                false,
                RuntimeOp::UnixWaitPid1Event,
            ),
        ),
        (
            "shutdown_process_groups",
            sig(
                vec![
                    param("groups", Type::List(Box::new(Type::Int))),
                    param("term_timeout", Type::Duration),
                    default_param("kill_timeout", Type::Duration),
                ],
                result(unix_pid1_shutdown_type()),
                false,
                RuntimeOp::UnixShutdownProcessGroups,
            ),
        ),
        (
            "spawn_process_group",
            sig(
                vec![
                    param("command", Type::Command),
                    default_param("notify", Type::Bool),
                    default_param("new_session", Type::Bool),
                ],
                result(unix_spawned_child_type()),
                false,
                RuntimeOp::UnixSpawnProcessGroup,
            ),
        ),
        (
            "spawn_process_group_log",
            sig(
                vec![
                    param("command", Type::Command),
                    param("log", Type::Path),
                    default_param("notify", Type::Bool),
                    default_param("stderr", Type::Optional(Box::new(Type::Path))),
                ],
                result(unix_spawned_child_type()),
                false,
                RuntimeOp::UnixSpawnProcessGroupLog,
            ),
        ),
        (
            "spawn_logged_process_group",
            sig(
                vec![
                    param("command", Type::Command),
                    param("logger", Type::Command),
                ],
                result(unix_logged_process_group_type()),
                false,
                RuntimeOp::UnixSpawnLoggedProcessGroup,
            ),
        ),
        (
            "spawn_with_tty",
            sig(
                vec![param("command", Type::Command), param("tty", Type::Str)],
                result(unix_spawned_child_type()),
                false,
                RuntimeOp::UnixSpawnWithTty,
            ),
        ),
        (
            "notify_ready",
            sig(
                vec![param("fd", Type::Int)],
                result(Type::Bool),
                false,
                RuntimeOp::UnixNotifyReady,
            ),
        ),
        (
            "notify_close",
            sig(
                vec![param("fd", Type::Int)],
                result(Type::Unit),
                false,
                RuntimeOp::UnixNotifyClose,
            ),
        ),
        (
            "kill_process_group",
            sig(
                vec![param("pid", Type::Int), param("signal", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::UnixKillProcessGroup,
            ),
        ),
        ("exec_env", sig(vec![param("command", Type::Command), param("environment", Type::Map(Box::new(Type::Str), Box::new(Type::Str))), default_param("argv0", Type::Optional(Box::new(Type::Str))), default_param("block_signals", Type::List(Box::new(Type::Str)))], result(Type::Unit), false, RuntimeOp::UnixExecEnv)),
        ("exec_env", sig(vec![param("command", Type::Command), param("environment", Type::Map(Box::new(Type::Str), Box::new(Type::Bytes))), default_param("argv0", Type::Optional(Box::new(Type::Str))), default_param("block_signals", Type::List(Box::new(Type::Str)))], result(Type::Unit), false, RuntimeOp::UnixExecEnv)),
        (
            "exec",
            sig(
                vec![param("command", Type::Command)],
                result(Type::Unit),
                false,
                RuntimeOp::UnixExec,
            ),
        ),
        (
            "redirect_fd",
            sig(
                vec![param("fd", Type::Int), param("path", Type::Path),
                    default_param("write", Type::Bool), default_param("append", Type::Bool),
                    default_param("mode", Type::Int), default_param("exact_create_mode", Type::Bool)],
                result(Type::Unit), false, RuntimeOp::UnixRedirectFd,
            ),
        ),
        (
            "dup_fd",
            sig(vec![param("source", Type::Int), param("target", Type::Int)],
                result(Type::Unit), false, RuntimeOp::UnixDupFd),
        ),
        (
            "duplicate_fd",
            sig(vec![param("source", Type::Int), default_param("min_fd", Type::Int)],
                result(Type::Int), false, RuntimeOp::UnixDuplicateFd),
        ),
        (
            "poll_fds",
            sig(
                vec![param("entries", Type::List(Box::new(crate::records::unix_poll_entry_type()))),
                    default_param("timeout", Type::Optional(Box::new(Type::Duration)))],
                result(Type::List(Box::new(crate::records::unix_poll_entry_type()))),
                false, RuntimeOp::UnixPollFds,
            ),
        ),
        ("poll_fd", sig(vec![param("fd", Type::Int), param("events", Type::List(Box::new(Type::Str))), default_param("timeout_ms", Type::Int)], result(Type::List(Box::new(Type::Str))), false, RuntimeOp::UnixPollFd)),
        (
            "set_uid",
            sig(vec![param("uid", Type::Int)], result(Type::Unit), false,
                RuntimeOp::UnixSetUid),
        ),
        (
            "set_gid",
            sig(vec![param("gid", Type::Int)], result(Type::Unit), false,
                RuntimeOp::UnixSetGid),
        ),
        (
            "set_groups",
            sig(vec![param("groups", Type::List(Box::new(Type::Int)))],
                result(Type::Unit), false, RuntimeOp::UnixSetGroups),
        ),
        (
            "set_resuid",
            sig(vec![labeled_param("real", Type::Optional(Box::new(Type::Int))),
                labeled_param("effective", Type::Optional(Box::new(Type::Int))),
                labeled_param("saved", Type::Optional(Box::new(Type::Int)))],
                result(Type::Unit), false, RuntimeOp::UnixSetResuid),
        ),
        (
            "set_resgid",
            sig(vec![labeled_param("real", Type::Optional(Box::new(Type::Int))),
                labeled_param("effective", Type::Optional(Box::new(Type::Int))),
                labeled_param("saved", Type::Optional(Box::new(Type::Int)))],
                result(Type::Unit), false, RuntimeOp::UnixSetResgid),
        ),
        (
            "set_credentials",
            sig(vec![labeled_param("uid", Type::Int), labeled_param("gid", Type::Int),
                labeled_param("groups", Type::List(Box::new(Type::Int)))],
                result(Type::Unit), false, RuntimeOp::UnixSetCredentials),
        ),
        (
            "set_hostname",
            sig(
                vec![param("hostname", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::UnixSetHostname,
            ),
        ),
        (
            "uptime_seconds",
            linux_uptime_entry(
                script_sig(
                    Vec::new(),
                    result(Type::Int),
                    false,
                    RuntimeOp::UnixUptimeSeconds,
                    "unix",
                    "uptime_seconds",
                ),
                sig(
                    Vec::new(),
                    result(Type::Int),
                    false,
                    RuntimeOp::UnixUptimeSeconds,
                ),
            ),
        ),
        (
            "tty",
            sig(Vec::new(), result(Type::Str), false, RuntimeOp::UnixTty),
        ),
        (
            "id",
            sig(Vec::new(), result(unix_id_type()), false, RuntimeOp::UnixId),
        ),
        (
            "tty_attrs",
            sig(
                vec![default_param("fd", Type::Int)],
                result(unix_tty_attrs_type()),
                false,
                RuntimeOp::UnixTtyAttrs,
            ),
        ),
        (
            "set_tty_attrs",
            sig(
                vec![
                    param("attrs", Type::Record(BTreeMap::new())),
                    default_param("fd", Type::Int),
                    default_param("when", Type::Str),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::UnixSetTtyAttrs,
            ),
        ),
        (
            "isatty",
            sig(
                vec![default_param("fd", Type::Int)],
                Type::Bool,
                false,
                RuntimeOp::UnixIsatty,
            ),
        ),
        (
            "ttyname",
            sig(
                vec![default_param("fd", Type::Int)],
                result(Type::Str),
                false,
                RuntimeOp::UnixTtyname,
            ),
        ),
        (
            "controlling_tty",
            sig(
                Vec::new(),
                result(Type::Str),
                false,
                RuntimeOp::UnixControllingTty,
            ),
        ),
        (
            "open_fd",
            sig(
                vec![
                    param("path", Type::Path),
                    default_param("write", Type::Bool),
                    default_param("nonblock", Type::Bool),
                    default_param("flags", Type::List(Box::new(Type::Str))),
                ],
                result(Type::Int),
                false,
                RuntimeOp::UnixOpenFd,
            ),
        ),
        (
            "fd_info",
            sig(vec![param("fd", Type::Int)], result(crate::records::unix_fd_status_type()), false, RuntimeOp::UnixFdInfo),
        ),
        (
            "fd_stat",
            sig(vec![param("fd", Type::Int)], result(crate::records::fs_stat_type()), false, RuntimeOp::UnixFdStat),
        ),
        (
            "set_fd_flags",
            sig(vec![param("fd", Type::Int), param("flags", Type::List(Box::new(Type::Str)))], result(Type::Unit), false, RuntimeOp::UnixSetFdFlags),
        ),
        (
            "close_fd",
            sig(
                vec![param("fd", Type::Int)],
                result(Type::Unit),
                false,
                RuntimeOp::UnixCloseFd,
            ),
        ),
        (
            "open_pty",
            sig(
                Vec::new(),
                result(crate::records::unix_pty_type()),
                false,
                RuntimeOp::UnixOpenPty,
            ),
        ),
        (
            "tty_table",
            sig(
                Vec::new(),
                crate::records::unix_tty_table_type(),
                true,
                RuntimeOp::UnixTtyTable,
            ),
        ),
        (
            "tty_mode",
            sig(
                vec![
                    param("attrs", Type::Record(BTreeMap::new())),
                    param("mode", Type::Str),
                ],
                result(unix_tty_attrs_type()),
                true,
                RuntimeOp::UnixTtyMode,
            ),
        ),
        (
            "window_size",
            sig(
                vec![default_param("fd", Type::Int)],
                result(crate::records::unix_window_size_type()),
                false,
                RuntimeOp::UnixWindowSize,
            ),
        ),
        (
            "set_window_size",
            sig(
                vec![
                    param("rows", Type::Int),
                    param("cols", Type::Int),
                    default_param("xpixel", Type::Int),
                    default_param("ypixel", Type::Int),
                    default_param("fd", Type::Int),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::UnixSetWindowSize,
            ),
        ),
        (
            "foreground_group",
            sig(
                vec![default_param("fd", Type::Int)],
                result(Type::Int),
                false,
                RuntimeOp::UnixForegroundGroup,
            ),
        ),
        (
            "set_foreground_group",
            sig(
                vec![param("pgid", Type::Int), default_param("fd", Type::Int)],
                result(Type::Unit),
                false,
                RuntimeOp::UnixSetForegroundGroup,
            ),
        ),
        (
            "tty_session",
            sig(
                vec![default_param("fd", Type::Int)],
                result(Type::Int),
                false,
                RuntimeOp::UnixTtySession,
            ),
        ),
        (
            "read_utmp",
            sig(
                vec![default_param("path", Type::Path)],
                result(Type::List(Box::new(crate::records::unix_utmp_type()))),
                false,
                RuntimeOp::UnixReadUtmp,
            ),
        ),
        (
            "load_average",
            sig(
                Vec::new(),
                result(crate::records::unix_load_average_type()),
                false,
                RuntimeOp::UnixLoadAverage,
            ),
        ),
        (
            "kill_all",
            sig(
                vec![param("name", Type::Str), default_param("signal", Type::Str)],
                result(unix_kill_all_result_type()),
                false,
                RuntimeOp::UnixKillAll,
            ),
        ),
    ])
}

pub(in crate::signature) fn process_command_environment_type() -> Type {
    Type::Union(vec![Type::Record(BTreeMap::new()), Type::Map(Box::new(Type::Str), Box::new(Type::Bytes))])
}

fn process_module() -> ModuleSig {
    module_sig(vec![
        (
            "list",
            sig(
                Vec::new(),
                result(Type::Stream(Box::new(process_entry_type()))),
                false,
                RuntimeOp::ProcessList,
            ),
        ),
        (
            "threads",
            sig(
                Vec::new(),
                result(Type::Stream(Box::new(process_thread_type()))),
                false,
                RuntimeOp::ProcessThreads,
            ),
        ),
        (
            "threads",
            sig(
                vec![param("pid", Type::Int)],
                result(Type::Stream(Box::new(process_thread_type()))),
                false,
                RuntimeOp::ProcessThreads,
            ),
        ),
        (
            "current_pid",
            sig(
                Vec::new(),
                result(Type::Int),
                false,
                RuntimeOp::ProcessCurrentPid,
            ),
        ),
        (
            "script_path",
            sig(
                Vec::new(),
                result(Type::Path),
                false,
                RuntimeOp::ProcessScriptPath,
            ),
        ),
        (
            "stats",
            sig(
                vec![param("pid", Type::Int)],
                result(process_stats_type()),
                false,
                RuntimeOp::ProcessStats,
            ),
        ),
        (
            "which",
            sig(
                vec![param("name", Type::Str)],
                result(Type::Path),
                false,
                RuntimeOp::ProcessWhich,
            ),
        ),
        (
            "which",
            sig(
                vec![param("name", Type::Path)],
                result(Type::Path),
                false,
                RuntimeOp::ProcessWhich,
            ),
        ),
        (
            "port",
            sig(
                vec![param("port", Type::Int)],
                result(Type::Stream(Box::new(process_port_type()))),
                false,
                RuntimeOp::ProcessPort,
            ),
        ),
        (
            "ports",
            sig(
                Vec::new(),
                result(Type::Stream(Box::new(process_port_type()))),
                false,
                RuntimeOp::ProcessPorts,
            ),
        ),
        (
            "ports",
            sig(
                vec![param("pid", Type::Int)],
                result(Type::Stream(Box::new(process_port_type()))),
                false,
                RuntimeOp::ProcessPortsForPid,
            ),
        ),
        (
            "signal",
            sig(
                vec![param("signal", Type::Str)],
                result(signal_record_type()),
                false,
                RuntimeOp::ProcessSignal,
            ),
        ),
        (
            "kill",
            sig(
                vec![param("pid", Type::Int), default_param("signal", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::ProcessKill,
            ),
        ),
        (
            "argv_words",
            script_sig(
                vec![param("text", Type::Str)],
                result(Type::List(Box::new(Type::Str))),
                true,
                RuntimeOp::ProcessArgvWords,
                "process",
                "argv_words",
            ),
        ),
        (
            "command_argv",
            sig(
                vec![
                    param("target", Type::Str),
                    param("argv", Type::List(Box::new(Type::Str))),
                    default_param("cwd", Type::Path),
                    default_param("env", process_command_environment_type()),
                    default_param("stdin", Type::Path),
                    default_param("stdout", Type::Path),
                    default_param("stderr", Type::Path),
                    default_param("stdout_append", Type::Bool),
                    default_param("stderr_append", Type::Bool),
                    default_param("timeout", Type::Duration),
                    default_param("detach", Type::Bool),
                    default_param("new_session", Type::Bool),
                    default_param("ignore_hup", Type::Bool),
                    default_param("cpu_max", Type::Int),
                    default_param("accept", Type::List(Box::new(Type::Int))),
                    default_param("same_group", Type::Bool),
                    default_param("env_clear", Type::Bool),
                ],
                Type::Command,
                true,
                RuntimeOp::ProcessCommandArgv,
            ),
        ),
        (
            "command_argv",
            sig(
                vec![
                    param("target", Type::Str),
                    param("argv", Type::List(Box::new(Type::Path))),
                    default_param("cwd", Type::Path),
                    default_param("env", process_command_environment_type()),
                    default_param("stdin", Type::Path),
                    default_param("stdout", Type::Path),
                    default_param("stderr", Type::Path),
                    default_param("stdout_append", Type::Bool),
                    default_param("stderr_append", Type::Bool),
                    default_param("timeout", Type::Duration),
                    default_param("detach", Type::Bool),
                    default_param("new_session", Type::Bool),
                    default_param("ignore_hup", Type::Bool),
                    default_param("cpu_max", Type::Int),
                    default_param("accept", Type::List(Box::new(Type::Int))),
                    default_param("same_group", Type::Bool),
                    default_param("env_clear", Type::Bool),
                ],
                Type::Command,
                true,
                RuntimeOp::ProcessCommandArgv,
            ),
        ),
        (
            "command_argv",
            sig(
                vec![
                    param("target", Type::Path),
                    param("argv", Type::List(Box::new(Type::Str))),
                    default_param("cwd", Type::Path),
                    default_param("env", process_command_environment_type()),
                    default_param("stdin", Type::Path),
                    default_param("stdout", Type::Path),
                    default_param("stderr", Type::Path),
                    default_param("stdout_append", Type::Bool),
                    default_param("stderr_append", Type::Bool),
                    default_param("timeout", Type::Duration),
                    default_param("detach", Type::Bool),
                    default_param("new_session", Type::Bool),
                    default_param("ignore_hup", Type::Bool),
                    default_param("cpu_max", Type::Int),
                    default_param("accept", Type::List(Box::new(Type::Int))),
                    default_param("same_group", Type::Bool),
                    default_param("env_clear", Type::Bool),
                ],
                Type::Command,
                true,
                RuntimeOp::ProcessCommandArgv,
            ),
        ),
        (
            "command_argv",
            sig(
                vec![
                    param("target", Type::Path),
                    param("argv", Type::List(Box::new(Type::Path))),
                    default_param("cwd", Type::Path),
                    default_param("env", process_command_environment_type()),
                    default_param("stdin", Type::Path),
                    default_param("stdout", Type::Path),
                    default_param("stderr", Type::Path),
                    default_param("stdout_append", Type::Bool),
                    default_param("stderr_append", Type::Bool),
                    default_param("timeout", Type::Duration),
                    default_param("detach", Type::Bool),
                    default_param("new_session", Type::Bool),
                    default_param("ignore_hup", Type::Bool),
                    default_param("cpu_max", Type::Int),
                    default_param("accept", Type::List(Box::new(Type::Int))),
                    default_param("same_group", Type::Bool),
                    default_param("env_clear", Type::Bool),
                ],
                Type::Command,
                true,
                RuntimeOp::ProcessCommandArgv,
            ),
        ),
        (
            "command_argv",
            sig(
                vec![
                    param("target", Type::Str),
                    param("argv", Type::List(Box::new(Type::Str))),
                    default_param("cwd", Type::Path),
                    default_param("env", process_command_environment_type()),
                    param("stdin", Type::Bytes),
                    default_param("stdout", Type::Path),
                    default_param("stderr", Type::Path),
                    default_param("stdout_append", Type::Bool),
                    default_param("stderr_append", Type::Bool),
                    default_param("timeout", Type::Duration),
                    default_param("detach", Type::Bool),
                    default_param("new_session", Type::Bool),
                    default_param("ignore_hup", Type::Bool),
                    default_param("cpu_max", Type::Int),
                    default_param("accept", Type::List(Box::new(Type::Int))),
                    default_param("same_group", Type::Bool),
                    default_param("env_clear", Type::Bool),
                ],
                Type::Command,
                true,
                RuntimeOp::ProcessCommandArgv,
            ),
        ),
        (
            "command_argv",
            sig(
                vec![
                    param("target", Type::Str),
                    param("argv", Type::List(Box::new(Type::Path))),
                    default_param("cwd", Type::Path),
                    default_param("env", process_command_environment_type()),
                    param("stdin", Type::Bytes),
                    default_param("stdout", Type::Path),
                    default_param("stderr", Type::Path),
                    default_param("stdout_append", Type::Bool),
                    default_param("stderr_append", Type::Bool),
                    default_param("timeout", Type::Duration),
                    default_param("detach", Type::Bool),
                    default_param("new_session", Type::Bool),
                    default_param("ignore_hup", Type::Bool),
                    default_param("cpu_max", Type::Int),
                    default_param("accept", Type::List(Box::new(Type::Int))),
                    default_param("same_group", Type::Bool),
                    default_param("env_clear", Type::Bool),
                ],
                Type::Command,
                true,
                RuntimeOp::ProcessCommandArgv,
            ),
        ),
        (
            "command_argv",
            sig(
                vec![
                    param("target", Type::Path),
                    param("argv", Type::List(Box::new(Type::Str))),
                    default_param("cwd", Type::Path),
                    default_param("env", process_command_environment_type()),
                    param("stdin", Type::Bytes),
                    default_param("stdout", Type::Path),
                    default_param("stderr", Type::Path),
                    default_param("stdout_append", Type::Bool),
                    default_param("stderr_append", Type::Bool),
                    default_param("timeout", Type::Duration),
                    default_param("detach", Type::Bool),
                    default_param("new_session", Type::Bool),
                    default_param("ignore_hup", Type::Bool),
                    default_param("cpu_max", Type::Int),
                    default_param("accept", Type::List(Box::new(Type::Int))),
                    default_param("same_group", Type::Bool),
                    default_param("env_clear", Type::Bool),
                ],
                Type::Command,
                true,
                RuntimeOp::ProcessCommandArgv,
            ),
        ),
        (
            "command_argv",
            sig(
                vec![
                    param("target", Type::Path),
                    param("argv", Type::List(Box::new(Type::Path))),
                    default_param("cwd", Type::Path),
                    default_param("env", process_command_environment_type()),
                    param("stdin", Type::Bytes),
                    default_param("stdout", Type::Path),
                    default_param("stderr", Type::Path),
                    default_param("stdout_append", Type::Bool),
                    default_param("stderr_append", Type::Bool),
                    default_param("timeout", Type::Duration),
                    default_param("detach", Type::Bool),
                    default_param("new_session", Type::Bool),
                    default_param("ignore_hup", Type::Bool),
                    default_param("cpu_max", Type::Int),
                    default_param("accept", Type::List(Box::new(Type::Int))),
                    default_param("same_group", Type::Bool),
                    default_param("env_clear", Type::Bool),
                ],
                Type::Command,
                true,
                RuntimeOp::ProcessCommandArgv,
            ),
        ),
        (
            "run",
            sig(
                vec![param("command", Type::Command), default_param("umask", Type::Int)],
                Type::Result(Box::new(Type::Status), Box::new(Type::ProcessError)),
                false,
                RuntimeOp::ProcessRun,
            ),
        ),
        (
            "capture",
            sig(
                vec![
                    param("command", Type::Command),
                    default_param("max_output", Type::Int),
                    default_param("address_space", Type::Optional(Box::new(Type::Int))),
                ],
                Type::Result(Box::new(process_capture_type()), Box::new(Type::ProcessError)),
                false,
                RuntimeOp::ProcessCapture,
            ),
        ),
        (
            "with_cgroup",
            sig(
                vec![param("command", Type::Command), param("path", Type::Path)],
                Type::Command,
                true,
                RuntimeOp::ProcessWithCgroup,
            ),
        ),
        (
            "with_confinement",
            sig(
                vec![
                    param("command", Type::Command),
                    labeled_param("read", Type::List(Box::new(Type::Path))),
                    labeled_param("write", Type::List(Box::new(Type::Path))),
                    labeled_param("tcp", Type::Bool),
                ],
                Type::Command,
                true,
                RuntimeOp::ProcessWithConfinement,
            ),
        ),
        (
            "with_credentials",
            sig(
                vec![
                    param("command", Type::Command),
                    labeled_param("uid", Type::Int),
                    labeled_param("gid", Type::Int),
                    labeled_param("groups", Type::List(Box::new(Type::Int))),
                ],
                result(Type::Command),
                true,
                RuntimeOp::ProcessWithCredentials,
            ),
        ),
        (
            "spawn",
            sig(
                vec![param("command", Type::Command), default_param("umask", Type::Int)],
                result(spawn_record_type()),
                false,
                RuntimeOp::ProcessSpawn,
            ),
        ),
        (
            "spawn_duplex",
            sig(
                vec![param("command", Type::Command), param("lifetime", Type::Duration)],
                Type::Result(Box::new(Type::ProcessHandle), Box::new(Type::ProcessError)),
                false,
                RuntimeOp::ProcessSpawnDuplex,
            ),
        ),
        (
            "wait_any",
            sig(
                vec![param("handles", Type::List(Box::new(Type::ProcessHandle)))],
                Type::Result(
                    Box::new(process_wait_any_type()),
                    Box::new(Type::ProcessError),
                ),
                false,
                RuntimeOp::ProcessWaitAny,
            ),
        ),
        (
            "wait_ready",
            sig(
                vec![param("handles", Type::List(Box::new(Type::ProcessHandle)))],
                Type::Result(
                    Box::new(Type::List(Box::new(process_wait_any_type()))),
                    Box::new(Type::ProcessError),
                ),
                false,
                RuntimeOp::ProcessWaitReady,
            ),
        ),
        (
            "wait_timeout",
            sig(
                vec![
                    param("handles", Type::List(Box::new(Type::ProcessHandle))),
                    param("timeout", Type::Duration),
                ],
                Type::Result(
                    Box::new(Type::Optional(Box::new(process_wait_any_type()))),
                    Box::new(Type::ProcessError),
                ),
                false,
                RuntimeOp::ProcessWaitTimeout,
            ),
        ),
        (
            "signals",
            sig(
                Vec::new(),
                Type::List(Box::new(signal_record_type())),
                true,
                RuntimeOp::ProcessSignals,
            ),
        ),
        (
            "parent_pid",
            sig(
                Vec::new(),
                result(Type::Int),
                false,
                RuntimeOp::ProcessParentPid,
            ),
        ),
        (
            "group_id",
            sig(
                vec![default_param("pid", Type::Int)],
                result(Type::Int),
                false,
                RuntimeOp::ProcessGroupId,
            ),
        ),
        (
            "set_group_id",
            sig(
                vec![param("pid", Type::Int), param("pgid", Type::Int)],
                result(Type::Unit),
                false,
                RuntimeOp::ProcessSetGroupId,
            ),
        ),
        (
            "session_id",
            sig(
                vec![default_param("pid", Type::Int)],
                result(Type::Int),
                false,
                RuntimeOp::ProcessSessionId,
            ),
        ),
        (
            "new_session",
            sig(
                Vec::new(),
                result(Type::Int),
                false,
                RuntimeOp::ProcessNewSession,
            ),
        ),
        (
            "kill_group",
            sig(
                vec![param("pgid", Type::Int), default_param("signal", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::ProcessKillGroup,
            ),
        ),
        (
            "priority",
            sig(
                vec![
                    default_param("pid", Type::Int),
                    default_param("which", Type::Str),
                ],
                result(Type::Int),
                false,
                RuntimeOp::ProcessPriority,
            ),
        ),
        (
            "set_priority",
            sig(
                vec![
                    param("pid", Type::Int),
                    param("value", Type::Int),
                    default_param("which", Type::Str),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::ProcessSetPriority,
            ),
        ),
        (
            "nice",
            sig(
                vec![param("increment", Type::Int)],
                result(Type::Int),
                false,
                RuntimeOp::ProcessNice,
            ),
        ),
        (
            "rlimit",
            sig(
                vec![
                    param("resource", Type::Str),
                    default_param("pid", Type::Int),
                ],
                result(crate::records::rlimit_type()),
                false,
                RuntimeOp::ProcessRlimit,
            ),
        ),
        (
            "rlimits",
            sig(
                vec![default_param("pid", Type::Int)],
                result(Type::List(Box::new(crate::records::rlimit_type()))),
                false,
                RuntimeOp::ProcessRlimits,
            ),
        ),
        (
            "set_rlimit",
            sig(
                vec![
                    param("resource", Type::Str),
                    default_param("soft", Type::Optional(Box::new(Type::Int))),
                    default_param("hard", Type::Optional(Box::new(Type::Int))),
                    default_param("pid", Type::Int),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::ProcessSetRlimit,
            ),
        ),
        (
            "affinity",
            sig(
                vec![default_param("pid", Type::Int)],
                result(Type::List(Box::new(Type::Int))),
                false,
                RuntimeOp::ProcessAffinity,
            ),
        ),
        (
            "set_affinity",
            sig(
                vec![
                    param("pid", Type::Int),
                    param("cpus", Type::List(Box::new(Type::Int))),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::ProcessSetAffinity,
            ),
        ),
        (
            "scheduler",
            sig(
                vec![default_param("pid", Type::Int)],
                result(crate::records::process_scheduler_type()),
                false,
                RuntimeOp::ProcessScheduler,
            ),
        ),
        (
            "set_scheduler",
            sig(
                vec![
                    param("pid", Type::Int),
                    param("policy", Type::Str),
                    default_param("priority", Type::Int),
                    default_param("reset_on_fork", Type::Bool),
                    default_param("runtime_ns", Type::Int),
                    default_param("deadline_ns", Type::Int),
                    default_param("period_ns", Type::Int),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::ProcessSetScheduler,
            ),
        ),
        (
            "scheduler_priorities",
            sig(
                vec![param("policy", Type::Str)],
                result(crate::records::process_scheduler_range_type()),
                false,
                RuntimeOp::ProcessSchedulerPriorities,
            ),
        ),
        (
            "io_priority",
            sig(
                vec![
                    default_param("who", Type::Int),
                    default_param("which", Type::Str),
                ],
                result(crate::records::process_io_priority_type()),
                false,
                RuntimeOp::ProcessIoPriority,
            ),
        ),
        (
            "set_io_priority",
            sig(
                vec![
                    param("who", Type::Int),
                    param("class", Type::Str),
                    default_param("level", Type::Int),
                    default_param("which", Type::Str),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::ProcessSetIoPriority,
            ),
        ),
        (
            "signal_action",
            sig(
                vec![param("signal", Type::Str)],
                result(Type::Str),
                false,
                RuntimeOp::ProcessSignalAction,
            ),
        ),
        (
            "set_signal_action",
            sig(
                vec![param("signal", Type::Str), param("action", Type::Str)],
                result(Type::Unit),
                false,
                RuntimeOp::ProcessSetSignalAction,
            ),
        ),
    ])
}

fn system_module() -> ModuleSig {
    let parsed = Type::Record(btree_map(vec![
        ("consumed", Type::Int), ("range_error", Type::Bool), ("order_key", Type::Str),
    ]));
    let formatted = Type::Record(btree_map(vec![
        ("consumed", Type::Int), ("range_error", Type::Bool), ("text", Type::Str),
    ]));
    let numeric = Type::Record(btree_map(vec![
        ("decimal_point", Type::Bytes), ("thousands_separator", Type::Bytes),
    ]));
    let time = Type::Record(btree_map(vec![
        ("abbreviated_months", Type::List(Box::new(Type::Bytes))),
    ]));
    module_sig(vec![
        ("parse_long_double", sig(vec![param("text", Type::Str)], result(parsed), true, RuntimeOp::NumericParseLongDouble)),
        ("format_long_double", sig(vec![param("text", Type::Str), param("conversion", Type::Str), default_param("precision", Type::Optional(Box::new(Type::Int))), default_param("alternate", Type::Bool)], result(formatted), true, RuntimeOp::NumericFormatLongDouble)),
        ("long_double_precision", sig(vec![], Type::Int, true, RuntimeOp::NumericLongDoublePrecision)),
        ("locale_numeric_info", sig(vec![param("name", Type::Str)], result(numeric), false, RuntimeOp::LocaleNumericInfo)),
        ("locale_time_info", sig(vec![param("name", Type::Str)], result(time), false, RuntimeOp::LocaleTimeInfo)),
        (
            "hostname",
            sig(
                Vec::new(),
                result(Type::Str),
                false,
                RuntimeOp::SystemHostname,
            ),
        ),
        (
            "uname",
            sig(
                Vec::new(),
                result(uname_record_type()),
                false,
                RuntimeOp::SystemUname,
            ),
        ),
        (
            "memory",
            sig(
                Vec::new(),
                result(system_memory_type()),
                false,
                RuntimeOp::SystemMemory,
            ),
        ),
        (
            "execution_units",
            sig(
                Vec::new(),
                result(system_execution_units_type()),
                false,
                RuntimeOp::SystemExecutionUnits,
            ),
        ),
        (
            "os_release",
            sig(
                Vec::new(),
                result(system_os_release_type()),
                false,
                RuntimeOp::SystemOsRelease,
            ),
        ),
    ])
}

#[cfg(feature = "native-tests")]
fn test_module() -> ModuleSig {
    let unknown = || Type::Any;
    let record = || Type::Record(BTreeMap::new());
    module_sig(vec![
        (
            "ok",
            sig(
                vec![
                    param("condition", Type::Bool),
                    default_param("message", Type::Str),
                ],
                Type::Result(
                    Box::new(Type::Unit),
                    Box::new(Type::ErrorFamily("AssertionError")),
                ),
                true,
                RuntimeOp::TestOk,
            ),
        ),
        (
            "eq",
            sig(
                vec![
                    param("left", unknown()),
                    param("right", unknown()),
                    default_param("message", Type::Str),
                ],
                Type::Result(
                    Box::new(Type::Unit),
                    Box::new(Type::ErrorFamily("AssertionError")),
                ),
                true,
                RuntimeOp::TestEq,
            ),
        ),
        (
            "ne",
            sig(
                vec![
                    param("left", unknown()),
                    param("right", unknown()),
                    default_param("message", Type::Str),
                ],
                Type::Result(
                    Box::new(Type::Unit),
                    Box::new(Type::ErrorFamily("AssertionError")),
                ),
                true,
                RuntimeOp::TestNe,
            ),
        ),
        (
            "error_kind",
            sig(
                vec![
                    param("value", unknown()),
                    param("kind", Type::Str),
                    default_param("message", Type::Str),
                ],
                result(Type::Unit),
                true,
                RuntimeOp::TestErrorKind,
            ),
        ),
        (
            "fail",
            sig(
                vec![default_param("message", Type::Str)],
                result(Type::Unit),
                true,
                RuntimeOp::TestFail,
            ),
        ),
        (
            "skip",
            sig(
                vec![default_param("message", Type::Str)],
                result(Type::Unit),
                true,
                RuntimeOp::TestSkip,
            ),
        ),
        (
            "timeout",
            sig(
                vec![
                    param("ctx", test_context_type()),
                    param("limit", Type::Duration),
                ],
                Type::Unit,
                false,
                RuntimeOp::TestTimeout,
            ),
        ),
        (
            "temp_path",
            sig(
                vec![
                    param("ctx", test_context_type()),
                    default_param("name", Type::Str),
                ],
                Type::Path,
                false,
                RuntimeOp::TestTempPath,
            ),
        ),
        (
            "temp_dir",
            sig(
                vec![
                    param("ctx", test_context_type()),
                    default_param("name", Type::Str),
                ],
                result(Type::Path),
                false,
                RuntimeOp::TestTempDir,
            ),
        ),
        (
            "temp_file",
            sig(
                vec![
                    param("ctx", test_context_type()),
                    default_param("name", Type::Str),
                    default_param("contents", Type::Bytes),
                ],
                result(Type::Path),
                false,
                RuntimeOp::TestTempFile,
            ),
        ),
        (
            "mock",
            sig(
                vec![
                    param("ctx", test_context_type()),
                    param("op", Type::Str),
                    param("matcher", record()),
                    param("result", unknown()),
                    default_param("times", Type::Int),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::TestMock,
            ),
        ),
        (
            "calls",
            sig(
                vec![
                    param("ctx", test_context_type()),
                    default_param("op", Type::Str),
                ],
                Type::List(Box::new(test_call_type())),
                false,
                RuntimeOp::TestCalls,
            ),
        ),
        (
            "linux_fake",
            sig(
                vec![
                    param("ctx", test_context_type()),
                    default_param("settings", record()),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::TestLinuxFake,
            ),
        ),
        (
            "unix_fake",
            sig(
                vec![
                    param("ctx", test_context_type()),
                    default_param("settings", record()),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::TestUnixFake,
            ),
        ),
        (
            "run_script",
            sig(
                vec![
                    param("ctx", test_context_type()),
                    param("source", Type::Str),
                    // Argv words: text and paths, as their bytes. The checker also
                    // takes a `List[Str]` or a `List[Path]` here.
                    default_param(
                        "args",
                        Type::List(Box::new(Type::Union(vec![Type::Str, Type::Path]))),
                    ),
                    default_param("env", Type::Record(BTreeMap::new())),
                    default_param("stdin", Type::Bytes),
                    default_param("name", Type::Str),
                ],
                result(test_script_output_type()),
                false,
                RuntimeOp::TestRunScript,
            ),
        ),
        (
            "run_xsh",
            sig(
                vec![
                    param("ctx", test_context_type()),
                    param("source", Type::Str),
                    default_param("xsh_args", Type::List(Box::new(Type::Str))),
                    default_param("script_args", Type::List(Box::new(Type::Str))),
                    default_param("env", Type::Record(BTreeMap::new())),
                    default_param("stdin", Type::Bytes),
                    default_param("name", Type::Str),
                ],
                result(test_script_output_type()),
                false,
                RuntimeOp::TestRunXsh,
            ),
        ),
        (
            "run_xsht_trace",
            sig(
                vec![
                    param("ctx", test_context_type()),
                    param("source", Type::Str),
                    default_param("trace_args", Type::List(Box::new(Type::Str))),
                    default_param("script_args", Type::List(Box::new(Type::Str))),
                    default_param("env", Type::Record(BTreeMap::new())),
                    default_param("stdin", Type::Bytes),
                    default_param("name", Type::Str),
                ],
                result(test_script_output_type()),
                false,
                RuntimeOp::TestRunXshtTrace,
            ),
        ),
        (
            "expect",
            // Most callers assert through the arguments and need nothing
            // from the output record, so the record may be dropped.
            super::ModuleFnSig {
                discardable: true,
                ..sig(
                    vec![
                        param("ctx", test_context_type()),
                        param("source", Type::Str),
                        param("status", Type::Int),
                        default_param("stderr", Type::List(Box::new(Type::Str))),
                        default_param("stdout", Type::List(Box::new(Type::Str))),
                        // Argv words: text and paths, as their bytes. The checker also
                        // takes a `List[Str]` or a `List[Path]` here.
                        default_param(
                            "args",
                            Type::List(Box::new(Type::Union(vec![Type::Str, Type::Path]))),
                        ),
                        default_param("env", Type::Record(BTreeMap::new())),
                        default_param("stdin", Type::Bytes),
                        default_param("name", Type::Str),
                    ],
                    result(test_script_output_type()),
                    false,
                    RuntimeOp::TestExpect,
                )
            },
        ),
    ])
}

fn template_module() -> ModuleSig {
    module_sig(vec![(
        "render",
        script_sig(
            vec![param("source", Type::Str), param("data", Type::Any)],
            result(Type::Str),
            true,
            RuntimeOp::TemplateRender,
            "template",
            "render",
        ),
    )])
}

fn time_module() -> ModuleSig {
    module_sig(vec![
        ("to_calendar", sig(vec![param("epoch_ns", Type::Int), default_param("utc", Type::Bool)], result(crate::records::time_calendar_type()), false, RuntimeOp::TimeToCalendar)),
        ("to_calendar_ms", sig(vec![param("epoch_ms", Type::Int), default_param("utc", Type::Bool)], result(crate::records::time_calendar_type()), false, RuntimeOp::TimeToCalendarMs)),

        ("now", sig(Vec::new(), Type::Int, false, RuntimeOp::TimeNow)),
        ("monotonic", sig(Vec::new(), result(Type::Int), false, RuntimeOp::TimeMonotonic)),
        ("boottime", sig(Vec::new(), result(Type::Int), false, RuntimeOp::TimeBoottime)),
        ("clock_resolution", sig(Vec::new(), result(Type::Int), false, RuntimeOp::TimeClockResolution)),
        ("format", sig(vec![param("epoch_ns", Type::Int), param("format", Type::Str), default_param("utc", Type::Bool)], result(Type::Str), false, RuntimeOp::TimeFormat)),
        ("format_ms", sig(vec![param("epoch_ms", Type::Int), param("format", Type::Str), default_param("utc", Type::Bool)], result(Type::Str), false, RuntimeOp::TimeFormatMs)),
        ("from_calendar", sig(vec![param("year", Type::Int), param("month", Type::Int), param("day", Type::Int), default_param("hour", Type::Int), default_param("minute", Type::Int), default_param("second", Type::Int), default_param("utc", Type::Bool), default_param("normalize", Type::Bool)], result(Type::Int), false, RuntimeOp::TimeFromCalendar)),
        (
            "sleep",
            sig(
                vec![param("duration", Type::Duration)],
                result(Type::Unit),
                false,
                RuntimeOp::TimeSleep,
            ),
        ),
        (
            "millis",
            sig(
                vec![param("ms", Type::Int)],
                Type::Duration,
                true,
                RuntimeOp::TimeMillis,
            ),
        ),
        (
            "seconds",
            sig(
                vec![param("seconds", Type::Int)],
                Type::Duration,
                true,
                RuntimeOp::TimeSeconds,
            ),
        ),
        (
            "measure",
            sig(
                vec![
                    param("command", Type::Command),
                    default_param("quiet", Type::Bool),
                ],
                result(measured_command_type()),
                false,
                RuntimeOp::TimeMeasure,
            ),
        ),
        (
            "duration_compact",
            sig(
                vec![param("seconds", Type::Int)],
                Type::Str,
                true,
                RuntimeOp::TimeDurationCompact,
            ),
        ),
    ])
}

fn tui_module() -> ModuleSig {
    // Escape-sequence producers execute as embedded XSH. Text width stays
    // native for its pinned Unicode data; `read_secret` owns terminal I/O.
    let escapes = [
        ("reset", RuntimeOp::TuiReset),
        ("bold", RuntimeOp::TuiBold),
        ("dim", RuntimeOp::TuiDim),
        ("red", RuntimeOp::TuiRed),
        ("green", RuntimeOp::TuiGreen),
        ("yellow", RuntimeOp::TuiYellow),
        ("blue", RuntimeOp::TuiBlue),
        ("magenta", RuntimeOp::TuiMagenta),
        ("cyan", RuntimeOp::TuiCyan),
        ("white", RuntimeOp::TuiWhite),
        ("gray", RuntimeOp::TuiGray),
        ("clear", RuntimeOp::TuiClear),
        ("home", RuntimeOp::TuiHome),
        ("erase_line", RuntimeOp::TuiEraseLine),
        ("hide_cursor", RuntimeOp::TuiHideCursor),
        ("show_cursor", RuntimeOp::TuiShowCursor),
    ];
    let mut entries = escapes
        .into_iter()
        .map(|(name, op)| {
            (
                name,
                script_sig(Vec::new(), Type::Str, true, op, "tui", name),
            )
        })
        .collect::<Vec<_>>();
    entries.push((
        "left_pad",
        sig(
            vec![param("text", Type::Str), param("width", Type::Int)],
            Type::Str,
            true,
            RuntimeOp::TuiLeftPad,
        ),
    ));
    entries.push((
        "right_pad",
        sig(
            vec![param("text", Type::Str), param("width", Type::Int)],
            Type::Str,
            true,
            RuntimeOp::TuiRightPad,
        ),
    ));
    entries.extend([
        (
            "cell_width",
            sig(
                vec![param("text", Type::Str)],
                Type::Int,
                true,
                RuntimeOp::TuiCellWidth,
            ),
        ),
        (
            "cell_clip",
            sig(
                vec![param("text", Type::Str), param("width", Type::Int)],
                Type::Str,
                true,
                RuntimeOp::TuiCellClip,
            ),
        ),
        (
            "cell_slice",
            sig(
                vec![
                    param("text", Type::Str),
                    param("start", Type::Int),
                    param("width", Type::Int),
                ],
                Type::Str,
                true,
                RuntimeOp::TuiCellSlice,
            ),
        ),
        (
            "cell_left_pad",
            sig(
                vec![param("text", Type::Str), param("width", Type::Int)],
                Type::Str,
                true,
                RuntimeOp::TuiCellLeftPad,
            ),
        ),
        (
            "cell_right_pad",
            sig(
                vec![param("text", Type::Str), param("width", Type::Int)],
                Type::Str,
                true,
                RuntimeOp::TuiCellRightPad,
            ),
        ),
        (
            "safe_single_line",
            sig(
                vec![param("text", Type::Str)],
                Type::Str,
                true,
                RuntimeOp::TuiSafeSingleLine,
            ),
        ),
    ]);
    entries.push((
        "read_secret",
        sig(
            vec![param("prompt", Type::Str)],
            result(Type::Str),
            false,
            RuntimeOp::TuiReadSecret,
        ),
    ));
    module_sig(entries)
}

fn user_module() -> ModuleSig {
    module_sig(vec![
        (
            "groups",
            sig(vec![param("name", Type::Str),
                default_param("primary_gid", Type::Optional(Box::new(Type::Int)))],
                result(Type::List(Box::new(Type::Int))), false, RuntimeOp::UserGroups),
        ),
        (
            "current",
            sig(
                Vec::new(),
                result(user_record_type()),
                false,
                RuntimeOp::UserCurrent,
            ),
        ),
        (
            "lookup",
            sig(
                vec![param("name", Type::Str)],
                result(user_record_type()),
                false,
                RuntimeOp::UserLookup,
            ),
        ),
        (
            "by_uid",
            sig(
                vec![param("uid", Type::Int)],
                result(user_record_type()),
                false,
                RuntimeOp::UserByUid,
            ),
        ),
        (
            "add",
            sig(
                vec![
                    param("name", Type::Str),
                    default_param("uid", Type::Int),
                    default_param("gid", Type::Int),
                    default_param("home", Type::Path),
                    default_param("shell", Type::Path),
                    default_param("gecos", Type::Str),
                ],
                result(user_record_type()),
                false,
                RuntimeOp::UserAdd,
            ),
        ),
        (
            "remove",
            sig(
                vec![
                    param("name", Type::Str),
                    default_param("remove_home", Type::Bool),
                ],
                result(Type::Unit),
                false,
                RuntimeOp::UserRemove,
            ),
        ),
    ])
}

fn utils_module() -> ModuleSig {
    module_sig(vec![(
        "cache",
        sig(
            vec![
                param("fn", Type::Any),
                default_param("args", Type::List(Box::new(Type::Any))),
            ],
            Type::Any,
            false,
            RuntimeOp::UtilsCache,
        ),
    )])
}
pub fn record_docs(name: &str) -> ApiDocs {
    let doc =
        record_doc(name).unwrap_or_else(|| panic!("missing record documentation for '{name}'"));
    ApiDocs {
        summary: doc.summary.to_string(),
        contract: doc.contract.to_string(),
        example: crate::examples::source(&format!("record.{name}")),
        tags: {
            let mut tags = Vec::new();
            let record_name = name.to_ascii_lowercase();
            for tag in std::iter::once("record")
                .chain(std::iter::once(record_name.as_str()))
                .chain(doc.tags.iter().copied())
            {
                if !tags.iter().any(|existing| existing == tag) {
                    tags.push(tag.to_string());
                }
            }
            tags
        },
    }
}

#[derive(Clone, Copy)]
struct RecordDoc {
    summary: &'static str,
    contract: &'static str,
    tags: &'static [&'static str],
}

fn record_doc(name: &str) -> Option<RecordDoc> {
    let doc: (&'static str, &'static str, &'static [&'static str]) = match name {
        "ArchiveEntry" => (
            "Describes one archive member.",
            "The path and link_name hold the raw archive bytes; the path is an archive-relative member name, not an unrestricted host path. A field the format does not store is null, never zero: size, mode, modified (seconds since the epoch), uid, gid and the device numbers. kind is an archive.EntryKind; Other marks an entry this build cannot classify.",
            &["archive", "path", "record"],
        ),
        "YamlSourceNode" => (
            "Describes one YAML source occurrence using YamlNode coordinates and child indexes.",
            "Definitions carry an optional anchor name and expanded tag. An alias has kind alias, its name in text, empty style and its definition index in target. Other targets are null.",
            &["yaml", "text", "record"],
        ),
        "YamlNode" => (
            "Describes a scalar, sequence or mapping in a composed YAML document.",
            "line and column are one-based character coordinates. end_line and end_column are exclusive. Scalars have decoded text and plain, single, double, literal or folded style. Collections have block or flow style and empty text. Sequence items and mapping entries (key and value) index the document. Unused lists are empty.",
            &["yaml", "text", "record"],
        ),
        "DiffResult" => (
            "Summarizes a generated unified diff.",
            "The counts describe the returned diff text and do not imply that a patch was applied.",
            &["diff", "text", "record"],
        ),
        "DnsHost" => (
            "Describes one resolved DNS host address.",
            "The address is resolver output at lookup time and may become stale immediately.",
            &["dns", "net", "host-state"],
        ),
        "DnsLookup" => (
            "Describes one DNS record answer.",
            "Record type, value, and TTL come from the resolver boundary and are not independently authenticated by the record.",
            &["dns", "net", "record"],
        ),
        "ElfDynamicTag" => (
            "Describes one ELF dynamic-section tag.",
            "The tag is parsed metadata from an input file; inspecting it does not load or execute the object.",
            &["elf", "binary", "record"],
        ),
        "ElfInfo" => (
            "Describes ELF headers and dynamic dependencies.",
            "Fields reflect the inspected bytes and malformed binaries remain errors before this record is returned.",
            &["elf", "binary", "record"],
        ),
        "EnvEntry" => (
            "Describes one environment variable entry.",
            "The raw and decoded forms preserve the distinction between host bytes and UTF-8 text.",
            &["env", "configuration", "record"],
        ),
        "EnvRawEntry" => (
            "Describes one environment variable entry as host bytes.",
            "Neither the name nor the value is required to be UTF-8, so the entry reports exactly what the host holds.",
            &["env", "configuration", "bytes", "record"],
        ),
        "EnvPathEntry" => (
            "Describes one component of an environment path list.",
            "An empty component is retained as data because it can have path-search meaning.",
            &["env", "path", "record"],
        ),
        "FsCopyTreeResult" => (
            "Reports files and directories copied by a tree operation.",
            "Counts describe completed host operations and do not by themselves guarantee a complete source snapshot.",
            &["filesystem", "copy", "record"],
        ),
        "FsEntry" => (
            "Describes one filesystem directory entry and its metadata.",
            "Metadata is a host snapshot; permission and timestamp fields can change after the record is read. name and ext are lossy text views; name_bytes preserves the raw filename bytes.",
            &["filesystem", "metadata", "record"],
        ),
        "FsCopyFileResult" => (
            "Reports how fs.copy_file moved bytes into the destination.",
            "method names the strongest mechanism used (clone, copy_file_range, read_write); hole_bytes counts source bytes left as holes in the destination. destination_replaced is true only when force successfully unlinked and reopened an existing destination; it is false for initial creation and ordinary overwrite, regardless of inode reuse. reflink_error retains the failed automatic clone attempt; offload_error retains the first failed copy_file_range attempt. Both are nullable Error values with the actual host errno and are null when the mechanism was skipped or had no failed attempt.",
            &["filesystem", "copy", "record"],
        ),
        "FsDataRange" => (
            "Describes one run of allocated data in a file.",
            "Offsets and lengths are a point-in-time view; a concurrent writer can fill holes or extend the file after the read.",
            &["filesystem", "sparse", "record"],
        ),
        "FsStat" => (
            "Describes complete stat(2) or lstat(2) metadata for one path.",
            "Times are nanoseconds since the Unix epoch; birth_ns is null where the filesystem reports none; dev and ino identify a file and its hard links; mode includes the file-type bits.",
            &["filesystem", "metadata", "record"],
        ),
        "FsStatvfs" => (
            "Reports raw statvfs(3) counters for the filesystem holding a path.",
            "Block counts are in fragment_size units; type_magic is the statfs f_type value on Linux and null elsewhere.",
            &["filesystem", "capacity", "record"],
        ),
        "FsFilesystemStats" => (
            "Reports capacity statistics for a filesystem.",
            "Values are a point-in-time host observation and must not be used as a reservation without a separate operation.",
            &["filesystem", "capacity", "record"],
        ),
        "FsMount" => (
            "Describes one mounted filesystem.",
            "Mount data is a host-global snapshot and does not grant permission to mutate the mount.",
            &["filesystem", "mount", "host-state"],
        ),
        "FsRemoveManifestResult" => (
            "Reports paths removed by a manifest operation.",
            "The record describes constrained manifest removals and does not authorize a later unrestricted deletion.",
            &["filesystem", "remove", "record"],
        ),
        "FsRootChildrenResult" => (
            "Describes one bounded directory enumeration beneath a rooted filesystem capability.",
            "The result separates empty success from absent, denied, failed, and truncated listings while retaining any observed child paths.",
            &["filesystem", "rooted", "enumeration", "observation"],
        ),
        "FsRootReadResult" => (
            "Describes a bounded read beneath a rooted filesystem capability.",
            "State, errno, and error kind preserve missing, denied, truncated, and failed reads without parsing diagnostic text.",
            &["filesystem", "rooted", "read", "observation"],
        ),
        "FsRootRegularRead" => (
            "Describes one bounded regular-file read beneath a rooted filesystem capability.",
            "Data and metadata come from the same opened descriptor: symlinks are refused in every component, non-regular entries and files larger than max_bytes fail, and dev with ino identify the object that was actually read.",
            &["filesystem", "rooted", "read", "observation"],
        ),
        "FsRootReadlinkResult" => (
            "Describes a symlink target observation beneath a rooted filesystem capability.",
            "The target remains a lossless Path; state, errno, and error kind distinguish missing, denied, and failed link reads.",
            &["filesystem", "rooted", "symlink", "observation"],
        ),
        "FsRootFilesystemStats" => (
            "Describes filesystem capacity observed through a rooted directory capability.",
            "Byte totals are exact when state is observed; range failures remain explicit when the kernel counters do not fit the signed integer model.",
            &["filesystem", "rooted", "capacity", "observation"],
        ),
        "Group" => (
            "Describes a Unix group account.",
            "The record is a host identity snapshot and does not itself confer group membership or privilege.",
            &["group", "identity", "record"],
        ),
        "LinuxBlockDevice" => (
            "Describes one Linux block device.",
            "Device metadata is host-global and may require privilege to inspect or act upon.",
            &["linux", "device", "record"],
        ),
        "LinuxDiskUsage" => (
            "Reports Linux filesystem disk usage.",
            "The values are a point-in-time kernel/filesystem observation rather than a reservation.",
            &["linux", "filesystem", "record"],
        ),
        "LinuxFileAttrs" => (
            "Describes Linux extended file attributes.",
            "Attributes belong to host filesystem state and may require privilege to read or change.",
            &["linux", "filesystem", "record"],
        ),
        "LinuxNetConstants" => (
            "Names the Linux socket, option, netlink, and ioctl numbers the socket primitives take.",
            "Every field is an Int. Values are the generic kernel ABI shared by x86-64 and AArch64; IFREQ_SIZE and ARPREQ_SIZE give the byte size of the fixed ioctl request structures.",
            &["linux", "network", "constants"],
        ),
        "LinuxSocketAddress" => (
            "Describes one socket address: a typed form plus the raw sockaddr bytes.",
            "family is unspec, inet, inet6, unix, netlink, packet, or the decimal address family number. For netlink, port is the port id and scope_id the group mask; for unix, address is the path and a leading @ names an abstract socket. raw always carries the kernel sockaddr, so families without a typed form stay readable.",
            &["linux", "network", "socket", "record"],
        ),
        "LinuxAcceptedSocket" => (
            "Holds a connection accepted from a listening socket.",
            "fd is a new descriptor the script owns and must close; peer is the remote address.",
            &["linux", "network", "socket", "record"],
        ),
        "LinuxControlMessage" => (
            "Carries one ancillary (control) message received with a datagram.",
            "level and type are the cmsg level and type; data is the unparsed payload, whose layout the script decodes (for example IP_TTL, IP_TOS, or the IP_RECVERR extended error).",
            &["linux", "network", "socket", "record"],
        ),
        "LinuxReceivedMessage" => (
            "Holds one received datagram or stream chunk with its sender and ancillary data.",
            "size is the real datagram length (equal to the length of data on a stream, and 0 for an empty datagram); address is the sender (family unspec on connected stream sockets); flags are the msg_flags the kernel set, such as MSG_TRUNC, MSG_CTRUNC, and MSG_ERRQUEUE; rights_closed counts the SCM_RIGHTS descriptors recvfrom closed under rights \"close\".",
            &["linux", "network", "socket", "record"],
        ),
        "LinuxNetlinkMessage" => (
            "Holds one netlink message with its header fields parsed.",
            "payload is every byte after the 16-byte header, so protocol structures and attributes stay with the script.",
            &["linux", "network", "netlink", "record"],
        ),
        "LinuxNetlinkAck" => (
            "Holds the kernel's acknowledgement of one route-netlink request.",
            "errno is zero when the kernel applied the request and otherwise the positive error number it refused with, so a refusal is data; request_type, sequence, and port_id echo the request the kernel answered, as the call assigned them.",
            &["linux", "network", "netlink", "record"],
        ),
        "LinuxNetlinkAttribute" => (
            "Preserves one raw route-netlink attribute, including its type flags and payload bytes.",
            "Unknown attributes remain available as bytes so newer kernel fields do not invalidate the surrounding snapshot.",
            &["linux", "network", "netlink", "record"],
        ),
        "LinuxNetworkAddress" => (
            "Describes one interface address reported by route netlink.",
            "Interface indices are scoped to the current network namespace and may change after link recreation.",
            &["linux", "network", "netlink", "record"],
        ),
        "LinuxNetworkIssue" => (
            "Describes one route-netlink object that could not be decoded while sibling objects remained available.",
            "The issue identifies the object family and bounded parser reason without copying untrusted kernel payloads into the message.",
            &["linux", "network", "issue", "record"],
        ),
        "LinuxNetworkLink" => (
            "Describes one link reported by route netlink, including raw attributes and counters when available.",
            "The record is scoped to the current network namespace; interface indices are not stable across recreation.",
            &["linux", "network", "netlink", "record"],
        ),
        "LinuxNetworkNexthop" => (
            "Describes one nexthop in a multipath route.",
            "The nexthop is a route snapshot and its interface index is scoped to the current network namespace.",
            &["linux", "network", "netlink", "record"],
        ),
        "LinuxNetworkRoute" => (
            "Describes one route-netlink route with table, protocol, scope, and multipath data.",
            "The record preserves raw attributes and does not imply that a route remains installed after collection.",
            &["linux", "network", "netlink", "record"],
        ),
        "LinuxNetworkRule" => (
            "Describes one policy-routing rule reported by route netlink.",
            "Rule actions remain numeric so kernel additions are not mistaken for invalid data.",
            &["linux", "network", "netlink", "record"],
        ),
        "LinuxNetworkDump" => (
            "Groups one bounded route-netlink snapshot of links, addresses, routes, and policy rules.",
            "The lists are point-in-time host state and individual malformed objects are recorded in the issues list.",
            &["linux", "network", "netlink", "snapshot"],
        ),
        "LinuxLoopDevice" => (
            "Describes one Linux loop device.",
            "An attached loop resource remains host-owned until an explicit detach operation releases it.",
            &["linux", "loop", "ownership"],
        ),
        "LinuxMemInfo" => (
            "Reports Linux memory counters.",
            "Counters are a point-in-time kernel observation and can change between fields or calls.",
            &["linux", "memory", "host-state"],
        ),
        "LinuxSystemVSemaphoreElement" => (
            "Reports one System V semaphore element's value, wait counts, and last-operation PID.",
            "value is GETVAL, waiting_for_increase is GETNCNT, waiting_for_zero is GETZCNT, and pid is GETPID. Each field is a separate semctl observation of the selected element; concurrent operations can change state between calls.",
            &["linux", "ipc", "semaphore", "record"],
        ),
        "LinuxBlkid" => (
            "Describes Linux block-device identification data.",
            "Identification fields come from the device probe and must not be treated as a write authorization.",
            &["linux", "device", "inspection"],
        ),
        "LinuxFsck" => (
            "Reports a Linux filesystem check result.",
            "Exit/status fields remain data; a check result does not imply that repair was performed.",
            &["linux", "filesystem", "status-data"],
        ),
        "LinuxSample" | "LinuxCpuSample" | "LinuxDiskSample" | "LinuxProcessSample" => (
            "Linux counters from a bounded host snapshot.",
            "Counters are read from several files; PID and start_ticks identify a process across snapshots.",
            &["linux", "sampling"],
        ),
        "LinuxModulePlan" => ("One resolved kernel module operation.", "Planning reads module indexes and configuration without executing commands or loading modules.", &["linux", "kernel"]),
        "LinuxSgIo" | "LinuxAtaResult" | "LinuxAtaSmartStatus" | "LinuxNvmeCommand"
        | "LinuxStorageCandidate" => super::linux_storage::record_doc(name),
        "LinuxBlockdevInfo" => ("Block device dimensions and read-only state.", "Values reflect device state at query time.", &["linux", "device"]),
        "LinuxPrivileges" => ("The privilege state of the calling thread.", "Capability sets are ascending capability numbers; bounding and ambient cover every capability the kernel defines. securebits names the flags that are set, parent_death_signal is 0 when none is requested, and last_capability is the highest capability number this kernel defines.", &["linux", "privileges", "host-state"]),
        "LinuxNamespace" => (
            "Describes one namespace and the lowest-numbered process holding it.",
            "The record is a point-in-time observation of processes the caller may inspect; ns is the inode that identifies the namespace.",
            &["linux", "namespace", "record"],
        ),
        "LinuxModinfo" => (
            "Describes Linux kernel-module metadata.",
            "The record is inspection data and does not load the named module.",
            &["linux", "kernel", "inspection"],
        ),
        "LinuxModule" => (
            "Describes one loaded Linux kernel module.",
            "The record reflects host kernel state at query time and may disappear before a later operation.",
            &["linux", "kernel", "host-state"],
        ),
        "LinuxModuleParam" => (
            "Describes one Linux kernel-module parameter.",
            "Parameter values are host metadata and changing them requires an explicit privileged operation.",
            &["linux", "kernel", "configuration"],
        ),
        "LinuxOpenFile" => (
            "Describes one open file held by a Linux process.",
            "The record is a point-in-time process snapshot and does not keep the file descriptor alive.",
            &["linux", "process", "filesystem"],
        ),
        "LinuxPartition" => (
            "Describes one Linux partition.",
            "Partition data is storage metadata; changing it requires a separate explicit destructive operation.",
            &["linux", "storage", "record"],
        ),
        "LinuxPartitionTable" => (
            "Describes a Linux partition table.",
            "The record is a complete inspection snapshot and is not itself a request to write storage.",
            &["linux", "storage", "record"],
        ),
        "LinuxRfkill" => (
            "Describes Linux radio-block state.",
            "The state is host device policy and can change outside the current script.",
            &["linux", "rfkill", "host-state"],
        ),
        "LinuxUevent" => (
            "Describes one Linux device uevent.",
            "The record is an event snapshot from the host kernel stream and is not replayable by construction.",
            &["linux", "device", "streaming"],
        ),
        "TimeCalendar" => ("Calendar fields for a Unix timestamp.", "weekday uses Sunday zero; nanosecond is the fractional timestamp part and offset_seconds is the local UTC offset.", &["time", "calendar"]),
        "MeasuredCommand" => (
            "Reports status and elapsed time for a measured command.",
            "Timing is additional data; the command retains its normal process status and error distinction.",
            &["time", "process", "status-data"],
        ),
        "MimeInfo" => (
            "Describes a MIME type lookup result.",
            "The record is derived from a media-type database or path spelling and does not verify file contents.",
            &["mime", "lookup", "record"],
        ),
        "MimeParse" => (
            "Describes parsed media-type components.",
            "Fields reflect validated media-type syntax; malformed input never becomes a partial trusted record.",
            &["mime", "parsing", "record"],
        ),
        "NetHeader" => (
            "Describes one HTTP header.",
            "Header names and values remain protocol text; callers must apply any application-specific trust or duplicate policy.",
            &["net", "http", "record"],
        ),
        "NetPool" => (
            "Represents an evaluator-owned HTTP connection pool.",
            "Pool ownership and cleanup stay with the evaluator session; close it explicitly when the workflow ends.",
            &["net", "http", "ownership"],
        ),
        "NetResponse" => (
            "Describes one structured HTTP response.",
            "Status, headers, and body are separate data; a non-success status is not silently converted into a transport error. url is the URL the request was submitted with, effective_url is the URL the response came from after redirects were followed, and redirect_count is how many were followed. truncated is true only when a request with truncate_body: true received a body longer than max_body_bytes, and body then holds the first max_body_bytes of it; it is false for every other response.",
            &["net", "http", "status-data"],
        ),
        "PatchResult" => (
            "Reports files changed by a rooted patch.",
            "The result describes a patch applied below the supplied root; it is not an authorization to write outside that root.",
            &["patch", "rooted", "record"],
        ),
        "ProcessEntry" => (
            "Describes one process-table entry.",
            "The record is a point-in-time host snapshot and the process may exit before any later action.",
            &["process", "inspection", "record"],
        ),
        "ProcessPort" => (
            "Describes one process-owned network port.",
            "Listener data is observational and can change independently of the record after enumeration.",
            &["process", "network", "record"],
        ),
        "ProcessThread" => (
            "Describes one thread belonging to a process.",
            "Thread data is a host snapshot and does not retain or synchronize with the thread.",
            &["process", "thread", "record"],
        ),
        "Rlimit" => (
            "Describes one resource limit of a process.",
            "soft and hard are null for unlimited; the limits are process-global state that child processes inherit.",
            &["process", "limits", "record"],
        ),
        "ProcessScheduler" => (
            "Describes the scheduler policy of one process.",
            "policy is other, fifo, rr, batch, idle, deadline, ext, or unknown; priority is the real-time priority (0 outside fifo and rr); runtime_ns is the time slice of other and batch, and runtime_ns, deadline_ns, and period_ns are the reservation of deadline and 0 otherwise.",
            &["process", "scheduler", "record"],
        ),
        "ProcessSchedulerRange" => (
            "Describes the priorities a scheduler policy accepts.",
            "min and max are inclusive; the policies without priorities report 0 for both.",
            &["process", "scheduler", "record"],
        ),
        "ProcessIoPriority" => (
            "Describes the I/O scheduling class and level of a process.",
            "class is none, realtime, best-effort, idle, or unknown; level is 0 to 7 for realtime and best-effort and is 0 otherwise, though the kernel stores whatever was set.",
            &["process", "io", "record"],
        ),
        "UnixTtyFlag" => (
            "Describes one named terminal mode flag of the termios tables.",
            "field names the UnixTtyAttrs word it lives in; a flag is on when the word masked by mask equals value, so single-bit flags have mask equal to value and delay or size groups share a mask; sane marks the flags the sane mode turns on.",
            &["unix", "tty", "record"],
        ),
        "UnixTtyChar" => (
            "Describes one named terminal control character slot.",
            "index is the position in UnixTtyAttrs.control_chars; sane is the value the sane mode assigns, and 0 means the character is disabled (min and time are counts, not characters).",
            &["unix", "tty", "record"],
        ),
        "UnixTtyTable" => (
            "Lists the terminal flags, control characters, and baud rates the host knows by name.",
            "The table is the host's termios vocabulary as stty spells it; entries a platform lacks are absent, so scripts must treat a missing name as unsupported.",
            &["unix", "tty", "record"],
        ),
        "UnixWindowSize" => (
            "Describes a terminal's window size.",
            "A size of 0 means the terminal has not been told; pixel sizes are usually 0.",
            &["unix", "tty", "record"],
        ),
        "UnixPty" => (
            "Describes a pseudo-terminal pair opened by unix.open_pty.",
            "master and replica are bare descriptor numbers the script must close with unix.close_fd; name is the replica's device path and works as an stty --file target while the master stays open.",
            &["unix", "tty", "record"],
        ),
        "UnixUtmp" => (
            "Describes one record of a utmp or wtmp file.",
            "kind names the record type (boot_time, user_process, dead_process, and so on); times are the record's 32-bit seconds and microseconds; strings stop at their first NUL.",
            &["unix", "sessions", "record"],
        ),
        "UnixLoadAverage" => (
            "Reports the system load averages over one, five, and fifteen minutes.",
            "The values are a point-in-time host observation.",
            &["unix", "system", "record"],
        ),
        "Signal" => (
            "Describes a Unix signal value.",
            "The numeric signal is host protocol data; sending it is a separate explicit process operation.",
            &["process", "signal", "record"],
        ),
        "Spawn" => (
            "Represents an owned spawned process.",
            "The handle lifecycle must end through wait, cancel, detach, or transfer; dropping ownership has cleanup semantics.",
            &["process", "ownership", "handle"],
        ),
        "SystemMemory" => (
            "Reports host memory totals and availability.",
            "The values are a point-in-time observation and are not a reservation or allocation guarantee.",
            &["system", "memory", "host-state"],
        ),
        "SystemExecutionUnits" => (
            "Reports host page size and process clock-tick rate.",
            "Use these values for exact conversions of procfs page and tick counters instead of assuming common defaults.",
            &["system", "process", "units", "record"],
        ),
        "SystemOsRelease" => (
            "Describes host operating-system release metadata.",
            "Fields come from host release files and missing metadata remains an error rather than an invented value.",
            &["system", "os", "record"],
        ),
        "TestCall" => (
            "Describes one recorded native-test mock call.",
            "The call record belongs to the mock scope and is evidence for assertions, not a live host handle.",
            &["test", "mock", "record"],
        ),
        "TestContext" => (
            "Carries native-test resources and assertion context.",
            "The context is owned by one native test invocation and must not escape that test's lifecycle. Its fields are `name` (the test's name), `file` (the test file), `temp_root` (the test's temporary directory, removed after the test), `core_dir` (the directory two levels above the test file) and `xsh_bin` (the xsh binary the harness runs).",
            &["test", "native-tests", "ownership"],
        ),
        "Uname" => (
            "Describes the host kernel identity returned by uname.",
            "The fields identify the running host at query time and are not a portable feature-negotiation contract.",
            &["system", "uname", "record"],
        ),
        "UnixChildEvent" => (
            "Describes one reaped Unix child event.",
            "Reaping consumes host wait state; the event must be correlated with the process owner that spawned the child.",
            &["unix", "process", "reaping"],
        ),
        "UnixGroupId" => (
            "Describes Unix group identity numbers.",
            "The numeric IDs are host account metadata and do not themselves alter process credentials.",
            &["unix", "identity", "group"],
        ),
        "UnixId" => (
            "Describes Unix user and group identity numbers.",
            "The record reports host credentials; changing them requires a separate explicit process operation.",
            &["unix", "identity", "record"],
        ),
        "UnixKillAllResult" => (
            "Reports a Unix process-set signal operation.",
            "The result records attempted host effects and does not imply every selected process accepted the signal.",
            &["unix", "process", "signal", "status-data"],
        ),
        "UnixLoggedProcessGroup" => (
            "Represents an owned Unix process group with logging.",
            "The group and log ownership must be closed through the documented lifecycle before the supervising scope ends.",
            &["unix", "process", "ownership", "logging"],
        ),
        "UnixPollEntry" => (
            "Names one descriptor and the events to wait for or that were observed.",
            "As a request, events holds readable and writable. As a result, events holds the observed readable, writable, error, hangup and invalid conditions in that order.",
            &["unix", "io", "poll"],
        ),
        "UnixPid1Event" => (
            "Describes one PID 1 lifecycle event.",
            "PID 1 events are host process-lifecycle state and are meaningful only in the corresponding Unix supervisor boundary.",
            &["unix", "pid1", "process"],
        ),
        "UnixPid1Shutdown" => (
            "Describes a requested PID 1 shutdown action.",
            "Shutdown data represents an external host-global transition and must be handled as final control flow.",
            &["unix", "pid1", "shutdown"],
        ),
        "UnixSpawnedChild" => (
            "Represents a Unix child spawned in a process group.",
            "The child handle owns cleanup and wait coordination until the caller explicitly transfers or ends it.",
            &["unix", "process", "ownership"],
        ),
        "UnixTtyAttrs" => (
            "Describes Unix terminal attributes.",
            "Attributes are tied to a host terminal descriptor and restoring them remains the caller's responsibility after mutation.",
            &["unix", "tty", "record"],
        ),
        "User" => (
            "Describes a Unix user account.",
            "The record is a host identity snapshot and does not itself grant the script that user's privileges.",
            &["user", "identity", "record"],
        ),
        _ => return None,
    };
    Some(RecordDoc {
        summary: doc.0,
        contract: doc.1,
        tags: doc.2,
    })
}

fn codec_result(ok: Type) -> Type {
    Type::Result(Box::new(ok), Box::new(Type::ErrorFamily("CodecError")))
}

fn codec_option(name: &'static str) -> super::ParamSig {
    let mut option = default_param(name, Type::Bool);
    option.label = super::LabelRule::Required;
    option
}

fn yaml_module() -> ModuleSig {
    let mut entries = text_codec_entries([RuntimeOp::YamlDecode, RuntimeOp::YamlEncode, RuntimeOp::YamlRead, RuntimeOp::YamlWrite]);
    for (name, op) in [("compose", RuntimeOp::YamlCompose), ("source", RuntimeOp::YamlSource)] {
        let document = Type::List(Box::new(crate::records::yaml_node_type(op == RuntimeOp::YamlSource)));
        entries.push((name, sig(vec![param("text", Type::Str)], codec_result(Type::List(Box::new(document))), true, op)));
    }
    module_sig(entries)
}

fn text_codec_entries(ops: [RuntimeOp; 4]) -> Vec<(&'static str, super::ModuleFnSig)> {
    let [decode, encode, read, write] = ops;
    vec![
        ("decode", sig(vec![param("text", Type::Str)], codec_result(Type::Any), true, decode)),
        ("encode", sig(vec![param("value", Type::Any)], codec_result(Type::Str), true, encode)),
        ("read", sig(vec![param("path", Type::Path)], result(Type::Any), false, read)),
        ("write", sig(vec![param("path", Type::Path), param("value", Type::Any), codec_option("overwrite")], result(Type::Unit), false, write)),
    ]
}

fn toml_module() -> ModuleSig {
    let mut entries = text_codec_entries([RuntimeOp::TomlDecode, RuntimeOp::TomlEncode, RuntimeOp::TomlRead, RuntimeOp::TomlWrite]);
    entries[1].1 = sig(vec![param("value", Type::Any), codec_source()], codec_result(Type::Str), true, RuntimeOp::TomlEncode);
    entries.push(("declared_keys", declared_keys_sig(RuntimeOp::TomlDeclaredKeys, Type::Str)));
    module_sig(entries)
}

fn codec_source() -> ParamSig {
    let mut source = default_param("source", Type::Optional(Box::new(Type::Str)));
    source.label = LabelRule::Required;
    source
}

fn codec_module() -> ModuleSig {
    let capability = Type::Record(btree_map(vec![
        ("identifier", Type::Str), ("single", Type::Bool),
        ("sequence", Type::Bool), ("lexical_typing", Type::Bool),
    ]));
    let mut entries = vec![
        ("decode", sig(vec![param("format", Type::Str), param("text", Type::Str)], codec_result(Type::Any), true, RuntimeOp::CodecDecode)),
        ("decode_bytes", sig(vec![param("format", Type::Str), param("bytes", Type::Bytes)], codec_result(Type::Any), true, RuntimeOp::CodecDecodeBytes)),
        ("decode_all", sig(vec![param("format", Type::Str), param("text", Type::Str)], codec_result(Type::Stream(Box::new(codec_result(Type::Any)))), true, RuntimeOp::CodecDecodeAll)),
        ("decode_all_bytes", sig(vec![param("format", Type::Str), param("bytes", Type::Bytes)], codec_result(Type::Stream(Box::new(codec_result(Type::Any)))), true, RuntimeOp::CodecDecodeAllBytes)),
        ("encode", sig(vec![param("format", Type::Str), param("value", Type::Any), codec_source()], codec_result(Type::Str), true, RuntimeOp::CodecEncode)),
        ("encode_bytes", sig(vec![param("format", Type::Str), param("value", Type::Any)], codec_result(Type::Bytes), true, RuntimeOp::CodecEncodeBytes)),
        ("encode_all", sig(vec![param("format", Type::Str), param("values", Type::List(Box::new(Type::Any)))], codec_result(Type::Str), true, RuntimeOp::CodecEncodeAll)),
        ("encode_all_bytes", sig(vec![param("format", Type::Str), param("values", Type::List(Box::new(Type::Any)))], codec_result(Type::Bytes), true, RuntimeOp::CodecEncodeAllBytes)),
        ("read", sig(vec![param("format", Type::Str), param("path", Type::Path)], result(Type::Any), false, RuntimeOp::CodecRead)),
        ("read_all", sig(vec![param("format", Type::Str), param("path", Type::Path)], result(Type::Stream(Box::new(codec_result(Type::Any)))), false, RuntimeOp::CodecReadAll)),
        ("write", sig(vec![param("format", Type::Str), param("path", Type::Path), param("value", Type::Any), codec_option("overwrite")], result(Type::Unit), false, RuntimeOp::CodecWrite)),
        ("formats", sig(vec![], Type::List(Box::new(capability)), true, RuntimeOp::CodecFormats)),
    ];
    for kind in [CodecSchemaIntrinsic::Decode, CodecSchemaIntrinsic::Read] {
        let mut signature = sig(vec![param("format", Type::Str), param(kind.input_name(), kind.input_type())], result(Type::BuiltinParameter(crate::types::BuiltinTypeParameter::Element)), kind.pure(), kind.op());
        signature.binding = ImplBinding::Schema(kind);
        entries.push((kind.name(), signature));
    }
    module_sig(entries)
}

fn csv_module() -> ModuleSig {
    let headers = || ParamSig { name: "headers", ty: Type::Bool, defaulted: true, label: LabelRule::Required };
    let delimiter = || ParamSig { name: "delimiter", ty: Type::Str, defaulted: true, label: LabelRule::Required };
    let columns = || ParamSig { name: "columns", ty: Type::Optional(Box::new(Type::List(Box::new(Type::Str)))), defaulted: true, label: LabelRule::Required };
    module_sig(vec![
        ("decode", sig(vec![param("text", Type::Str), headers(), delimiter()], codec_result(Type::Any), true, RuntimeOp::CsvDecode)),
        ("encode", sig(vec![param("value", Type::Any), headers(), delimiter(), columns(), codec_option("escape_formulas")], codec_result(Type::Str), true, RuntimeOp::CsvEncode)),
        ("read", sig(vec![param("path", Type::Path), headers(), delimiter()], result(Type::Any), false, RuntimeOp::CsvRead)),
        ("write", sig(vec![param("path", Type::Path), param("value", Type::Any), headers(), delimiter(), columns(), codec_option("escape_formulas"), codec_option("overwrite")], result(Type::Unit), false, RuntimeOp::CsvWrite)),
    ])
}


#[cfg(feature = "tools")]
fn syntax_module() -> ModuleSig {
    let optional = |inner| Type::Optional(Box::new(inner));
    let finding = Type::Record(btree_map(vec![
        ("kind", Type::Str),
        ("name", optional(Type::Str)),
        ("import_binding", optional(Type::Str)),
        ("start", Type::Int),
        ("end", Type::Int),
    ]));
    let diagnostic = Type::Record(btree_map(vec![
        ("severity", Type::Str),
        ("code", optional(Type::Str)),
        ("message", Type::Str),
        ("start", optional(Type::Int)),
        ("end", optional(Type::Int)),
    ]));
    module_sig(vec![("inspect", sig(
        vec![param("source", Type::Str), param("include_groups", Type::Bool)],
        Type::Record(btree_map(vec![
            ("findings", Type::List(Box::new(finding))),
            ("diagnostics", Type::List(Box::new(diagnostic))),
        ])),
        true,
        RuntimeOp::SyntaxInspect,
    ))])
}
