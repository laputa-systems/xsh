//! Enums that standard modules declare: closed option sets, and events whose
//! variants each carry one record.
//!
//! A variant is selected only by its target-typed spelling (`.Tar`): the
//! expected type is the parameter, record field or comparison operand that
//! names the enum. Variants are never bare names or module members, so two
//! enums may share a variant name without a collision.

use crate::records;
use crate::types::Type;

pub struct BuiltinEnum {
    pub name: &'static str,
    pub summary: &'static str,
    pub variants: &'static [BuiltinVariant],
}

pub struct BuiltinVariant {
    pub name: &'static str,
    pub summary: &'static str,
    pub wire: Option<&'static str>,
    pub payload: Option<fn() -> Type>,
}

const fn variant(name: &'static str, summary: &'static str) -> BuiltinVariant {
    BuiltinVariant { name, summary, wire: None, payload: None }
}

const fn wired_variant(name: &'static str, wire: &'static str, summary: &'static str) -> BuiltinVariant {
    BuiltinVariant { name, summary, wire: Some(wire), payload: None }
}

const fn event(name: &'static str, payload: fn() -> Type, summary: &'static str) -> BuiltinVariant {
    BuiltinVariant { name, summary, wire: None, payload: Some(payload) }
}

pub const ARCHIVE_FORMAT: &str = "archive.Format";
pub const ARCHIVE_COMPRESSION: &str = "archive.Compression";
pub const COMPRESSION_FORMAT: &str = "compression.Format";
pub const ARCHIVE_COLLISION: &str = "archive.Collision";
pub const ARCHIVE_LINKS: &str = "archive.Links";
pub const ARCHIVE_SPECIAL: &str = "archive.Special";
pub const ARCHIVE_MODES: &str = "archive.Modes";
pub const ARCHIVE_OWNERSHIP: &str = "archive.Ownership";
pub const ARCHIVE_ENTRY_KIND: &str = "archive.EntryKind";
pub const SSH_CERTAINTY: &str = "ssh.Certainty";
pub const SQLITE_OPEN_MODE: &str = "sqlite.OpenMode";
pub const SQLITE_TRANSACTION_MODE: &str = "sqlite.TransactionMode";
pub const FS_DURABILITY: &str = "fs.Durability";
pub const FS_RANGE_MODE: &str = "fs.RangeMode";
pub const FS_MEMORY_ORDER: &str = "fs.MemoryOrder";
pub const NET_SHUTDOWN: &str = "net.Shutdown";
pub const NET_TLS_VERSION: &str = "net.TlsVersion";
pub const NET_HTTP2_EVENT: &str = "net.Http2Event";

static BUILTIN_ENUMS: &[BuiltinEnum] = &[
    BuiltinEnum {
        name: FS_DURABILITY,
        summary: "How far a durable write reaches before the call returns.",
        variants: &[
            variant("Barrier", "The data reaches the drive and is ordered before every write issued after the call, so a crash or power loss never keeps a later write without it; the drive may still hold it in its cache when the call returns. F_BARRIERFSYNC on macOS; fsync elsewhere, which is as strong as Full there."),
            variant("Full", "The data is on stable storage, with the drive's cache flushed, when the call returns. F_FULLFSYNC on macOS; fsync elsewhere."),
        ],
    },
    BuiltinEnum {
        name: FS_RANGE_MODE,
        summary: "What a byte-range lock does to the range.",
        variants: &[
            variant("Shared", "A read lock: other handles may hold shared locks on the range, not an exclusive lock."),
            variant("Exclusive", "A write lock: no other handle may hold a shared or exclusive lock on the range."),
            variant("Unlocked", "Release this handle's lock on the range."),
        ],
    },
    BuiltinEnum {
        name: FS_MEMORY_ORDER,
        summary: "The ordering an atomic access or fence gives its memory operations.",
        variants: &[
            variant("Relaxed", "No ordering or synchronization with other operations; valid for load and store."),
            variant("Acquire", "An acquire order: no later read or write is reordered before it, and it synchronizes with a release store that wrote the value it read. Valid for load and fence."),
            variant("Release", "A release order: no earlier read or write is reordered after it, and it synchronizes with an acquire load that reads the value it stored. Valid for store and fence."),
            variant("AcqRel", "An acquire and a release together. Valid for fence; loads take Acquire and stores take Release."),
            variant("SeqCst", "Sequentially consistent with every other SeqCst operation and fence in the program. Valid for load, store and fence."),
        ],
    },
    BuiltinEnum {
        name: NET_SHUTDOWN,
        summary: "Which directions of a TCP connection a shutdown ends.",
        variants: &[
            variant("Read", "No further bytes are received; reads report end of stream."),
            variant("Write", "The peer reads end of stream after the bytes already written; reading stays open."),
            variant("Both", "Ends both directions."),
        ],
    },
    BuiltinEnum {
        name: NET_TLS_VERSION,
        summary: "The TLS protocol version a server is limited to.",
        variants: &[
            variant("Tls12", "TLS 1.2 only."),
            variant("Tls13", "TLS 1.3 only."),
        ],
    },
    BuiltinEnum {
        name: NET_HTTP2_EVENT,
        summary: "What an HTTP/2 peer did, in the order it did it on each stream.",
        variants: &[
            event("Request", records::http2_request_type, "A client opened the stream id. end is true when the request has no body."),
            event("Response", records::http2_response_type, "The final answer to a request; interim 1xx answers are skipped. end is true when it has no body or trailers."),
            event("Data", records::http2_data_type, "Part of a body. end is true for the last part, which may be empty."),
            event("Trailers", records::http2_trailers_type, "The headers after a body, always the peer's last word on the stream."),
            event("Reset", records::http2_reset_type, "The stream ended early and takes no more calls. code is the peer's HTTP/2 error code; 7 (REFUSED_STREAM) means the peer never handled it, so it is safe to send again."),
            event("Writable", records::http2_writable_type, "A stream whose send_some took less than it was given takes more now."),
            event("Closed", records::http2_closed_type, "The connection ended; no event follows. code is the HTTP/2 error code it ended with, 0 for a normal end."),
        ],
    },
    BuiltinEnum {
        name: SQLITE_OPEN_MODE,
        summary: "How a file database is opened.",
        variants: &[
            variant("ReadOnly", "Open an existing database read-only."),
            variant("ReadWrite", "Open an existing database for reading and writing."),
            variant("Create", "Open for reading and writing, creating the database if needed."),
        ],
    },
    BuiltinEnum {
        name: SQLITE_TRANSACTION_MODE,
        summary: "When a transaction acquires its locks.",
        variants: &[
            variant("Deferred", "Acquire locks when needed."),
            variant("Immediate", "Acquire the write transaction immediately."),
            variant("Exclusive", "Begin an exclusive write transaction."),
        ],
    },
    BuiltinEnum {
        name: ARCHIVE_FORMAT,
        summary: "The container format of an archive.",
        variants: &[
            variant("Tar", "A tar archive: ustar, GNU or pax headers."),
            variant("Zip", "A ZIP archive. It needs a seekable input and compresses its own entries."),
            variant("Cpio", "A cpio archive in the newc (070701) or crc (070702) format."),
        ],
    },
    BuiltinEnum {
        name: ARCHIVE_COMPRESSION,
        summary: "The compression wrapped around an archive or a single file.",
        variants: &[
            variant("Auto", "Detect from the first bytes when reading, from the destination suffix when writing."),
            variant("Plain", "No compression."),
            variant("Gzip", "gzip framing."),
            variant("Bzip2", "bzip2."),
            variant("Xz", "xz."),
            variant("Lzma", "The legacy lzma-alone format."),
            variant("Zstd", "Zstandard."),
        ],
    },
    BuiltinEnum {
        name: COMPRESSION_FORMAT,
        summary: "The format of a compressed stream held in memory.",
        variants: &[
            variant("Gzip", "RFC 1952: a header and a CRC-32 trailer. Decoding accepts concatenated members."),
            variant("Zlib", "RFC 1950: a two-byte header and an Adler-32 trailer."),
            variant("Deflate", "RFC 1951: raw DEFLATE, without a header or a checksum."),
            variant("Zstd", "RFC 8878: one Zstandard frame with a content checksum, which can refer back into a prefix both sides hold."),
        ],
    },
    BuiltinEnum {
        name: ARCHIVE_COLLISION,
        summary: "What to do when a name is already taken.",
        variants: &[
            variant("Refuse", "Fail with Collision and publish nothing."),
            variant("Replace", "Replace an existing file, link or special file; never a directory tree."),
        ],
    },
    BuiltinEnum {
        name: ARCHIVE_LINKS,
        summary: "Which links extraction may create.",
        variants: &[
            variant("Refuse", "Fail on any symbolic or hard link."),
            variant("Contained", "Allow relative symbolic links that stay inside the extraction root and hard links to earlier files of the same extraction."),
            variant("Verbatim", "Create links exactly as stored, including absolute targets. Extraction never follows a link."),
        ],
    },
    BuiltinEnum {
        name: ARCHIVE_SPECIAL,
        summary: "Whether extraction may create FIFOs and device nodes.",
        variants: &[
            variant("Refuse", "Fail on a FIFO, character device or block device."),
            variant("Create", "Create them; a refusal by the kernel is an error."),
        ],
    },
    BuiltinEnum {
        name: ARCHIVE_MODES,
        summary: "Which mode bits extraction applies.",
        variants: &[
            variant("Plain", "Permission bits only (0o777); setuid, setgid and sticky are dropped, and a directory keeps a set-group-ID bit it inherits from its parent on Linux."),
            variant("Exact", "All twelve mode bits as stored."),
        ],
    },
    BuiltinEnum {
        name: ARCHIVE_OWNERSHIP,
        summary: "Whether extraction applies stored owners.",
        variants: &[
            variant("Ignore", "Files belong to the extracting user."),
            variant("Apply", "Apply the stored uid and gid; a refusal by the kernel is an error."),
        ],
    },
    BuiltinEnum {
        name: ARCHIVE_ENTRY_KIND,
        summary: "The kind of an archive member.",
        variants: &[
            variant("File", "A regular file."),
            variant("Directory", "A directory."),
            variant("Symlink", "A symbolic link."),
            variant("Hardlink", "A hard link to another member."),
            variant("Fifo", "A named pipe."),
            variant("CharDevice", "A character device node."),
            variant("BlockDevice", "A block device node."),
            variant("Other", "An entry the format could not classify or this build does not support."),
        ],
    },
    BuiltinEnum {
        name: SSH_CERTAINTY,
        summary: "Whether a failed ssh request may have reached the server.",
        variants: &[
            wired_variant("NotSubmitted", "not-submitted", "The request never reached the server, so retrying is safe."),
            wired_variant("Submitted", "submitted", "The request may have reached the server, so the outcome must be observed before any retry."),
        ],
    },
];

pub fn builtin_enums() -> &'static [BuiltinEnum] {
    BUILTIN_ENUMS
}

pub fn builtin_enum(name: &str) -> Option<&'static BuiltinEnum> {
    BUILTIN_ENUMS.iter().find(|entry| entry.name == name)
}
