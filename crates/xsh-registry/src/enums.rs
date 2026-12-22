//! Payload-free enums that standard modules declare for their closed option sets.
//!
//! A variant is selected only by its target-typed spelling (`.Tar`): the
//! expected type is the parameter, record field or comparison operand that
//! names the enum. Variants are never bare names or module members, so two
//! enums may share a variant name without a collision.

pub struct BuiltinEnum {
    pub name: &'static str,
    pub summary: &'static str,
    pub variants: &'static [BuiltinVariant],
}

pub struct BuiltinVariant {
    pub name: &'static str,
    pub summary: &'static str,
    pub wire: Option<&'static str>,
}

const fn variant(name: &'static str, summary: &'static str) -> BuiltinVariant {
    BuiltinVariant { name, summary, wire: None }
}

const fn wired_variant(name: &'static str, wire: &'static str, summary: &'static str) -> BuiltinVariant {
    BuiltinVariant { name, summary, wire: Some(wire) }
}

pub const ARCHIVE_FORMAT: &str = "archive.Format";
pub const ARCHIVE_COMPRESSION: &str = "archive.Compression";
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
pub const NET_SHUTDOWN: &str = "net.Shutdown";
pub const NET_TLS_VERSION: &str = "net.TlsVersion";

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
