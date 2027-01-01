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
pub const HV_REG: &str = "darwin.HvReg";
pub const HV_SYS_REG: &str = "darwin.HvSysReg";
pub const HV_SIMD_REG: &str = "darwin.HvSimdReg";
pub const HV_INTERRUPT: &str = "darwin.HvInterrupt";
pub const HV_EXIT: &str = "darwin.HvExit";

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
        name: HV_REG,
        summary: "A Hypervisor.framework general-purpose register: X0 to X30, PC, CPSR, FPCR and FPSR.",
        variants: &[
            variant("X0", "General-purpose register X0."),
            variant("X1", "General-purpose register X1."),
            variant("X2", "General-purpose register X2."),
            variant("X3", "General-purpose register X3."),
            variant("X4", "General-purpose register X4."),
            variant("X5", "General-purpose register X5."),
            variant("X6", "General-purpose register X6."),
            variant("X7", "General-purpose register X7."),
            variant("X8", "General-purpose register X8."),
            variant("X9", "General-purpose register X9."),
            variant("X10", "General-purpose register X10."),
            variant("X11", "General-purpose register X11."),
            variant("X12", "General-purpose register X12."),
            variant("X13", "General-purpose register X13."),
            variant("X14", "General-purpose register X14."),
            variant("X15", "General-purpose register X15."),
            variant("X16", "General-purpose register X16."),
            variant("X17", "General-purpose register X17."),
            variant("X18", "General-purpose register X18."),
            variant("X19", "General-purpose register X19."),
            variant("X20", "General-purpose register X20."),
            variant("X21", "General-purpose register X21."),
            variant("X22", "General-purpose register X22."),
            variant("X23", "General-purpose register X23."),
            variant("X24", "General-purpose register X24."),
            variant("X25", "General-purpose register X25."),
            variant("X26", "General-purpose register X26."),
            variant("X27", "General-purpose register X27."),
            variant("X28", "General-purpose register X28."),
            variant("X29", "General-purpose register X29."),
            variant("X30", "General-purpose register X30."),
            variant("PC", "The program counter."),
            variant("FPCR", "The floating-point control register."),
            variant("FPSR", "The floating-point status register."),
            variant("CPSR", "The current program status register."),
        ],
    },
    BuiltinEnum {
        name: HV_SIMD_REG,
        summary: "A Hypervisor.framework SIMD and floating-point register, Q0 to Q31.",
        variants: &[
            variant("Q0", "SIMD and floating-point register Q0."),
            variant("Q1", "SIMD and floating-point register Q1."),
            variant("Q2", "SIMD and floating-point register Q2."),
            variant("Q3", "SIMD and floating-point register Q3."),
            variant("Q4", "SIMD and floating-point register Q4."),
            variant("Q5", "SIMD and floating-point register Q5."),
            variant("Q6", "SIMD and floating-point register Q6."),
            variant("Q7", "SIMD and floating-point register Q7."),
            variant("Q8", "SIMD and floating-point register Q8."),
            variant("Q9", "SIMD and floating-point register Q9."),
            variant("Q10", "SIMD and floating-point register Q10."),
            variant("Q11", "SIMD and floating-point register Q11."),
            variant("Q12", "SIMD and floating-point register Q12."),
            variant("Q13", "SIMD and floating-point register Q13."),
            variant("Q14", "SIMD and floating-point register Q14."),
            variant("Q15", "SIMD and floating-point register Q15."),
            variant("Q16", "SIMD and floating-point register Q16."),
            variant("Q17", "SIMD and floating-point register Q17."),
            variant("Q18", "SIMD and floating-point register Q18."),
            variant("Q19", "SIMD and floating-point register Q19."),
            variant("Q20", "SIMD and floating-point register Q20."),
            variant("Q21", "SIMD and floating-point register Q21."),
            variant("Q22", "SIMD and floating-point register Q22."),
            variant("Q23", "SIMD and floating-point register Q23."),
            variant("Q24", "SIMD and floating-point register Q24."),
            variant("Q25", "SIMD and floating-point register Q25."),
            variant("Q26", "SIMD and floating-point register Q26."),
            variant("Q27", "SIMD and floating-point register Q27."),
            variant("Q28", "SIMD and floating-point register Q28."),
            variant("Q29", "SIMD and floating-point register Q29."),
            variant("Q30", "SIMD and floating-point register Q30."),
            variant("Q31", "SIMD and floating-point register Q31."),
        ],
    },
    BuiltinEnum {
        name: HV_SYS_REG,
        summary: "A Hypervisor.framework system register from the HV_SYS_REG_* set.",
        variants: &[
            variant("Dbgbvr0El1", "HV_SYS_REG_DBGBVR0_EL1."),
            variant("Dbgbcr0El1", "HV_SYS_REG_DBGBCR0_EL1."),
            variant("Dbgwvr0El1", "HV_SYS_REG_DBGWVR0_EL1."),
            variant("Dbgwcr0El1", "HV_SYS_REG_DBGWCR0_EL1."),
            variant("Dbgbvr1El1", "HV_SYS_REG_DBGBVR1_EL1."),
            variant("Dbgbcr1El1", "HV_SYS_REG_DBGBCR1_EL1."),
            variant("Dbgwvr1El1", "HV_SYS_REG_DBGWVR1_EL1."),
            variant("Dbgwcr1El1", "HV_SYS_REG_DBGWCR1_EL1."),
            variant("MdccintEl1", "HV_SYS_REG_MDCCINT_EL1."),
            variant("MdscrEl1", "HV_SYS_REG_MDSCR_EL1."),
            variant("Dbgbvr2El1", "HV_SYS_REG_DBGBVR2_EL1."),
            variant("Dbgbcr2El1", "HV_SYS_REG_DBGBCR2_EL1."),
            variant("Dbgwvr2El1", "HV_SYS_REG_DBGWVR2_EL1."),
            variant("Dbgwcr2El1", "HV_SYS_REG_DBGWCR2_EL1."),
            variant("Dbgbvr3El1", "HV_SYS_REG_DBGBVR3_EL1."),
            variant("Dbgbcr3El1", "HV_SYS_REG_DBGBCR3_EL1."),
            variant("Dbgwvr3El1", "HV_SYS_REG_DBGWVR3_EL1."),
            variant("Dbgwcr3El1", "HV_SYS_REG_DBGWCR3_EL1."),
            variant("Dbgbvr4El1", "HV_SYS_REG_DBGBVR4_EL1."),
            variant("Dbgbcr4El1", "HV_SYS_REG_DBGBCR4_EL1."),
            variant("Dbgwvr4El1", "HV_SYS_REG_DBGWVR4_EL1."),
            variant("Dbgwcr4El1", "HV_SYS_REG_DBGWCR4_EL1."),
            variant("Dbgbvr5El1", "HV_SYS_REG_DBGBVR5_EL1."),
            variant("Dbgbcr5El1", "HV_SYS_REG_DBGBCR5_EL1."),
            variant("Dbgwvr5El1", "HV_SYS_REG_DBGWVR5_EL1."),
            variant("Dbgwcr5El1", "HV_SYS_REG_DBGWCR5_EL1."),
            variant("Dbgbvr6El1", "HV_SYS_REG_DBGBVR6_EL1."),
            variant("Dbgbcr6El1", "HV_SYS_REG_DBGBCR6_EL1."),
            variant("Dbgwvr6El1", "HV_SYS_REG_DBGWVR6_EL1."),
            variant("Dbgwcr6El1", "HV_SYS_REG_DBGWCR6_EL1."),
            variant("Dbgbvr7El1", "HV_SYS_REG_DBGBVR7_EL1."),
            variant("Dbgbcr7El1", "HV_SYS_REG_DBGBCR7_EL1."),
            variant("Dbgwvr7El1", "HV_SYS_REG_DBGWVR7_EL1."),
            variant("Dbgwcr7El1", "HV_SYS_REG_DBGWCR7_EL1."),
            variant("Dbgbvr8El1", "HV_SYS_REG_DBGBVR8_EL1."),
            variant("Dbgbcr8El1", "HV_SYS_REG_DBGBCR8_EL1."),
            variant("Dbgwvr8El1", "HV_SYS_REG_DBGWVR8_EL1."),
            variant("Dbgwcr8El1", "HV_SYS_REG_DBGWCR8_EL1."),
            variant("Dbgbvr9El1", "HV_SYS_REG_DBGBVR9_EL1."),
            variant("Dbgbcr9El1", "HV_SYS_REG_DBGBCR9_EL1."),
            variant("Dbgwvr9El1", "HV_SYS_REG_DBGWVR9_EL1."),
            variant("Dbgwcr9El1", "HV_SYS_REG_DBGWCR9_EL1."),
            variant("Dbgbvr10El1", "HV_SYS_REG_DBGBVR10_EL1."),
            variant("Dbgbcr10El1", "HV_SYS_REG_DBGBCR10_EL1."),
            variant("Dbgwvr10El1", "HV_SYS_REG_DBGWVR10_EL1."),
            variant("Dbgwcr10El1", "HV_SYS_REG_DBGWCR10_EL1."),
            variant("Dbgbvr11El1", "HV_SYS_REG_DBGBVR11_EL1."),
            variant("Dbgbcr11El1", "HV_SYS_REG_DBGBCR11_EL1."),
            variant("Dbgwvr11El1", "HV_SYS_REG_DBGWVR11_EL1."),
            variant("Dbgwcr11El1", "HV_SYS_REG_DBGWCR11_EL1."),
            variant("Dbgbvr12El1", "HV_SYS_REG_DBGBVR12_EL1."),
            variant("Dbgbcr12El1", "HV_SYS_REG_DBGBCR12_EL1."),
            variant("Dbgwvr12El1", "HV_SYS_REG_DBGWVR12_EL1."),
            variant("Dbgwcr12El1", "HV_SYS_REG_DBGWCR12_EL1."),
            variant("Dbgbvr13El1", "HV_SYS_REG_DBGBVR13_EL1."),
            variant("Dbgbcr13El1", "HV_SYS_REG_DBGBCR13_EL1."),
            variant("Dbgwvr13El1", "HV_SYS_REG_DBGWVR13_EL1."),
            variant("Dbgwcr13El1", "HV_SYS_REG_DBGWCR13_EL1."),
            variant("Dbgbvr14El1", "HV_SYS_REG_DBGBVR14_EL1."),
            variant("Dbgbcr14El1", "HV_SYS_REG_DBGBCR14_EL1."),
            variant("Dbgwvr14El1", "HV_SYS_REG_DBGWVR14_EL1."),
            variant("Dbgwcr14El1", "HV_SYS_REG_DBGWCR14_EL1."),
            variant("Dbgbvr15El1", "HV_SYS_REG_DBGBVR15_EL1."),
            variant("Dbgbcr15El1", "HV_SYS_REG_DBGBCR15_EL1."),
            variant("Dbgwvr15El1", "HV_SYS_REG_DBGWVR15_EL1."),
            variant("Dbgwcr15El1", "HV_SYS_REG_DBGWCR15_EL1."),
            variant("MidrEl1", "HV_SYS_REG_MIDR_EL1."),
            variant("MpidrEl1", "HV_SYS_REG_MPIDR_EL1."),
            variant("IdAa64Pfr0El1", "HV_SYS_REG_ID_AA64PFR0_EL1."),
            variant("IdAa64Pfr1El1", "HV_SYS_REG_ID_AA64PFR1_EL1."),
            variant("IdAa64Pfr2El1", "HV_SYS_REG_ID_AA64PFR2_EL1."),
            variant("IdAa64Zfr0El1", "HV_SYS_REG_ID_AA64ZFR0_EL1."),
            variant("IdAa64Smfr0El1", "HV_SYS_REG_ID_AA64SMFR0_EL1."),
            variant("IdAa64Dfr0El1", "HV_SYS_REG_ID_AA64DFR0_EL1."),
            variant("IdAa64Dfr1El1", "HV_SYS_REG_ID_AA64DFR1_EL1."),
            variant("IdAa64Isar0El1", "HV_SYS_REG_ID_AA64ISAR0_EL1."),
            variant("IdAa64Isar1El1", "HV_SYS_REG_ID_AA64ISAR1_EL1."),
            variant("IdAa64Isar2El1", "HV_SYS_REG_ID_AA64ISAR2_EL1."),
            variant("IdAa64Mmfr0El1", "HV_SYS_REG_ID_AA64MMFR0_EL1."),
            variant("IdAa64Mmfr1El1", "HV_SYS_REG_ID_AA64MMFR1_EL1."),
            variant("IdAa64Mmfr2El1", "HV_SYS_REG_ID_AA64MMFR2_EL1."),
            variant("IdAa64Mmfr3El1", "HV_SYS_REG_ID_AA64MMFR3_EL1."),
            variant("IdAa64Mmfr4El1", "HV_SYS_REG_ID_AA64MMFR4_EL1."),
            variant("SctlrEl1", "HV_SYS_REG_SCTLR_EL1."),
            variant("ActlrEl1", "HV_SYS_REG_ACTLR_EL1."),
            variant("CpacrEl1", "HV_SYS_REG_CPACR_EL1."),
            variant("SmpriEl1", "HV_SYS_REG_SMPRI_EL1."),
            variant("SmcrEl1", "HV_SYS_REG_SMCR_EL1."),
            variant("Ttbr0El1", "HV_SYS_REG_TTBR0_EL1."),
            variant("Ttbr1El1", "HV_SYS_REG_TTBR1_EL1."),
            variant("TcrEl1", "HV_SYS_REG_TCR_EL1."),
            variant("ApiakeyloEl1", "HV_SYS_REG_APIAKEYLO_EL1."),
            variant("ApiakeyhiEl1", "HV_SYS_REG_APIAKEYHI_EL1."),
            variant("ApibkeyloEl1", "HV_SYS_REG_APIBKEYLO_EL1."),
            variant("ApibkeyhiEl1", "HV_SYS_REG_APIBKEYHI_EL1."),
            variant("ApdakeyloEl1", "HV_SYS_REG_APDAKEYLO_EL1."),
            variant("ApdakeyhiEl1", "HV_SYS_REG_APDAKEYHI_EL1."),
            variant("ApdbkeyloEl1", "HV_SYS_REG_APDBKEYLO_EL1."),
            variant("ApdbkeyhiEl1", "HV_SYS_REG_APDBKEYHI_EL1."),
            variant("ApgakeyloEl1", "HV_SYS_REG_APGAKEYLO_EL1."),
            variant("ApgakeyhiEl1", "HV_SYS_REG_APGAKEYHI_EL1."),
            variant("SpsrEl1", "HV_SYS_REG_SPSR_EL1."),
            variant("ElrEl1", "HV_SYS_REG_ELR_EL1."),
            variant("SpEl0", "HV_SYS_REG_SP_EL0."),
            variant("Afsr0El1", "HV_SYS_REG_AFSR0_EL1."),
            variant("Afsr1El1", "HV_SYS_REG_AFSR1_EL1."),
            variant("EsrEl1", "HV_SYS_REG_ESR_EL1."),
            variant("FarEl1", "HV_SYS_REG_FAR_EL1."),
            variant("ParEl1", "HV_SYS_REG_PAR_EL1."),
            variant("MairEl1", "HV_SYS_REG_MAIR_EL1."),
            variant("AmairEl1", "HV_SYS_REG_AMAIR_EL1."),
            variant("VbarEl1", "HV_SYS_REG_VBAR_EL1."),
            variant("ContextidrEl1", "HV_SYS_REG_CONTEXTIDR_EL1."),
            variant("TpidrEl1", "HV_SYS_REG_TPIDR_EL1."),
            variant("ScxtnumEl1", "HV_SYS_REG_SCXTNUM_EL1."),
            variant("CntkctlEl1", "HV_SYS_REG_CNTKCTL_EL1."),
            variant("CsselrEl1", "HV_SYS_REG_CSSELR_EL1."),
            variant("TpidrEl0", "HV_SYS_REG_TPIDR_EL0."),
            variant("TpidrroEl0", "HV_SYS_REG_TPIDRRO_EL0."),
            variant("Tpidr2El0", "HV_SYS_REG_TPIDR2_EL0."),
            variant("ScxtnumEl0", "HV_SYS_REG_SCXTNUM_EL0."),
            variant("CntvCtlEl0", "HV_SYS_REG_CNTV_CTL_EL0."),
            variant("CntvCvalEl0", "HV_SYS_REG_CNTV_CVAL_EL0."),
            variant("SpEl1", "HV_SYS_REG_SP_EL1."),
            variant("CntpCtlEl0", "HV_SYS_REG_CNTP_CTL_EL0."),
            variant("CntpCvalEl0", "HV_SYS_REG_CNTP_CVAL_EL0."),
            variant("CntpTvalEl0", "HV_SYS_REG_CNTP_TVAL_EL0."),
            variant("CnthctlEl2", "HV_SYS_REG_CNTHCTL_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("CnthpCtlEl2", "HV_SYS_REG_CNTHP_CTL_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("CnthpCvalEl2", "HV_SYS_REG_CNTHP_CVAL_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("CnthpTvalEl2", "HV_SYS_REG_CNTHP_TVAL_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("CntvoffEl2", "HV_SYS_REG_CNTVOFF_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("CptrEl2", "HV_SYS_REG_CPTR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("ElrEl2", "HV_SYS_REG_ELR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("EsrEl2", "HV_SYS_REG_ESR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("FarEl2", "HV_SYS_REG_FAR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("HcrEl2", "HV_SYS_REG_HCR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("HpfarEl2", "HV_SYS_REG_HPFAR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("MairEl2", "HV_SYS_REG_MAIR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("MdcrEl2", "HV_SYS_REG_MDCR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("SctlrEl2", "HV_SYS_REG_SCTLR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("SpsrEl2", "HV_SYS_REG_SPSR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("SpEl2", "HV_SYS_REG_SP_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("TcrEl2", "HV_SYS_REG_TCR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("TpidrEl2", "HV_SYS_REG_TPIDR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("Ttbr0El2", "HV_SYS_REG_TTBR0_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("Ttbr1El2", "HV_SYS_REG_TTBR1_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("VbarEl2", "HV_SYS_REG_VBAR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("VmpidrEl2", "HV_SYS_REG_VMPIDR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("VpidrEl2", "HV_SYS_REG_VPIDR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("VtcrEl2", "HV_SYS_REG_VTCR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
            variant("VttbrEl2", "HV_SYS_REG_VTTBR_EL2. Returns HvError.Unsupported when EL2 is not enabled for the VM."),
        ],
    },
    BuiltinEnum {
        name: HV_INTERRUPT,
        summary: "Which virtual interrupt line a vCPU presents.",
        variants: &[
            variant("Irq", "The virtual IRQ line."),
            variant("Fiq", "The virtual FIQ line."),
        ],
    },
    BuiltinEnum {
        name: HV_EXIT,
        summary: "Why a vCPU returned to its host thread.",
        variants: &[
            variant("Canceled", "The run was ended by hv_stop."),
            event("Exception", crate::records::hv_exception_type, "The guest raised an exception to a higher exception level, such as HVC, a data abort or a trapped instruction."),
            variant("VtimerActivated", "The virtual timer became pending; the virtual timer is masked until hv_set_vtimer_mask clears the mask."),
            variant("Unknown", "Hypervisor.framework reported an exit reason it could not determine."),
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
