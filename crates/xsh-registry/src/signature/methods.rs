use super::{
    ApiArgCheck, MethodExecution, MethodReceiver, MethodReceiverSig, MethodSig, NamedMethodSigs, ParamSig,
    RuntimeOp, Type, btree_map, default_param, fs_entry_type, fs_file_identity_type,
    fs_root_children_result_type, fs_root_filesystem_stats_type, fs_root_read_result_type, fs_root_regular_read_type,
    fs_root_readlink_result_type, fs_root_type, labeled_param, net_response_type, param,
    regex_match_type, result,
    sig_with_arg_check,
};
use super::MethodExecution::{Effectful, Evaluator, ReceiverUpdate, Value};
use crate::enums::{
    ARCHIVE_COLLISION, ARCHIVE_COMPRESSION, ARCHIVE_FORMAT, ARCHIVE_LINKS, ARCHIVE_MODES,
    ARCHIVE_OWNERSHIP, ARCHIVE_SPECIAL,
};
use crate::types::BuiltinTypeParameter;
use super::modules::{
    archive_enum, archive_result, archive_source_type, net_result, process_command_environment_type,
    sqlite_cell, sqlite_result, sqlite_table,
};

pub(in crate::signature) fn value_methods() -> Vec<MethodReceiverSig> {
    let mut receivers = vec![
        MethodReceiverSig {
            receiver: MethodReceiver::PathConstructor,
            methods: method_map(vec![method(
                "parse_bytes",
                vec![param("bytes", Type::Bytes)],
                result(Type::Path),
                Value,
                RuntimeOp::PathParseBytes,
            )]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Result,
            methods: method_map(vec![method_with_arg_check(
                "context",
                vec![
                    param("kind", Type::Str),
                    default_param("message", Type::Str),
                ],
                Type::BuiltinParameter(BuiltinTypeParameter::Receiver),
                Value,
                RuntimeOp::ResultContext,
                ApiArgCheck::ResultContext,
            )]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::EnvPathList,
            methods: method_map(vec![
                method_with_arg_check(
                    "prepend",
                    vec![param("path", Type::Path)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::EnvPathPrepend,
                    ApiArgCheck::PathLikeSingle,
                ),
                method_with_arg_check(
                    "append",
                    vec![param("path", Type::Path)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::EnvPathAppend,
                    ApiArgCheck::PathLikeSingle,
                ),
                method(
                    "pop",
                    Vec::new(),
                    result(Type::Path),
                    Effectful,
                    RuntimeOp::EnvPathPop,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Path,
            methods: method_map(vec![
                method(
                    "display",
                    Vec::new(),
                    Type::Str,
                    Value,
                    RuntimeOp::PathDisplay,
                ),
                method("name", Vec::new(), Type::Str, Value, RuntimeOp::PathName),
                method("name_bytes", Vec::new(), Type::Bytes, Value, RuntimeOp::PathName),
                method("basename", Vec::new(), Type::Str, Value, RuntimeOp::PathName),
                method("basename_bytes", Vec::new(), Type::Bytes, Value, RuntimeOp::PathName),
                method(
                    "dirname",
                    Vec::new(),
                    Type::Path,
                    Value,
                    RuntimeOp::PathParent,
                ),
                method("ext", Vec::new(), Type::Str, Value, RuntimeOp::PathExt),
                method("ext_bytes", Vec::new(), Type::Bytes, Value, RuntimeOp::PathExt),
                method(
                    "ext_or",
                    vec![param("fallback", Type::Str)],
                    Type::Str,
                    Value,
                    RuntimeOp::PathExt,
                ),
                method(
                    "ext_bytes_or",
                    vec![param("fallback", Type::Bytes)],
                    Type::Bytes,
                    Value,
                    RuntimeOp::PathExt,
                ),
                method(
                    "normalize",
                    Vec::new(),
                    Type::Path,
                    Value,
                    RuntimeOp::PathNormalize,
                ),
                method(
                    "parent",
                    Vec::new(),
                    Type::Path,
                    Value,
                    RuntimeOp::PathParent,
                ),
                method(
                    "resolve",
                    Vec::new(),
                    result(Type::Path),
                    Effectful,
                    RuntimeOp::PathResolve,
                ),
                method(
                    "resolve_lenient",
                    Vec::new(),
                    result(Type::Path),
                    Effectful,
                    RuntimeOp::PathResolveLenient,
                ),
                method_with_arg_check(
                    "strip_prefix",
                    vec![param("prefix", Type::Path)],
                    result(Type::RelPath),
                    Value,
                    RuntimeOp::PathStripPrefix,
                    ApiArgCheck::PathLikeSingle,
                ),
                method(
                    "relative_to",
                    vec![param("base", Type::Path)],
                    Type::Path,
                    Value,
                    RuntimeOp::PathRelativeTo,
                ),
                method(
                    "with_ext",
                    vec![param("ext", Type::Str)],
                    Type::Path,
                    Value,
                    RuntimeOp::PathWithExt,
                ),
                method(
                    "with_ext_bytes",
                    vec![param("ext", Type::Bytes)],
                    Type::Path,
                    Value,
                    RuntimeOp::PathWithExt,
                ),
                method(
                    "starts_with",
                    vec![param("prefix", Type::Path)],
                    Type::Bool,
                    Value,
                    RuntimeOp::PathStartsWith,
                ),
                method(
                    "ends_with",
                    vec![param("suffix", Type::Path)],
                    Type::Bool,
                    Value,
                    RuntimeOp::PathEndsWith,
                ),
                method(
                    "components",
                    Vec::new(),
                    Type::List(Box::new(Type::Path)),
                    Value,
                    RuntimeOp::PathComponents,
                ),
                method("bytes", Vec::new(), Type::Bytes, Value, RuntimeOp::PathBytes),
                method(
                    "exists",
                    vec![default_param("follow_symlinks", Type::Bool)],
                    result(Type::Bool),
                    Effectful,
                    RuntimeOp::FsExists,
                ),
                method(
                    "executable",
                    Vec::new(),
                    result(Type::Bool),
                    Effectful,
                    RuntimeOp::FsExecutable,
                ),
                method("du", Vec::new(), result(Type::Int), Effectful, RuntimeOp::FsDu),
                method(
                    "metadata",
                    Vec::new(),
                    result(fs_entry_type()),
                    Effectful,
                    RuntimeOp::FsMetadata,
                ),
                method(
                    "read_bytes",
                    Vec::new(),
                    result(Type::Bytes),
                    Effectful,
                    RuntimeOp::FsRead,
                ),
                method(
                    "read_prefix",
                    vec![param("count", Type::Int)],
                    result(Type::Bytes),
                    Effectful,
                    RuntimeOp::FsReadPrefix,
                ),
                method(
                    "read_text",
                    Vec::new(),
                    result(Type::Str),
                    Effectful,
                    RuntimeOp::FsReadText,
                ),
                method(
                    "read_lines",
                    Vec::new(),
                    result(Type::List(Box::new(Type::Str))),
                    Effectful,
                    RuntimeOp::FsReadLines,
                ),
                method(
                    "lines",
                    Vec::new(),
                    result(Type::Stream(Box::new(Type::Str))),
                    Effectful,
                    RuntimeOp::FsStreamLines,
                ),
                method(
                    "bytes_lines",
                    Vec::new(),
                    result(Type::Stream(Box::new(Type::Bytes))),
                    Effectful,
                    RuntimeOp::FsBytesLines,
                ),
                method(
                    "write",
                    vec![param("data", Type::Bytes)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsWrite,
                ),
                method(
                    "write",
                    vec![param("data", Type::Str)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsWrite,
                ),
                method(
                    "write",
                    vec![param("data", Type::Bytes), param("mode", Type::Int)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsWrite,
                ),
                method(
                    "write",
                    vec![param("data", Type::Str), param("mode", Type::Int)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsWrite,
                ),
                method(
                    "write_new",
                    vec![param("data", Type::Bytes)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsWriteNew,
                ),
                method(
                    "write_new",
                    vec![param("data", Type::Str)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsWriteNew,
                ),
                method(
                    "write_atomic",
                    vec![
                        param("data", Type::Bytes),
                        default_param("durability", Type::Enum(crate::enums::FS_DURABILITY)),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsWriteAtomic,
                ),
                method(
                    "write_atomic",
                    vec![
                        param("data", Type::Str),
                        default_param("durability", Type::Enum(crate::enums::FS_DURABILITY)),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsWriteAtomic,
                ),
                method(
                    "write_lines",
                    vec![param("lines", Type::List(Box::new(Type::Str)))],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsWriteLines,
                ),
                method(
                    "copy",
                    vec![
                        labeled_param("to", Type::Path),
                        default_param("overwrite", Type::Bool),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsCopy,
                ),
                method(
                    "rename",
                    vec![
                        labeled_param("to", Type::Path),
                        default_param("overwrite", Type::Bool),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRename,
                ),
                method(
                    "mkdir",
                    vec![default_param("parents", Type::Bool)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsMkdir,
                ),
                method(
                    "remove",
                    vec![default_param("missing_ok", Type::Bool)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRemove,
                ),
                method(
                    "remove_dir",
                    Vec::new(),
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRemoveDir,
                ),
                method(
                    "touch",
                    vec![default_param("create", Type::Bool)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsTouch,
                ),
                method(
                    "touch_from",
                    vec![param("reference", Type::Path)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsTouchFrom,
                ),
                method(
                    "truncate",
                    vec![param("size", Type::Int)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsTruncate,
                ),
                method(
                    "chmod",
                    vec![
                        param("mode", Type::Int),
                        default_param("follow_symlinks", Type::Bool),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsChmod,
                ),
                method(
                    "hardlink",
                    vec![labeled_param("at", Type::Path)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsHardlink,
                ),
                // The receiver is the link and the argument is what it names,
                // the reverse of `hardlink`, whose receiver is the file that
                // exists: each label says which.
                method(
                    "symlink",
                    vec![labeled_param("to", Type::Path)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsSymlinkAt,
                ),
                method(
                    "unlink",
                    Vec::new(),
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsUnlink,
                ),
                method(
                    "readlink",
                    Vec::new(),
                    result(Type::Path),
                    Effectful,
                    RuntimeOp::FsReadlink,
                ),
                method(
                    "glob",
                    vec![param("pattern", Type::Str)],
                    result(Type::List(Box::new(Type::Path))),
                    Effectful,
                    RuntimeOp::FsGlob,
                ),
                method(
                    "rglob",
                    vec![param("pattern", Type::Str)],
                    result(Type::List(Box::new(Type::Path))),
                    Effectful,
                    RuntimeOp::FsRglob,
                ),
                method(
                    "is_dir",
                    Vec::new(),
                    result(Type::Bool),
                    Effectful,
                    RuntimeOp::FsIsDir,
                ),
                method(
                    "is_file",
                    Vec::new(),
                    result(Type::Bool),
                    Effectful,
                    RuntimeOp::FsIsFile,
                ),
                method(
                    "is_symlink",
                    Vec::new(),
                    result(Type::Bool),
                    Effectful,
                    RuntimeOp::FsIsSymlink,
                ),
                method(
                    "kind",
                    vec![default_param("follow_symlinks", Type::Bool)],
                    result(Type::Optional(Box::new(Type::Str))),
                    Effectful,
                    RuntimeOp::FsPathKind,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Int,
            methods: method_map(vec![
                method("float", Vec::new(), Type::Float, Value, RuntimeOp::IntFloat),
                method(
                    "bit_and",
                    vec![param("mask", Type::Int)],
                    Type::Int,
                    Value,
                    RuntimeOp::IntBitAnd,
                ),
                method(
                    "bit_or",
                    vec![param("mask", Type::Int)],
                    Type::Int,
                    Value,
                    RuntimeOp::IntBitOr,
                ),
                method(
                    "clear_bits",
                    vec![param("mask", Type::Int)],
                    Type::Int,
                    Value,
                    RuntimeOp::IntClearBits,
                ),
                method(
                    "word_and",
                    vec![param("other", Type::Int)],
                    Type::Int,
                    Value,
                    RuntimeOp::IntWordAnd,
                ),
                method(
                    "word_or",
                    vec![param("other", Type::Int)],
                    Type::Int,
                    Value,
                    RuntimeOp::IntWordOr,
                ),
                method(
                    "word_xor",
                    vec![param("other", Type::Int)],
                    Type::Int,
                    Value,
                    RuntimeOp::IntWordXor,
                ),
                method(
                    "word_shl",
                    vec![param("count", Type::Int)],
                    Type::Int,
                    Value,
                    RuntimeOp::IntWordShl,
                ),
                method(
                    "word_shr",
                    vec![param("count", Type::Int)],
                    Type::Int,
                    Value,
                    RuntimeOp::IntWordShr,
                ),
                method(
                    "word_sar",
                    vec![param("count", Type::Int)],
                    Type::Int,
                    Value,
                    RuntimeOp::IntWordSar,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Float,
            methods: method_map(vec![
                method("atan2", vec![param("other", Type::Float)], Type::Float, Value, RuntimeOp::FloatAtan2),
                method("format_number", vec![param("conversion", Type::Str), default_param("precision", Type::Int)], result(Type::Str), Value, RuntimeOp::FloatFormatNumber),
                method(
                    "floor",
                    Vec::new(),
                    result(Type::Int),
                    Value,
                    RuntimeOp::FloatFloor,
                ),
                method(
                    "ceil",
                    Vec::new(),
                    result(Type::Int),
                    Value,
                    RuntimeOp::FloatCeil,
                ),
                method(
                    "round",
                    Vec::new(),
                    result(Type::Int),
                    Value,
                    RuntimeOp::FloatRound,
                ),
                method(
                    "format",
                    vec![default_param("precision", Type::Int)],
                    Type::Str,
                    Value,
                    RuntimeOp::FloatFormat,
                ),
                method("sqrt", Vec::new(), Type::Float, Value, RuntimeOp::FloatSqrt),
                method(
                    "pow",
                    vec![param("exp", Type::Float)],
                    Type::Float,
                    Value,
                    RuntimeOp::FloatPow,
                ),
                method("exp", Vec::new(), Type::Float, Value, RuntimeOp::FloatExp),
                method("ln", Vec::new(), Type::Float, Value, RuntimeOp::FloatLn),
                method(
                    "log",
                    vec![param("base", Type::Float)],
                    Type::Float,
                    Value,
                    RuntimeOp::FloatLog,
                ),
                method("sin", Vec::new(), Type::Float, Value, RuntimeOp::FloatSin),
                method("cos", Vec::new(), Type::Float, Value, RuntimeOp::FloatCos),
                method("tan", Vec::new(), Type::Float, Value, RuntimeOp::FloatTan),
                method("asin", Vec::new(), Type::Float, Value, RuntimeOp::FloatAsin),
                method("acos", Vec::new(), Type::Float, Value, RuntimeOp::FloatAcos),
                method("atan", Vec::new(), Type::Float, Value, RuntimeOp::FloatAtan),
                method("abs", Vec::new(), Type::Float, Value, RuntimeOp::FloatAbs),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Record,
            methods: method_map(vec![
                method(
                    "get",
                    vec![param("field", Type::Str)],
                    result(Type::Any),
                    Value,
                    RuntimeOp::RecordGet,
                ),
                method(
                    "keys",
                    Vec::new(),
                    Type::List(Box::new(Type::Str)),
                    Value,
                    RuntimeOp::RecordKeys,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Map,
            methods: method_map(vec![
                method("len", Vec::new(), Type::Int, Value, RuntimeOp::MapLen),
                method(
                    "is_empty",
                    Vec::new(),
                    Type::Bool,
                    Value,
                    RuntimeOp::MapIsEmpty,
                ),
                method(
                    "get",
                    vec![param(
                        "key",
                        Type::BuiltinParameter(BuiltinTypeParameter::Key),
                    )],
                    result(Type::BuiltinParameter(BuiltinTypeParameter::Value)),
                    Value,
                    RuntimeOp::MapGet,
                ),
                method(
                    "set",
                    vec![
                        param("key", Type::BuiltinParameter(BuiltinTypeParameter::Key)),
                        param("value", Type::BuiltinParameter(BuiltinTypeParameter::Value)),
                    ],
                    Type::Map(
                        Box::new(Type::BuiltinParameter(BuiltinTypeParameter::Key)),
                        Box::new(Type::BuiltinParameter(BuiltinTypeParameter::Value)),
                    ),
                    ReceiverUpdate,
                    RuntimeOp::MapSet,
                ),
                method(
                    "push",
                    vec![
                        param("key", Type::BuiltinParameter(BuiltinTypeParameter::Key)),
                        param(
                            "value",
                            Type::BuiltinParameter(BuiltinTypeParameter::Element),
                        ),
                    ],
                    Type::BuiltinParameter(BuiltinTypeParameter::Receiver),
                    ReceiverUpdate,
                    RuntimeOp::MapPush,
                ),
                method(
                    "remove",
                    vec![param(
                        "key",
                        Type::BuiltinParameter(BuiltinTypeParameter::Key),
                    )],
                    Type::Map(
                        Box::new(Type::BuiltinParameter(BuiltinTypeParameter::Key)),
                        Box::new(Type::BuiltinParameter(BuiltinTypeParameter::Value)),
                    ),
                    ReceiverUpdate,
                    RuntimeOp::MapRemove,
                ),
                method(
                    "keys",
                    Vec::new(),
                    Type::List(Box::new(Type::BuiltinParameter(BuiltinTypeParameter::Key))),
                    Value,
                    RuntimeOp::MapKeys,
                ),
                method(
                    "values",
                    Vec::new(),
                    Type::List(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Value,
                    ))),
                    Value,
                    RuntimeOp::MapValues,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::List,
            methods: method_map(vec![
                method(
                    "collect",
                    Vec::new(),
                    Type::List(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Element,
                    ))),
                    Evaluator,
                    RuntimeOp::StreamCollect,
                ),
                method("len", Vec::new(), Type::Int, Value, RuntimeOp::ListLen),
                method(
                    "is_empty",
                    Vec::new(),
                    Type::Bool,
                    Value,
                    RuntimeOp::ListIsEmpty,
                ),
                method(
                    "to_set",
                    Vec::new(),
                    Type::Set(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Element,
                    ))),
                    Value,
                    RuntimeOp::ListToSet,
                ),
                method(
                    "to_queue",
                    Vec::new(),
                    Type::Stream(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Element,
                    ))),
                    Evaluator,
                    RuntimeOp::ListToQueue,
                ),
                method(
                    "get",
                    vec![param("index", Type::Int)],
                    result(Type::BuiltinParameter(BuiltinTypeParameter::Element)),
                    Value,
                    RuntimeOp::ListGet,
                ),
                method(
                    "push",
                    vec![param(
                        "item",
                        Type::BuiltinParameter(BuiltinTypeParameter::Element),
                    )],
                    Type::List(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Element,
                    ))),
                    ReceiverUpdate,
                    RuntimeOp::ListPush,
                ),
                method(
                    "extend",
                    vec![param(
                        "other",
                        Type::List(Box::new(Type::BuiltinParameter(
                            BuiltinTypeParameter::Element,
                        ))),
                    )],
                    Type::List(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Element,
                    ))),
                    ReceiverUpdate,
                    RuntimeOp::ListExtend,
                ),
                method(
                    "join",
                    vec![default_param("separator", Type::Str)],
                    Type::Str,
                    Value,
                    RuntimeOp::TextJoin,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Stream,
            methods: method_map(vec![
                method(
                    "collect",
                    Vec::new(),
                    Type::List(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Element,
                    ))),
                    Evaluator,
                    RuntimeOp::StreamCollect,
                ),
                method(
                    "push",
                    vec![param(
                        "item",
                        Type::BuiltinParameter(BuiltinTypeParameter::Element),
                    )],
                    Type::Unit,
                    Evaluator,
                    RuntimeOp::StreamPush,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Str,
            methods: method_map(vec![
                method("trim", Vec::new(), Type::Str, Value, RuntimeOp::TextTrim),
                method("trim_end", Vec::new(), Type::Str, Value, RuntimeOp::TextTrimEnd),
                method(
                    "ord",
                    Vec::new(),
                    Type::Optional(Box::new(Type::Int)),
                    Value,
                    RuntimeOp::TextOrd,
                ),
                method(
                    "repeat",
                    vec![param("count", Type::Int)],
                    result(Type::Str),
                    Value,
                    RuntimeOp::TextRepeat,
                ),
                method(
                    "starts_with",
                    vec![param("prefix", Type::Str)],
                    Type::Bool,
                    Value,
                    RuntimeOp::TextStartsWith,
                ),
                method(
                    "ends_with",
                    vec![param("suffix", Type::Str)],
                    Type::Bool,
                    Value,
                    RuntimeOp::TextEndsWith,
                ),
                method(
                    "lines",
                    Vec::new(),
                    Type::List(Box::new(Type::Str)),
                    Value,
                    RuntimeOp::TextStreamLines,
                ),
                method(
                    "words",
                    Vec::new(),
                    Type::List(Box::new(Type::Str)),
                    Value,
                    RuntimeOp::TextWords,
                ),
                method(
                    "split",
                    vec![
                        param("separator", Type::Str),
                        default_param("maxsplit", Type::Int),
                    ],
                    Type::List(Box::new(Type::Str)),
                    Value,
                    RuntimeOp::TextSplit,
                ),
                // No two of these accept the same call, and none leaves a gap
                // before a given option: method lowering cannot express one.
                method(
                    "close_matches",
                    vec![
                        param("candidates", Type::List(Box::new(Type::Str))),
                        default_param("limit", Type::Int),
                    ],
                    Type::List(Box::new(Type::Str)),
                    Value,
                    RuntimeOp::TextCloseMatches,
                ),
                method(
                    "close_matches",
                    vec![
                        param("candidates", Type::List(Box::new(Type::Str))),
                        param("limit", Type::Int),
                        param("cutoff", Type::Float),
                    ],
                    Type::List(Box::new(Type::Str)),
                    Value,
                    RuntimeOp::TextCloseMatches,
                ),
                method(
                    "close_matches",
                    vec![
                        param("candidates", Type::List(Box::new(Type::Str))),
                        param("cutoff", Type::Float),
                    ],
                    Type::List(Box::new(Type::Str)),
                    Value,
                    RuntimeOp::TextCloseMatches,
                ),
                method(
                    "fields",
                    vec![default_param("delimiter", Type::Str)],
                    Type::List(Box::new(Type::Str)),
                    Value,
                    RuntimeOp::TextFields,
                ),
                method(
                    "replace",
                    vec![param("from", Type::Str), labeled_param("with", Type::Str)],
                    Type::Str,
                    Value,
                    RuntimeOp::TextReplace,
                ),
                method(
                    "wrap",
                    vec![param("width", Type::Int)],
                    Type::List(Box::new(Type::Str)),
                    Value,
                    RuntimeOp::TextWrap,
                ),
                method(
                    "translate",
                    vec![param("from", Type::Str), param("to", Type::Str)],
                    Type::Str,
                    Value,
                    RuntimeOp::TextTranslate,
                ),
                method(
                    "is_empty",
                    Vec::new(),
                    Type::Bool,
                    Value,
                    RuntimeOp::TextIsEmpty,
                ),
                method("lower", Vec::new(), Type::Str, Value, RuntimeOp::TextLower),
                method("upper", Vec::new(), Type::Str, Value, RuntimeOp::TextUpper),
                method("nfc", Vec::new(), Type::Str, Value, RuntimeOp::TextNfc),
                method("nfd", Vec::new(), Type::Str, Value, RuntimeOp::TextNfd),
                method("nfkc", Vec::new(), Type::Str, Value, RuntimeOp::TextNfkc),
                method("nfkd", Vec::new(), Type::Str, Value, RuntimeOp::TextNfkd),
                method(
                    "remove_combining",
                    Vec::new(),
                    Type::Str,
                    Value,
                    RuntimeOp::TextRemoveCombining,
                ),
                method(
                    "delete",
                    vec![param("chars", Type::Str)],
                    Type::Str,
                    Value,
                    RuntimeOp::TextDelete,
                ),
                method(
                    "squeeze",
                    vec![default_param("chars", Type::Str)],
                    Type::Str,
                    Value,
                    RuntimeOp::TextSqueeze,
                ),
                method(
                    "reverse",
                    Vec::new(),
                    Type::Str,
                    Value,
                    RuntimeOp::TextReverse,
                ),
                method(
                    "count_lines",
                    Vec::new(),
                    Type::Int,
                    Value,
                    RuntimeOp::TextCountLines,
                ),
                method(
                    "count_words",
                    Vec::new(),
                    Type::Int,
                    Value,
                    RuntimeOp::TextCountWords,
                ),
                method(
                    "count_chars",
                    Vec::new(),
                    Type::Int,
                    Value,
                    RuntimeOp::TextCountChars,
                ),
                method(
                    "byte_len",
                    Vec::new(),
                    Type::Int,
                    Value,
                    RuntimeOp::TextByteLen,
                ),
                method(
                    "byte_at",
                    vec![param("index", Type::Int)],
                    Type::Optional(Box::new(Type::Int)),
                    Value,
                    RuntimeOp::TextByteAt,
                ),
                method(
                    "byte_slice",
                    vec![
                        param("offset", Type::Int),
                        default_param("length", Type::Int),
                    ],
                    Type::Str,
                    Value,
                    RuntimeOp::TextByteSlice,
                ),
                method(
                    "find",
                    vec![
                        param("needle", Type::Str),
                        default_param("start", Type::Int),
                    ],
                    Type::Optional(Box::new(Type::Int)),
                    Value,
                    RuntimeOp::TextFind,
                ),
                method(
                    "parse_int",
                    Vec::new(),
                    result(Type::Int),
                    Value,
                    RuntimeOp::TextParseInt,
                ),
                method(
                    "parse_int_decimal",
                    Vec::new(),
                    result(Type::Int),
                    Value,
                    RuntimeOp::TextParseIntDecimal,
                ),
                method(
                    "parse_uint",
                    Vec::new(),
                    result(Type::Int),
                    Value,
                    RuntimeOp::TextParseUint,
                ),
                method(
                    "parse_uint_positive",
                    Vec::new(),
                    result(Type::Int),
                    Value,
                    RuntimeOp::TextParseUintPositive,
                ),
                method(
                    "parse_float",
                    Vec::new(),
                    result(Type::Float),
                    Value,
                    RuntimeOp::TextParseFloat,
                ),
                method(
                    "base64_decode",
                    Vec::new(),
                    result(Type::Bytes),
                    Value,
                    RuntimeOp::BytesBase64Decode,
                ),
                method(
                    "base32_decode",
                    Vec::new(),
                    result(Type::Bytes),
                    Value,
                    RuntimeOp::BytesBase32Decode,
                ),
                method(
                    "percent_decode",
                    vec![default_param("plus_as_space", Type::Bool)],
                    result(Type::Str),
                    Value,
                    RuntimeOp::TextPercentDecode,
                ),
                method(
                    "percent_encode",
                    vec![default_param("keep", Type::Str)],
                    Type::Str,
                    Value,
                    RuntimeOp::TextPercentEncode,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Bytes,
            methods: method_map(vec![
                method("len", Vec::new(), Type::Int, Value, RuntimeOp::BytesLen),
                method(
                    "is_empty",
                    Vec::new(),
                    Type::Bool,
                    Value,
                    RuntimeOp::BytesIsEmpty,
                ),
                method(
                    "slice",
                    vec![
                        param("offset", Type::Int),
                        default_param("length", Type::Int),
                    ],
                    Type::Bytes,
                    Value,
                    RuntimeOp::BytesSlice,
                ),
                method(
                    "dump",
                    vec![default_param("format", Type::Str)],
                    Type::Str,
                    Value,
                    RuntimeOp::BytesDump,
                ),
                method(
                    "strings",
                    vec![default_param("min_len", Type::Int)],
                    Type::List(Box::new(Type::Str)),
                    Value,
                    RuntimeOp::BytesStrings,
                ),
                method(
                    "base64",
                    Vec::new(),
                    Type::Str,
                    Value,
                    RuntimeOp::BytesBase64,
                ),
                method(
                    "base32",
                    Vec::new(),
                    Type::Str,
                    Value,
                    RuntimeOp::BytesBase32,
                ),
                method(
                    "utf8",
                    Vec::new(),
                    result(Type::Str),
                    Value,
                    RuntimeOp::BytesUtf8,
                ),
                method("decode_lossy", Vec::new(), Type::Str, Value, RuntimeOp::BytesDecodeLossy),
                method("hex", Vec::new(), Type::Str, Value, RuntimeOp::BytesHex),
                method(
                    "repeat",
                    vec![param("count", Type::Int)],
                    result(Type::Bytes),
                    Value,
                    RuntimeOp::BytesRepeat,
                ),
                method(
                    "chunks",
                    vec![param("size", Type::Int)],
                    Type::List(Box::new(Type::Bytes)),
                    Value,
                    RuntimeOp::BytesChunks,
                ),
                method(
                    "compare",
                    vec![param("other", Type::Bytes)],
                    bytes_compare_type(),
                    Value,
                    RuntimeOp::BytesCompare,
                ),
                method(
                    "lines",
                    Vec::new(),
                    Type::List(Box::new(Type::Bytes)),
                    Value,
                    RuntimeOp::BytesStreamLines,
                ),
                method(
                    "count_lines",
                    Vec::new(),
                    Type::Int,
                    Value,
                    RuntimeOp::BytesCountLines,
                ),
                method("trim", Vec::new(), Type::Bytes, Value, RuntimeOp::BytesTrim),
                method(
                    "starts_with",
                    vec![param("prefix", Type::Bytes)],
                    Type::Bool,
                    Value,
                    RuntimeOp::BytesStartsWith,
                ),
                method(
                    "ends_with",
                    vec![param("suffix", Type::Bytes)],
                    Type::Bool,
                    Value,
                    RuntimeOp::BytesEndsWith,
                ),
                method(
                    "lower",
                    Vec::new(),
                    Type::Bytes,
                    Value,
                    RuntimeOp::BytesLower,
                ),
                method(
                    "byte_at",
                    vec![param("index", Type::Int)],
                    Type::Optional(Box::new(Type::Int)),
                    Value,
                    RuntimeOp::BytesByteAt,
                ),
                method(
                    "find",
                    vec![
                        param("needle", Type::Bytes),
                        default_param("start", Type::Int),
                    ],
                    Type::Optional(Box::new(Type::Int)),
                    Value,
                    RuntimeOp::BytesFind,
                ),
                method(
                    "split",
                    vec![param("separator", Type::Bytes)],
                    Type::List(Box::new(Type::Bytes)),
                    Value,
                    RuntimeOp::BytesSplit,
                ),
                method("md5", Vec::new(), Type::Digest, Value, RuntimeOp::HashMd5),
                method("sha1", Vec::new(), Type::Digest, Value, RuntimeOp::HashSha1),
                method(
                    "sha256",
                    Vec::new(),
                    Type::Digest,
                    Value,
                    RuntimeOp::HashSha256,
                ),
                method(
                    "sha512",
                    Vec::new(),
                    Type::Digest,
                    Value,
                    RuntimeOp::HashSha512,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Status,
            methods: method_map(vec![
                method(
                    "exited",
                    Vec::new(),
                    Type::Bool,
                    Value,
                    RuntimeOp::StatusExited,
                ),
                method(
                    "signaled",
                    Vec::new(),
                    Type::Bool,
                    Value,
                    RuntimeOp::StatusSignaled,
                ),
                method(
                    "exited_with",
                    vec![param("code", Type::Int)],
                    Type::Bool,
                    Value,
                    RuntimeOp::StatusExitedWith,
                ),
                method(
                    "exit_code",
                    Vec::new(),
                    result(Type::Int),
                    Value,
                    RuntimeOp::StatusExitCode,
                ),
                method(
                    "signal_number",
                    Vec::new(),
                    result(Type::Int),
                    Value,
                    RuntimeOp::StatusSignalNumber,
                ),
                method(
                    "shell_code",
                    Vec::new(),
                    result(Type::Int),
                    Value,
                    RuntimeOp::StatusShellCode,
                ),
                method(
                    "usage",
                    Vec::new(),
                    result(crate::records::child_usage_type()),
                    Value,
                    RuntimeOp::StatusUsage,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::ProcessHandle,
            methods: method_map(vec![
                method(
                    "cancel",
                    vec![
                        default_param("signal", Type::Str),
                        default_param("kill_after", Type::Duration),
                    ],
                    Type::Result(Box::new(Type::Unit), Box::new(Type::ProcessError)),
                    Effectful,
                    RuntimeOp::ProcessHandleCancel,
                ),
                method(
                    "write_stdin",
                    vec![param("bytes", Type::Bytes), default_param("timeout", Type::Duration)],
                    Type::Result(Box::new(Type::Int), Box::new(Type::ProcessError)),
                    Effectful,
                    RuntimeOp::ProcessHandleWriteStdin,
                ),
                method(
                    "read_stdout",
                    vec![param("max_bytes", Type::Int), default_param("timeout", Type::Duration)],
                    Type::Result(Box::new(Type::Optional(Box::new(Type::Bytes))), Box::new(Type::ProcessError)),
                    Effectful,
                    RuntimeOp::ProcessHandleReadStdout,
                ),
                method(
                    "read_stdout_line",
                    vec![param("max_bytes", Type::Int), default_param("timeout", Type::Duration)],
                    Type::Result(Box::new(Type::Optional(Box::new(Type::Bytes))), Box::new(Type::ProcessError)),
                    Effectful,
                    RuntimeOp::ProcessHandleReadStdoutLine,
                ),
                method(
                    "read_stderr",
                    vec![param("max_bytes", Type::Int), default_param("timeout", Type::Duration)],
                    Type::Result(Box::new(Type::Optional(Box::new(Type::Bytes))), Box::new(Type::ProcessError)),
                    Effectful,
                    RuntimeOp::ProcessHandleReadStderr,
                ),
                method(
                    "close_stdin",
                    Vec::new(),
                    Type::Result(Box::new(Type::Unit), Box::new(Type::ProcessError)),
                    Effectful,
                    RuntimeOp::ProcessHandleCloseStdin,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::FsRoot,
            methods: method_map(vec![
                method(
                    "close",
                    Vec::new(),
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsCloseRoot,
                ),
                method(
                    "host_path",
                    Vec::new(),
                    result(Type::Path),
                    Effectful,
                    RuntimeOp::FsRootPath,
                ),
                method(
                    "open_root",
                    vec![param("path", Type::RelPath)],
                    result(fs_root_type()),
                    Effectful,
                    RuntimeOp::FsRootOpenRoot,
                ),
                method(
                    "read_bytes",
                    vec![param("path", Type::RelPath)],
                    result(Type::Bytes),
                    Effectful,
                    RuntimeOp::FsRootRead,
                ),
                method(
                    "read_result",
                    vec![
                        param("path", Type::RelPath),
                        default_param("max_bytes", Type::Int),
                    ],
                    result(fs_root_read_result_type()),
                    Effectful,
                    RuntimeOp::FsRootReadResult,
                ),
                method(
                    "read_regular",
                    vec![
                        param("path", Type::RelPath),
                        default_param("max_bytes", Type::Int),
                    ],
                    result(fs_root_regular_read_type()),
                    Effectful,
                    RuntimeOp::FsRootReadRegular,
                ),
                method(
                    "read_chunks",
                    vec![param("path", Type::RelPath)],
                    result(Type::Stream(Box::new(Type::Bytes))),
                    Effectful,
                    RuntimeOp::FsRootReadChunks,
                ),
                method(
                    "filesystem_stats",
                    vec![param("path", Type::RelPath)],
                    result(fs_root_filesystem_stats_type()),
                    Effectful,
                    RuntimeOp::FsRootFilesystemStats,
                ),
                method(
                    "children",
                    vec![
                        param("path", Type::RelPath),
                        default_param("max_entries", Type::Int),
                        default_param("ordered", Type::Bool),
                    ],
                    result(fs_root_children_result_type()),
                    Effectful,
                    RuntimeOp::FsRootChildren,
                ),
                method(
                    "read_text",
                    vec![param("path", Type::RelPath)],
                    result(Type::Str),
                    Effectful,
                    RuntimeOp::FsRootReadText,
                ),
                method(
                    "write",
                    vec![param("path", Type::RelPath), param("data", Type::Bytes)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRootWrite,
                ),
                method(
                    "write",
                    vec![param("path", Type::RelPath), param("data", Type::Str)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRootWrite,
                ),
                method(
                    "write_atomic",
                    vec![
                        param("path", Type::RelPath),
                        param("data", Type::Bytes),
                        default_param("mode", Type::Int),
                        default_param("replace", Type::Str),
                        default_param("durability", Type::Enum(crate::enums::FS_DURABILITY)),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRootWriteAtomic,
                ),
                method(
                    "write_atomic",
                    vec![
                        param("path", Type::RelPath),
                        param("data", Type::Str),
                        default_param("mode", Type::Int),
                        default_param("replace", Type::Str),
                        default_param("durability", Type::Enum(crate::enums::FS_DURABILITY)),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRootWriteAtomic,
                ),
                method(
                    "metadata",
                    vec![param("path", Type::RelPath)],
                    result(fs_entry_type()),
                    Effectful,
                    RuntimeOp::FsRootMetadata,
                ),
                method(
                    "stat",
                    vec![
                        param("path", Type::RelPath),
                        default_param("follow_symlinks", Type::Bool),
                    ],
                    result(crate::records::fs_stat_type()),
                    Effectful,
                    RuntimeOp::FsRootStat,
                ),
                method(
                    "exists",
                    vec![
                        param("path", Type::RelPath),
                        default_param("follow_symlinks", Type::Bool),
                    ],
                    result(Type::Bool),
                    Effectful,
                    RuntimeOp::FsRootExists,
                ),
                method(
                    "mkdir",
                    vec![
                        param("path", Type::RelPath),
                        default_param("mode", Type::Int),
                        default_param("parents", Type::Bool),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRootMkdir,
                ),
                method(
                    "remove",
                    vec![param("path", Type::RelPath), default_param("dir", Type::Bool)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRootRemove,
                ),
                method(
                    "readlink",
                    vec![param("path", Type::RelPath)],
                    result(Type::Path),
                    Effectful,
                    RuntimeOp::FsRootReadlink,
                ),
                method(
                    "readlink_result",
                    vec![param("path", Type::RelPath)],
                    result(fs_root_readlink_result_type()),
                    Effectful,
                    RuntimeOp::FsRootReadlinkResult,
                ),
                method(
                    "symlink",
                    vec![
                        labeled_param("target", Type::Path),
                        labeled_param("path", Type::RelPath),
                        default_param("parents", Type::Bool),
                        default_param("overwrite", Type::Bool),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRootSymlink,
                ),
                method(
                    "chmod",
                    vec![param("path", Type::RelPath), param("mode", Type::Int)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRootChmod,
                ),
                method(
                    "rename",
                    vec![
                        labeled_param("from", Type::RelPath),
                        labeled_param("to", Type::RelPath),
                        default_param("replace", Type::Bool),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRootRename,
                ),
                method(
                    "fsync",
                    vec![
                        param("path", Type::RelPath),
                        default_param("durability", Type::Enum(crate::enums::FS_DURABILITY)),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRootFsync,
                ),
                method(
                    "syncfs",
                    Vec::new(),
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRootSyncfs,
                ),
                method(
                    "tempdir",
                    vec![default_param("prefix", Type::Str)],
                    result(fs_root_type()),
                    Effectful,
                    RuntimeOp::FsRootTempdir,
                ),
                fs_root_command(),
                method(
                    "extract",
                    vec![
                        param("source", archive_source_type()),
                        param("dest", Type::RelPath),
                        param("format", archive_enum(ARCHIVE_FORMAT)),
                        default_param("compression", archive_enum(ARCHIVE_COMPRESSION)),
                        default_param("members", Type::List(Box::new(Type::Path))),
                        default_param("strip_components", Type::UInt),
                        default_param("collision", archive_enum(ARCHIVE_COLLISION)),
                        default_param("links", archive_enum(ARCHIVE_LINKS)),
                        default_param("special", archive_enum(ARCHIVE_SPECIAL)),
                        default_param("modes", archive_enum(ARCHIVE_MODES)),
                        default_param("ownership", archive_enum(ARCHIVE_OWNERSHIP)),
                        default_param("max_output", Type::Optional(Box::new(Type::UInt))),
                        default_param("max_entry", Type::Optional(Box::new(Type::UInt))),
                        default_param("max_entries", Type::Optional(Box::new(Type::UInt))),
                    ],
                    archive_result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsRootExtract,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::FsFile,
            methods: method_map(vec![
                method(
                    "close",
                    Vec::new(),
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsFileClose,
                ),
                method(
                    "read_at",
                    vec![param("offset", Type::UInt), param("length", Type::UInt)],
                    result(Type::Bytes),
                    Effectful,
                    RuntimeOp::FsFileReadAt,
                ),
                method(
                    "write_at",
                    vec![param("offset", Type::UInt), param("data", Type::Bytes)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsFileWriteAt,
                ),
                method(
                    "write_at",
                    vec![param("offset", Type::UInt), param("data", Type::Str)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsFileWriteAt,
                ),
                method(
                    "size",
                    Vec::new(),
                    result(Type::Int),
                    Effectful,
                    RuntimeOp::FsFileSize,
                ),
                method(
                    "identity",
                    Vec::new(),
                    result(fs_file_identity_type()),
                    Effectful,
                    RuntimeOp::FsFileIdentity,
                ),
                method(
                    "resize",
                    vec![param("size", Type::UInt)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsFileResize,
                ),
                method(
                    "sync",
                    vec![default_param("durability", Type::Enum(crate::enums::FS_DURABILITY))],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsFileSync,
                ),
                method(
                    "sync_data",
                    Vec::new(),
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsFileSyncData,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::SharedMap,
            methods: method_map(vec![
                method(
                    "length",
                    Vec::new(),
                    result(Type::UInt),
                    Effectful,
                    RuntimeOp::FsMapLen,
                ),
                method(
                    "read_at",
                    vec![param("offset", Type::UInt), param("length", Type::UInt)],
                    result(Type::Bytes),
                    Effectful,
                    RuntimeOp::FsMapReadAt,
                ),
                method(
                    "write_at",
                    vec![param("offset", Type::UInt), param("data", Type::Bytes)],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsMapWriteAt,
                ),
                method(
                    "load_u16",
                    vec![
                        param("offset", Type::UInt),
                        param("order", Type::Enum(crate::enums::FS_MEMORY_ORDER)),
                    ],
                    result(Type::UInt),
                    Effectful,
                    RuntimeOp::FsMapLoadU16,
                ),
                method(
                    "load_u32",
                    vec![
                        param("offset", Type::UInt),
                        param("order", Type::Enum(crate::enums::FS_MEMORY_ORDER)),
                    ],
                    result(Type::UInt),
                    Effectful,
                    RuntimeOp::FsMapLoadU32,
                ),
                method(
                    "store_u16",
                    vec![
                        param("offset", Type::UInt),
                        param("value", Type::UInt),
                        param("order", Type::Enum(crate::enums::FS_MEMORY_ORDER)),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsMapStoreU16,
                ),
                method(
                    "store_u32",
                    vec![
                        param("offset", Type::UInt),
                        param("value", Type::UInt),
                        param("order", Type::Enum(crate::enums::FS_MEMORY_ORDER)),
                    ],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsMapStoreU32,
                ),
                method(
                    "fence",
                    vec![param("order", Type::Enum(crate::enums::FS_MEMORY_ORDER))],
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsMapFence,
                ),
                method(
                    "close",
                    Vec::new(),
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::FsMapClose,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::TcpListener,
            methods: method_map(vec![
                method(
                    "accept",
                    vec![default_param("timeout", Type::Duration)],
                    net_result(Type::TcpConnection),
                    Effectful,
                    RuntimeOp::NetTcpAccept,
                ),
                method(
                    "close",
                    Vec::new(),
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetSocketClose,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::TcpConnection,
            methods: method_map(vec![
                method(
                    "recv",
                    vec![
                        param("max_bytes", Type::Int),
                        default_param("timeout", Type::Duration),
                    ],
                    net_result(Type::Bytes),
                    Effectful,
                    RuntimeOp::NetTcpRecv,
                ),
                method(
                    "send",
                    vec![
                        param("data", Type::Bytes),
                        default_param("timeout", Type::Duration),
                    ],
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetTcpSend,
                ),
                method(
                    "send_some",
                    vec![
                        param("data", Type::Bytes),
                        default_param("timeout", Type::Duration),
                    ],
                    net_result(Type::Int),
                    Effectful,
                    RuntimeOp::NetTcpSendSome,
                ),
                method(
                    "shutdown",
                    vec![default_param("how", Type::Enum(crate::enums::NET_SHUTDOWN))],
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetTcpShutdown,
                ),
                method(
                    "tls_accept",
                    vec![
                        param("cert_chain", Type::Path),
                        param("key", Type::Path),
                        default_param("timeout", Type::Duration),
                        default_param("version", Type::Enum(crate::enums::NET_TLS_VERSION)),
                        default_param("alpn", Type::List(Box::new(Type::Str))),
                        default_param("client_ca", Type::Optional(Box::new(Type::Path))),
                    ],
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetTcpTlsAccept,
                ),
                method(
                    "tls_connect",
                    vec![
                        param("server_name", Type::Str),
                        default_param("ca_certificate", Type::Path),
                        default_param("timeout", Type::Duration),
                        default_param("alpn", Type::List(Box::new(Type::Str))),
                    ],
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetTcpTlsConnect,
                ),
                method(
                    "alpn",
                    vec![],
                    net_result(Type::Optional(Box::new(Type::Str))),
                    Effectful,
                    RuntimeOp::NetTcpAlpn,
                ),
                method(
                    "http2_client",
                    vec![],
                    net_result(Type::Http2Connection),
                    Effectful,
                    RuntimeOp::NetHttp2Client,
                ),
                method(
                    "http2_server",
                    vec![],
                    net_result(Type::Http2Connection),
                    Effectful,
                    RuntimeOp::NetHttp2Server,
                ),
                method(
                    "close",
                    Vec::new(),
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetSocketClose,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::UdpSocket,
            methods: method_map(vec![
                method(
                    "send_to",
                    vec![
                        param("data", Type::Bytes),
                        param("host", Type::Str),
                        param("port", Type::Int),
                    ],
                    net_result(Type::Int),
                    Effectful,
                    RuntimeOp::NetUdpSendTo,
                ),
                method(
                    "recv_from",
                    vec![default_param("timeout", Type::Duration)],
                    net_result(crate::records::udp_datagram_type()),
                    Effectful,
                    RuntimeOp::NetUdpRecvFrom,
                ),
                method(
                    "close",
                    Vec::new(),
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetSocketClose,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Http2Connection,
            methods: method_map(vec![
                method(
                    "next_event",
                    vec![default_param("timeout", Type::Duration)],
                    net_result(Type::Enum(crate::enums::NET_HTTP2_EVENT)),
                    Effectful,
                    RuntimeOp::NetHttp2NextEvent,
                ),
                method(
                    "request",
                    vec![param("method", Type::Str), param("path", Type::Str), param("authority", Type::Str), default_param("headers", Type::List(Box::new(crate::records::net_header_type()))), default_param("end", Type::Bool), default_param("timeout", Type::Duration)],
                    net_result(Type::Int),
                    Effectful,
                    RuntimeOp::NetHttp2Request,
                ),
                method(
                    "respond",
                    vec![param("id", Type::Int), param("status", Type::Int), default_param("headers", Type::List(Box::new(crate::records::net_header_type()))), default_param("end", Type::Bool)],
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetHttp2Respond,
                ),
                method(
                    "send",
                    vec![param("id", Type::Int), param("data", Type::Bytes), default_param("end", Type::Bool), default_param("timeout", Type::Duration)],
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetHttp2Send,
                ),
                method(
                    "send_some",
                    vec![param("id", Type::Int), param("data", Type::Bytes), default_param("end", Type::Bool), default_param("timeout", Type::Duration)],
                    net_result(Type::Int),
                    Effectful,
                    RuntimeOp::NetHttp2SendSome,
                ),
                method(
                    "send_trailers",
                    vec![param("id", Type::Int), param("headers", Type::List(Box::new(crate::records::net_header_type())))],
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetHttp2SendTrailers,
                ),
                method(
                    "reset",
                    vec![param("id", Type::Int), default_param("code", Type::Int)],
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetHttp2Reset,
                ),
                method(
                    "pause",
                    vec![param("id", Type::Int), default_param("paused", Type::Bool)],
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetHttp2Pause,
                ),
                method(
                    "finish",
                    vec![],
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetHttp2Finish,
                ),
                method(
                    "close",
                    vec![],
                    net_result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetSocketClose,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::HttpStream,
            methods: method_map(vec![
                method(
                    "read",
                    vec![param("max_bytes", Type::Int), default_param("timeout", Type::Duration)],
                    net_result(Type::Optional(Box::new(Type::Bytes))),
                    Effectful,
                    RuntimeOp::NetHttpRead,
                ),
                method("close", Vec::new(), net_result(Type::Unit), Effectful, RuntimeOp::NetSocketClose),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::NetJob,
            methods: method_map(vec![
                method(
                    "wait",
                    Vec::new(),
                    result(net_response_type(true)),
                    Effectful,
                    RuntimeOp::NetJobWait,
                ),
                method(
                    "cancel",
                    Vec::new(),
                    result(Type::Unit),
                    Effectful,
                    RuntimeOp::NetJobCancel,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Digest,
            methods: method_map(vec![
                method("hex", Vec::new(), Type::Str, Value, RuntimeOp::DigestHex),
                method(
                    "base64",
                    Vec::new(),
                    Type::Str,
                    Value,
                    RuntimeOp::DigestBase64,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::FsTree,
            methods: method_map(vec![
                method("summary", Vec::new(), fs_tree_summary_type(), Value, RuntimeOp::FsTreeSummary),
                method(
                    "nodes",
                    vec![param("ids", Type::List(Box::new(Type::Int)))],
                    Type::List(Box::new(fs_tree_node_type())),
                    Value,
                    RuntimeOp::FsTreeNodes,
                ),
                method(
                    "children",
                    vec![param("id", Type::Int), param("by", Type::Str), default_param("filter", Type::Str)],
                    Type::List(Box::new(Type::Int)),
                    Value,
                    RuntimeOp::FsTreeChildren,
                ),
                method(
                    "ancestors",
                    vec![param("id", Type::Int)],
                    Type::List(Box::new(Type::Int)),
                    Value,
                    RuntimeOp::FsTreeAncestors,
                ),
                method(
                    "removal",
                    vec![param("ids", Type::List(Box::new(Type::Int)))],
                    fs_tree_removal_type(),
                    Value,
                    RuntimeOp::FsTreeRemoval,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::Regex,
            methods: method_map(vec![
                method(
                    "matches",
                    vec![param("text", Type::Str)],
                    Type::Bool,
                    Value,
                    RuntimeOp::RegexMatches,
                ),
                method(
                    "find",
                    vec![param("text", Type::Str)],
                    Type::List(Box::new(regex_match_type())),
                    Value,
                    RuntimeOp::RegexFind,
                ),
                method(
                    "captures",
                    vec![param("text", Type::Str)],
                    Type::List(Box::new(Type::Str)),
                    Value,
                    RuntimeOp::RegexCaptures,
                ),
                method(
                    "replace",
                    vec![param("text", Type::Str), labeled_param("with", Type::Str)],
                    Type::Str,
                    Value,
                    RuntimeOp::RegexReplace,
                ),
            ]),
        },
        // Only the operations a non-empty list guarantees (`first`, `last`)
        // or survives (`push`, `extend`) are listed here. Anything else
        // called on a `NonEmpty[T]` is the `List` method and returns what
        // that returns.
        MethodReceiverSig {
            receiver: MethodReceiver::NonEmpty,
            methods: method_map(vec![
                method(
                    "first",
                    Vec::new(),
                    Type::BuiltinParameter(BuiltinTypeParameter::Element),
                    Value,
                    RuntimeOp::NonEmptyFirst,
                ),
                method(
                    "last",
                    Vec::new(),
                    Type::BuiltinParameter(BuiltinTypeParameter::Element),
                    Value,
                    RuntimeOp::NonEmptyLast,
                ),
                method(
                    "push",
                    vec![param(
                        "item",
                        Type::BuiltinParameter(BuiltinTypeParameter::Element),
                    )],
                    Type::NonEmpty(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Element,
                    ))),
                    ReceiverUpdate,
                    RuntimeOp::ListPush,
                ),
                method(
                    "extend",
                    vec![param(
                        "other",
                        Type::List(Box::new(Type::BuiltinParameter(
                            BuiltinTypeParameter::Element,
                        ))),
                    )],
                    Type::NonEmpty(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Element,
                    ))),
                    ReceiverUpdate,
                    RuntimeOp::ListExtend,
                ),
            ]),
        },
        // Only the operations that keep a path confined are listed here.
        // Anything else called on a `RelPath` is the `Path` method and
        // returns what that returns.
        MethodReceiverSig {
            receiver: MethodReceiver::RelPath,
            methods: method_map(vec![
                method(
                    "parent",
                    Vec::new(),
                    Type::RelPath,
                    Value,
                    RuntimeOp::PathParent,
                ),
                method(
                    "normalize",
                    Vec::new(),
                    Type::RelPath,
                    Value,
                    RuntimeOp::PathNormalize,
                ),
            ]),
        },
        // `in`, `|`, `&`, and `-` are operators; a set has no method that
        // changes it in place.
        MethodReceiverSig {
            receiver: MethodReceiver::Set,
            methods: method_map(vec![
                method("len", Vec::new(), Type::Int, Value, RuntimeOp::SetLen),
                method(
                    "is_empty",
                    Vec::new(),
                    Type::Bool,
                    Value,
                    RuntimeOp::SetIsEmpty,
                ),
                method(
                    "add",
                    vec![param(
                        "item",
                        Type::BuiltinParameter(BuiltinTypeParameter::Element),
                    )],
                    Type::Set(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Element,
                    ))),
                    ReceiverUpdate,
                    RuntimeOp::SetInsert,
                ),
                method(
                    "remove",
                    vec![param(
                        "item",
                        Type::BuiltinParameter(BuiltinTypeParameter::Element),
                    )],
                    Type::Set(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Element,
                    ))),
                    ReceiverUpdate,
                    RuntimeOp::SetDiscard,
                ),
                method(
                    "to_list",
                    Vec::new(),
                    Type::List(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Element,
                    ))),
                    Value,
                    RuntimeOp::SetToList,
                ),
            ]),
        },
        MethodReceiverSig {
            receiver: MethodReceiver::SqliteDb,
            methods: method_map(vec![
                method("execute", vec![param("sql", Type::Str), default_param("params", Type::List(Box::new(sqlite_cell(true))))], sqlite_result(Type::Int), Effectful, RuntimeOp::SqliteExecute),
                method("query", vec![param("sql", Type::Str), default_param("params", Type::List(Box::new(sqlite_cell(true))))], sqlite_result(sqlite_table()), Effectful, RuntimeOp::SqliteQuery),
                method("begin", vec![default_param("mode", Type::Enum(crate::enums::SQLITE_TRANSACTION_MODE))], sqlite_result(Type::Unit), Effectful, RuntimeOp::SqliteBegin),
                method("commit", Vec::new(), sqlite_result(Type::Unit), Effectful, RuntimeOp::SqliteCommit),
                method("rollback", Vec::new(), sqlite_result(Type::Unit), Effectful, RuntimeOp::SqliteRollback),
                method("in_transaction", Vec::new(), sqlite_result(Type::Bool), Effectful, RuntimeOp::SqliteInTransaction),
                method("close", Vec::new(), sqlite_result(Type::Unit), Effectful, RuntimeOp::SqliteClose),
            ]),
        },
    ];
    for receiver in &mut receivers {
        for method in &mut receiver.methods {
            for overload in &mut method.overloads {
                let variable = Type::BuiltinParameter;
                overload.receiver_ty = match receiver.receiver {
                    MethodReceiver::List => Some(Type::List(Box::new(
                        if overload.sig.op == RuntimeOp::TextJoin {
                            Type::Str
                        } else {
                            variable(BuiltinTypeParameter::Element)
                        },
                    ))),
                    MethodReceiver::Map => Some(Type::Map(
                        Box::new(variable(BuiltinTypeParameter::Key)),
                        Box::new(if overload.sig.op == RuntimeOp::MapPush {
                            Type::List(Box::new(variable(BuiltinTypeParameter::Element)))
                        } else {
                            variable(BuiltinTypeParameter::Value)
                        }),
                    )),
                    MethodReceiver::Stream => Some(Type::Stream(Box::new(variable(
                        BuiltinTypeParameter::Element,
                    )))),
                    MethodReceiver::NonEmpty => Some(Type::NonEmpty(Box::new(variable(
                        BuiltinTypeParameter::Element,
                    )))),
                    MethodReceiver::RelPath => Some(Type::RelPath),
                    MethodReceiver::Set => Some(Type::Set(Box::new(Type::BuiltinParameter(
                        BuiltinTypeParameter::Element,
                    )))),
                    MethodReceiver::Result => Some(Type::Result(
                        Box::new(variable(BuiltinTypeParameter::Element)),
                        Box::new(variable(BuiltinTypeParameter::Error)),
                    )),
                    MethodReceiver::PathConstructor | MethodReceiver::Int | MethodReceiver::Record => None,
                    MethodReceiver::EnvPathList => Some(Type::EnvPathList),
                    MethodReceiver::Path => Some(Type::Path),
                    MethodReceiver::Float => Some(Type::Float),
                    MethodReceiver::Str => Some(Type::Str),
                    MethodReceiver::Bytes => Some(Type::Bytes),
                    MethodReceiver::Status => Some(Type::Status),
                    MethodReceiver::Digest => Some(Type::Digest),
                    MethodReceiver::FsTree => Some(Type::FsTree),
                    MethodReceiver::Regex => Some(Type::Regex),
                    MethodReceiver::ProcessHandle => Some(Type::ProcessHandle),
                    MethodReceiver::NetJob => Some(Type::NetJob),
                    MethodReceiver::FsRoot => Some(Type::FsRoot),
                    MethodReceiver::FsFile => Some(Type::FsFile),
                    MethodReceiver::SharedMap => Some(Type::SharedMap),
                    MethodReceiver::SqliteDb => Some(Type::SqliteDb),
                    MethodReceiver::TcpListener => Some(Type::TcpListener),
                    MethodReceiver::TcpConnection => Some(Type::TcpConnection),
                    MethodReceiver::UdpSocket => Some(Type::UdpSocket),
                    MethodReceiver::HttpStream => Some(Type::HttpStream),
                    MethodReceiver::Http2Connection => Some(Type::Http2Connection),
                };
            }
        }
    }
    receivers
}

fn int_record(names: &[&str]) -> std::collections::BTreeMap<String, Type> {
    names.iter().map(|&name| (name.to_owned(), Type::Int)).collect()
}

fn fs_tree_summary_type() -> Type {
    Type::Record(int_record(&["aliases", "entries", "mounts", "unread"]))
}

fn fs_tree_removal_type() -> Type {
    let mut fields = int_record(&["allocated", "apparent", "entries"]);
    fields.insert("skipped".to_owned(), Type::List(Box::new(Type::Int)));
    Type::Record(fields)
}

fn fs_tree_node_type() -> Type {
    let mut fields = int_record(&["allocated", "apparent", "descendants", "id", "nlink"]);
    fields.extend([
        ("error".to_owned(), Type::Optional(Box::new(Type::Str))),
        ("kind".to_owned(), Type::Str),
        ("modified".to_owned(), Type::Optional(Box::new(Type::Int))),
        ("name".to_owned(), Type::Bytes),
        ("parent".to_owned(), Type::Optional(Box::new(Type::Int))),
        ("state".to_owned(), Type::Str),
    ]);
    Type::Record(fields)
}

fn fs_root_command() -> (&'static str, MethodSig) {
    method(
        "command",
        vec![
            param("path", Type::RelPath),
            param("argv", Type::List(Box::new(Type::Union(vec![Type::Str, Type::Path])))),
            default_param("cwd", Type::Path),
            default_param("env", process_command_environment_type()),
            default_param("stdin", Type::Union(vec![Type::Path, Type::Bytes])),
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
        ],
        result(Type::Command),
        Effectful,
        RuntimeOp::FsRootCommand,
    )
}

fn method(
    name: &'static str,
    params: Vec<ParamSig>,
    return_ty: Type,
    execution: MethodExecution,
    op: RuntimeOp,
) -> (&'static str, MethodSig) {
    method_with_arg_check(name, params, return_ty, execution, op, ApiArgCheck::Standard)
}

fn method_with_arg_check(
    name: &'static str,
    params: Vec<ParamSig>,
    return_ty: Type,
    execution: MethodExecution,
    op: RuntimeOp,
    arg_check: ApiArgCheck,
) -> (&'static str, MethodSig) {
    (
        name,
        MethodSig {
            execution,
            sig: sig_with_arg_check(params, return_ty, execution != Effectful, op, arg_check),
            receiver_ty: None,
        },
    )
}

fn method_map(entries: Vec<(&'static str, MethodSig)>) -> Vec<NamedMethodSigs> {
    let mut methods = Vec::<NamedMethodSigs>::new();
    for (name, method) in entries {
        if let Some(entry) = methods.iter_mut().find(|entry| entry.name == name) {
            entry.overloads.push(method);
        } else {
            methods.push(NamedMethodSigs {
                name,
                overloads: vec![method],
            });
        }
    }
    methods
}

fn bytes_compare_type() -> Type {
    Type::Record(btree_map(vec![
        ("equal".to_string(), Type::Bool),
        ("byte".to_string(), Type::Int),
        ("line".to_string(), Type::Int),
        ("left".to_string(), Type::Int),
        ("right".to_string(), Type::Int),
    ]))
}

pub(in crate::signature) fn cli_token_type() -> Type {
    Type::Record(btree_map(vec![
        ("kind".to_string(), Type::Str),
        ("name".to_string(), Type::Str),
        ("value".to_string(), Type::Str),
    ]))
}

pub(in crate::signature) fn bytes_copy_type() -> Type {
    Type::Record(btree_map(vec![
        ("bytes".to_string(), Type::Int),
        ("blocks".to_string(), Type::Int),
    ]))
}
