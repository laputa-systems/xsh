use crate::types::Type;

/// The built-in error facet vocabulary: the cross-family categories that
/// `is Facet` and `Err(is Facet)` patterns match. Built-in families and host
/// operations implement only these facets. User `error` declarations may name
/// these or declare their own, and facets always compare by name, so a user
/// variant declared `: NotFound` matches `is NotFound` like a missing file does.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub enum ErrorFacet {
    NotFound,
    PermissionDenied,
    NonzeroExit,
    Signal,
    Timeout,
    Canceled,
    CaptureLimit,
    InvalidData,
    HostIo,
    ProcessFailure,
    MissingExport,
    MismatchedExport,
    UnexpectedExport,
}

impl ErrorFacet {
    pub const ALL: &'static [Self] = &[
        Self::NotFound,
        Self::PermissionDenied,
        Self::NonzeroExit,
        Self::Signal,
        Self::Timeout,
        Self::Canceled,
        Self::CaptureLimit,
        Self::InvalidData,
        Self::HostIo,
        Self::ProcessFailure,
        Self::MissingExport,
        Self::MismatchedExport,
        Self::UnexpectedExport,
    ];

    /// The source spelling in `is Facet` patterns and `error` declarations.
    pub const fn name(self) -> &'static str {
        match self {
            Self::NotFound => "NotFound",
            Self::PermissionDenied => "PermissionDenied",
            Self::NonzeroExit => "NonzeroExit",
            Self::Signal => "Signal",
            Self::Timeout => "Timeout",
            Self::Canceled => "Canceled",
            Self::CaptureLimit => "CaptureLimit",
            Self::InvalidData => "InvalidData",
            Self::HostIo => "HostIo",
            Self::ProcessFailure => "ProcessFailure",
            Self::MissingExport => "MissingExport",
            Self::MismatchedExport => "MismatchedExport",
            Self::UnexpectedExport => "UnexpectedExport",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|facet| facet.name() == name)
    }

    /// What a failure implementing the facet means.
    pub const fn summary(self) -> &'static str {
        match self {
            Self::NotFound => "The target file, path, or command does not exist.",
            Self::PermissionDenied => "The host refused access to the target.",
            Self::NonzeroExit => "A process exited with a nonzero status.",
            Self::Signal => "A process was terminated by a signal.",
            Self::Timeout => "The operation exceeded its time limit.",
            Self::Canceled => "Process work was canceled before it completed.",
            Self::CaptureLimit => "Captured process output exceeded its limit.",
            Self::InvalidData => {
                "Data was malformed, such as invalid UTF-8 or a NUL byte in a target."
            }
            Self::HostIo => "Any other host I/O failure.",
            Self::ProcessFailure => "A process could not be spawned, executed, or completed.",
            Self::MissingExport => "A module lacks an export its contract requires.",
            Self::MismatchedExport => {
                "A module export has another kind or signature than its contract declares."
            }
            Self::UnexpectedExport => "A module has an export its exact contract does not list.",
        }
    }

    /// The module-contract check that raises the facet, for facets no
    /// built-in family variant or host OS error implements.
    pub const fn contract_check_source(self) -> Option<&'static str> {
        match self {
            Self::MissingExport => {
                Some("a failed `.require(Contract)` on a module without a required export")
            }
            Self::MismatchedExport => Some(
                "a failed `.require(Contract)` on a module whose export differs from the contract",
            ),
            Self::UnexpectedExport => Some(
                "a failed `.require(Contract)` on a module with an export outside an `exact module` contract",
            ),
            _ => None,
        }
    }

    /// The facet a host operation's OS error implements. Filesystem, path, and
    /// OS calls outside process forms carry exactly this one facet.
    pub fn of_host_io(kind: std::io::ErrorKind) -> Self {
        HOST_IO_FACETS
            .iter()
            .find(|(host_kind, _)| *host_kind == kind)
            .map_or(Self::HostIo, |(_, facet)| *facet)
    }

    /// The OS error kinds `of_host_io` maps onto this facet by name. `HostIo`
    /// lists none here because it receives every unlisted kind.
    pub fn host_io_kinds(self) -> impl Iterator<Item = std::io::ErrorKind> {
        HOST_IO_FACETS
            .iter()
            .filter(move |(_, facet)| *facet == self)
            .map(|(kind, _)| *kind)
    }
}

const HOST_IO_FACETS: &[(std::io::ErrorKind, ErrorFacet)] = &[
    (std::io::ErrorKind::NotFound, ErrorFacet::NotFound),
    (
        std::io::ErrorKind::PermissionDenied,
        ErrorFacet::PermissionDenied,
    ),
    (std::io::ErrorKind::TimedOut, ErrorFacet::Timeout),
    (std::io::ErrorKind::InvalidData, ErrorFacet::InvalidData),
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ErrorField {
    pub name: &'static str,
    pub ty: Type,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ErrorVariant {
    pub name: &'static str,
    pub facets: &'static [ErrorFacet],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ErrorFamily {
    pub name: &'static str,
    pub fields: Vec<ErrorField>,
    pub variants: &'static [ErrorVariant],
}

pub fn builtin_error_families() -> Vec<ErrorFamily> {
    vec![
        process_error_family(),
        net_error_family(),
        assertion_error_family(),
        codec_error_family(),
        archive_error_family(),
        ssh_error_family(),
        sqlite_error_family(),
    ]
}

pub fn process_error_family() -> ErrorFamily {
    ErrorFamily {
        name: "ProcessError",
        fields: vec![
            ErrorField {
                name: "message",
                ty: Type::Str,
            },
            ErrorField {
                name: "status",
                ty: Type::Optional(Box::new(Type::Status)),
            },
        ],
        variants: PROCESS_ERROR_VARIANTS,
    }
}

/// The facets a `ProcessError` variant implements. Fails loudly on a name
/// outside the family because runtime variant names come from a closed table.
pub fn process_error_facets(variant: &str) -> &'static [ErrorFacet] {
    PROCESS_ERROR_VARIANTS
        .iter()
        .find(|candidate| candidate.name == variant)
        .unwrap_or_else(|| panic!("`{variant}` is not a ProcessError variant"))
        .facets
}

pub const PROCESS_ERROR_VARIANTS: &[ErrorVariant] = &[
    ErrorVariant {
        name: "NotFound",
        facets: &[ErrorFacet::NotFound],
    },
    ErrorVariant {
        name: "PermissionDenied",
        facets: &[ErrorFacet::PermissionDenied],
    },
    ErrorVariant {
        name: "NonzeroExit",
        facets: &[ErrorFacet::NonzeroExit],
    },
    ErrorVariant {
        name: "UnexpectedExit",
        facets: &[ErrorFacet::ProcessFailure],
    },
    ErrorVariant {
        name: "Signal",
        facets: &[ErrorFacet::Signal],
    },
    ErrorVariant {
        name: "Timeout",
        facets: &[ErrorFacet::Timeout],
    },
    ErrorVariant {
        name: "Canceled",
        facets: &[ErrorFacet::Canceled],
    },
    ErrorVariant {
        name: "CaptureLimit",
        facets: &[ErrorFacet::CaptureLimit],
    },
    ErrorVariant {
        name: "InvalidUtf8",
        facets: &[ErrorFacet::InvalidData],
    },
    ErrorVariant {
        name: "PipelineFailure",
        facets: &[ErrorFacet::ProcessFailure],
    },
    ErrorVariant {
        name: "ExecFailure",
        facets: &[ErrorFacet::ProcessFailure],
    },
    ErrorVariant {
        name: "Spawn",
        facets: &[ErrorFacet::ProcessFailure],
    },
    ErrorVariant {
        name: "Io",
        facets: &[ErrorFacet::HostIo],
    },
    ErrorVariant {
        name: "Redirection",
        facets: &[ErrorFacet::HostIo],
    },
    ErrorVariant {
        name: "InvalidTarget",
        facets: &[ErrorFacet::InvalidData],
    },
    ErrorVariant {
        name: "Unknown",
        facets: &[],
    },
];

/// The failures of the `net` module. A network failure is a variant, so a
/// caller branches on what went wrong instead of on message text: `Dns` for a
/// name that does not resolve, `Connect` for a refused or unreachable peer,
/// `ConnectTimeout` and `Timeout` for the phase that ran out of time,
/// `Certificate` for a peer certificate that was rejected and `Tls` for any
/// other handshake failure, `TrustStore` for an unusable CA file,
/// `EmptyReply` for a connection closed before a response, `Status` for a
/// response the request asked to treat as a failure (`status` carries its
/// code), `Redirect` for a redirect that was not followed, `Unsupported` for
/// a scheme or method the module does not send, `Write` for a failure on the
/// destination file, `Io` for a failure on an established connection, and
/// `Other` for the rest, such as a request refused before it was sent.
pub fn net_error_family() -> ErrorFamily {
    ErrorFamily {
        name: "NetError",
        fields: vec![
            ErrorField {
                name: "message",
                ty: Type::Str,
            },
            ErrorField {
                name: "status",
                ty: Type::Optional(Box::new(Type::Int)),
            },
        ],
        variants: NET_ERROR_VARIANTS,
    }
}

/// The facets a `NetError` variant implements. Fails loudly on a name outside
/// the family because runtime variant names come from a closed table.
pub fn net_error_facets(variant: &str) -> &'static [ErrorFacet] {
    NET_ERROR_VARIANTS
        .iter()
        .find(|candidate| candidate.name == variant)
        .unwrap_or_else(|| panic!("`{variant}` is not a NetError variant"))
        .facets
}

pub const NET_ERROR_VARIANTS: &[ErrorVariant] = &[
    ErrorVariant { name: "Hardware", facets: &[] },
    ErrorVariant {
        name: "Dns",
        facets: &[],
    },
    ErrorVariant {
        name: "Connect",
        facets: &[],
    },
    ErrorVariant {
        name: "ConnectTimeout",
        facets: &[ErrorFacet::Timeout],
    },
    ErrorVariant {
        name: "Timeout",
        facets: &[ErrorFacet::Timeout],
    },
    ErrorVariant {
        name: "Tls",
        facets: &[],
    },
    ErrorVariant {
        name: "Certificate",
        facets: &[],
    },
    ErrorVariant {
        name: "TrustStore",
        facets: &[],
    },
    ErrorVariant {
        name: "EmptyReply",
        facets: &[],
    },
    ErrorVariant {
        name: "Status",
        facets: &[],
    },
    ErrorVariant {
        name: "Redirect",
        facets: &[],
    },
    ErrorVariant {
        name: "Unsupported",
        facets: &[],
    },
    ErrorVariant {
        name: "Write",
        facets: &[ErrorFacet::HostIo],
    },
    ErrorVariant {
        name: "Io",
        facets: &[],
    },
    ErrorVariant {
        name: "Other",
        facets: &[],
    },
];

pub fn assertion_error_family() -> ErrorFamily {
    ErrorFamily {
        name: "AssertionError",
        fields: vec![ErrorField {
            name: "message",
            ty: Type::Str,
        }],
        variants: &[ErrorVariant {
            name: "Failed",
            facets: &[],
        }],
    }
}

pub fn codec_error_family() -> ErrorFamily {
    ErrorFamily {
        name: "CodecError",
        fields: vec![
            ErrorField { name: "message", ty: Type::Str },
            ErrorField { name: "format", ty: Type::Str },
            ErrorField { name: "input_path", ty: Type::Optional(Box::new(Type::Path)) },
            ErrorField { name: "line", ty: Type::Optional(Box::new(Type::UInt)) },
            ErrorField { name: "column", ty: Type::Optional(Box::new(Type::UInt)) },
            ErrorField { name: "offset", ty: Type::Optional(Box::new(Type::UInt)) },
            ErrorField { name: "value_path", ty: Type::Optional(Box::new(Type::Str)) },
        ],
        variants: CODEC_ERROR_VARIANTS,
    }
}

pub const CODEC_ERROR_VARIANTS: &[ErrorVariant] = &[
    ErrorVariant { name: "Syntax", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "Encoding", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "Schema", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "UnsupportedFormat", facets: &[] },
    ErrorVariant { name: "UnsupportedValue", facets: &[] },
    ErrorVariant { name: "Overflow", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "DuplicateKey", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "Limit", facets: &[ErrorFacet::CaptureLimit] },
    ErrorVariant { name: "Options", facets: &[] },
];

pub fn archive_error_family() -> ErrorFamily {
    ErrorFamily {
        name: "ArchiveError",
        fields: vec![
            ErrorField { name: "message", ty: Type::Str },
            ErrorField { name: "format", ty: Type::Optional(Box::new(Type::Enum(crate::enums::ARCHIVE_FORMAT))) },
            ErrorField { name: "entry", ty: Type::Optional(Box::new(Type::Path)) },
            ErrorField { name: "offset", ty: Type::Optional(Box::new(Type::UInt)) },
        ],
        variants: ARCHIVE_ERROR_VARIANTS,
    }
}

pub const ARCHIVE_ERROR_VARIANTS: &[ErrorVariant] = &[
    ErrorVariant { name: "Open", facets: HOST_IO_VARIANT_FACETS },
    ErrorVariant { name: "Io", facets: HOST_IO_VARIANT_FACETS },
    ErrorVariant { name: "Corrupt", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "Truncated", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "Unsupported", facets: &[] },
    ErrorVariant { name: "NeedsSeek", facets: &[] },
    ErrorVariant { name: "Unsafe", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "Collision", facets: &[] },
    ErrorVariant { name: "Limit", facets: &[ErrorFacet::CaptureLimit] },
    ErrorVariant { name: "Canceled", facets: &[ErrorFacet::Canceled] },
    ErrorVariant { name: "Options", facets: &[] },
];

/// The failures of the `ssh` module. `certainty` is `ssh.Certainty.NotSubmitted`
/// when the failed request never reached the server, so retrying is safe, and
/// `ssh.Certainty.Submitted` when it may have, so the outcome must be observed
/// before any retry. A remote nonzero exit status or signal is a result, never an error.
pub fn ssh_error_family() -> ErrorFamily {
    ErrorFamily {
        name: "SshError",
        fields: vec![
            ErrorField { name: "message", ty: Type::Str },
            ErrorField { name: "certainty", ty: Type::Enum(crate::enums::SSH_CERTAINTY) },
        ],
        variants: SSH_ERROR_VARIANTS,
    }
}

pub fn sqlite_error_family() -> ErrorFamily {
    ErrorFamily {
        name: "SqliteError",
        fields: vec![
            ErrorField { name: "message", ty: Type::Str },
            ErrorField { name: "operation", ty: Type::Str },
            ErrorField { name: "code", ty: Type::Optional(Box::new(Type::Int)) },
            ErrorField { name: "extended_code", ty: Type::Optional(Box::new(Type::Int)) },
        ],
        variants: SQLITE_ERROR_VARIANTS,
    }
}

pub const SQLITE_ERROR_VARIANTS: &[ErrorVariant] = &[
    ErrorVariant { name: "InvalidArgument", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "Closed", facets: &[] },
    ErrorVariant { name: "Busy", facets: &[] },
    ErrorVariant { name: "Constraint", facets: &[] },
    ErrorVariant { name: "Open", facets: &[ErrorFacet::HostIo] },
    ErrorVariant { name: "InvalidData", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "Canceled", facets: &[ErrorFacet::Canceled] },
    ErrorVariant { name: "Limit", facets: &[ErrorFacet::CaptureLimit] },
    ErrorVariant { name: "Engine", facets: &[ErrorFacet::HostIo] },
];

pub const SSH_ERROR_VARIANTS: &[ErrorVariant] = &[
    ErrorVariant { name: "Options", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "HostKeyMismatch", facets: &[] },
    ErrorVariant { name: "HostKeyUnknown", facets: &[] },
    ErrorVariant { name: "HostKeyRevoked", facets: &[] },
    ErrorVariant { name: "HostKeyInvalid", facets: &[] },
    ErrorVariant { name: "TrustMaterial", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "Algorithm", facets: &[] },
    ErrorVariant { name: "Hardware", facets: &[] },
    ErrorVariant { name: "Key", facets: &[ErrorFacet::InvalidData] },
    ErrorVariant { name: "Authentication", facets: &[ErrorFacet::PermissionDenied] },
    ErrorVariant { name: "Rejected", facets: &[] },
    ErrorVariant { name: "Channel", facets: &[] },
    ErrorVariant { name: "Protocol", facets: &[] },
    ErrorVariant { name: "Transport", facets: &[] },
    ErrorVariant { name: "Timeout", facets: &[ErrorFacet::Timeout] },
    ErrorVariant { name: "Canceled", facets: &[ErrorFacet::Canceled] },
    ErrorVariant { name: "OutputLimit", facets: &[ErrorFacet::CaptureLimit] },
    ErrorVariant { name: "Unusable", facets: &[] },
    ErrorVariant { name: "Busy", facets: &[] },
    ErrorVariant { name: "Session", facets: &[] },
    ErrorVariant { name: "Local", facets: HOST_IO_VARIANT_FACETS },
    ErrorVariant { name: "Disabled", facets: &[] },
];

/// What each `SshError` variant means, in `SSH_ERROR_VARIANTS` order. `xsht api error:SshError`
/// prints these.
pub const SSH_ERROR_VARIANT_SUMMARIES: &[(&str, &str)] = &[
    ("Options", "An option is missing, has the wrong type or is out of range, a command string holds NUL, or an env name or value cannot be sent."),
    ("HostKeyMismatch", "The server's host key is not the pinned or listed one, at connect or at a later key exchange."),
    ("HostKeyUnknown", "No known_hosts entry names the endpoint."),
    ("HostKeyRevoked", "known_hosts marks the server's host key @revoked."),
    ("HostKeyInvalid", "The server's host key or its signature over the exchange does not verify."),
    ("TrustMaterial", "A fingerprint or known_hosts file is malformed, missing, or uses hashed names or @cert-authority."),
    ("Algorithm", "The server offers no supported key exchange, ssh-ed25519 host key, AEAD cipher or none compression, or no strict key exchange."),
    ("Hardware", "The processor lacks a feature the cryptographic provider requires."),
    ("Key", "The key file is unusable, encrypted or not Ed25519, or the agent cannot supply the identity or its signature."),
    ("Authentication", "The server refused the identity."),
    ("Rejected", "The server refused an env or exec request; the command did not run."),
    ("Channel", "The server refused or broke the session channel."),
    ("Protocol", "The server violated the SSH protocol or a client bound."),
    ("Transport", "The connection failed or ended."),
    ("Timeout", "A deadline passed."),
    ("Canceled", "A signal cancelled the operation."),
    ("OutputLimit", "A captured stream passed max_output."),
    ("Unusable", "An earlier failure left the session in an unknown state."),
    ("Busy", "Another call is using the session."),
    ("Session", "The session is closed or unknown."),
    ("Local", "A local stdin, stdout or stderr path cannot be opened or written."),
    ("Disabled", "This build has no ssh feature."),
];

/// What a built-in error family is, for the families that document it.
pub fn error_family_summary(family: &str) -> Option<&'static str> {
    match family {
        "SshError" => Some("The failures of the ssh module; a remote nonzero exit status or signal is a result, never an error. Every variant carries certainty: ssh.Certainty.NotSubmitted when the failed request never reached the server, so retrying is safe, and ssh.Certainty.Submitted when it may have, so the outcome must be observed before any retry."),
        _ => None,
    }
}

/// What one variant of a built-in error family means, where the family documents it.
pub fn error_variant_summary(family: &str, variant: &str) -> Option<&'static str> {
    let summaries = match family {
        "SshError" => SSH_ERROR_VARIANT_SUMMARIES,
        _ => return None,
    };
    summaries
        .iter()
        .find(|(name, _)| *name == variant)
        .map(|(_, summary)| *summary)
}

const HOST_IO_VARIANT_FACETS: &[ErrorFacet] = &[
    ErrorFacet::NotFound,
    ErrorFacet::PermissionDenied,
    ErrorFacet::Timeout,
    ErrorFacet::InvalidData,
    ErrorFacet::HostIo,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ssh_error_variant_has_one_summary_in_order() {
        let documented: Vec<&str> = SSH_ERROR_VARIANT_SUMMARIES.iter().map(|(name, _)| *name).collect();
        let variants: Vec<&str> = SSH_ERROR_VARIANTS.iter().map(|variant| variant.name).collect();
        assert_eq!(documented, variants);
        for (name, summary) in SSH_ERROR_VARIANT_SUMMARIES {
            assert!(summary.ends_with('.') && summary.len() > 10, "{name}: {summary}");
            assert_eq!(error_variant_summary("SshError", name), Some(*summary));
        }
        assert!(error_family_summary("SshError").is_some());
    }

    #[test]
    fn facet_names_round_trip() {
        for facet in ErrorFacet::ALL {
            assert_eq!(ErrorFacet::from_name(facet.name()), Some(*facet));
        }
        assert_eq!(ErrorFacet::from_name("Missing"), None);
    }

    #[test]
    fn every_facet_is_implemented_by_a_builtin_source() {
        for facet in ErrorFacet::ALL {
            let by_variant = builtin_error_families().iter().any(|family| {
                family
                    .variants
                    .iter()
                    .any(|variant| variant.facets.contains(facet))
            });
            let by_host = *facet == ErrorFacet::HostIo || facet.host_io_kinds().next().is_some();
            // A failed module contract check raises a plain `Error`, not a
            // family variant, so its facets name that check as their source.
            let by_contract_check = facet.contract_check_source().is_some();
            assert!(
                by_variant || by_host || by_contract_check,
                "{} has no built-in source",
                facet.name()
            );
        }
    }

    #[test]
    fn host_io_errors_map_onto_one_facet() {
        assert_eq!(
            ErrorFacet::of_host_io(std::io::ErrorKind::NotFound),
            ErrorFacet::NotFound
        );
        assert_eq!(
            ErrorFacet::of_host_io(std::io::ErrorKind::TimedOut),
            ErrorFacet::Timeout
        );
        assert_eq!(
            ErrorFacet::of_host_io(std::io::ErrorKind::AlreadyExists),
            ErrorFacet::HostIo
        );
    }
}
