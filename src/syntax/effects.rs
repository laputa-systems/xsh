//! The API-to-effect table is defined in Lean, in
//! `formal/Xsh/Effects/ApiClassification.lean`: the effects that a
//! standard-library call and a method call require of their caller.
//! `formal/scripts/ExportEffects.lean` writes the Rust copy (`effects/table.rs`),
//! and the test here renders that copy back into Lean and requires the result
//! to match the definition, apart from layout and comments.

use crate::syntax::node::Effect;
use xsh_registry::signature::MethodReceiver;

mod table;

#[cfg(test)]
pub const EFFECTS_MODULE: &str = "formal/Xsh/Effects/ApiClassification.lean";

/// The functions of a module that a row covers (`Functions`).
#[derive(Clone, Copy, Debug)]
pub enum Functions {
    Any,
    Named(&'static [&'static str]),
}

/// One row of the module-call table (`ModuleCallRow`).
#[derive(Clone, Copy, Debug)]
pub struct ModuleCallRow {
    pub modules: &'static [&'static str],
    pub functions: Functions,
    /// The row holds only when the program is checked for Linux.
    pub linux_only: bool,
    pub effects: &'static [Effect],
}

/// One row of the method-call table (`MethodRow`).
#[derive(Clone, Copy, Debug)]
pub struct MethodRow {
    pub receivers: &'static [MethodReceiver],
    /// The row applies only to a method that is not pure.
    pub impure_only: bool,
    pub effects: &'static [Effect],
}

impl ModuleCallRow {
    /// `ModuleCallRow.applies`, with the platform this binary checks for.
    fn applies(&self, module: &str, function: &str) -> bool {
        self.modules.contains(&module)
            && match self.functions {
                Functions::Any => true,
                Functions::Named(names) => names.contains(&function),
            }
            && (!self.linux_only || cfg!(target_os = "linux"))
    }
}

/// Module operations that reach no host state and so declare no effect.
#[cfg(test)]
const NO_EFFECT_MODULE_CALLS: &[(&str, &str)] = &[
    ("hash", "digest_stream"),
    ("hash", "md5"),
    ("hash", "sha1"),
    ("hash", "sha256"),
    ("hash", "sha512"),
    ("test", "timeout"),
    ("test", "temp_path"),
    ("test", "mock"),
    ("test", "calls"),
    ("test", "linux_fake"),
    ("test", "unix_fake"),
    ("utils", "cache"),
];

/// Method operations that reach no host state and so declare no effect.
#[cfg(test)]
const NO_EFFECT_METHODS: &[(MethodReceiver, &str)] = &[];

/// Module-call rows beyond the generated Lean table: operations that were
/// missing from it still require their effects.
const EXTRA_MODULE_CALL_ROWS: &[ModuleCallRow] = &[
    ModuleCallRow {
        modules: &["cpu"],
        functions: Functions::Any,
        linux_only: false,
        effects: &[Effect::Env],
    },
    ModuleCallRow {
        modules: &["hash"],
        functions: Functions::Named(&["digest_file", "checksum"]),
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
        modules: &["json"],
        functions: Functions::Named(&["write_lines"]),
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["path"],
        functions: Functions::Named(&["absolute"]),
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["ssh"],
        functions: Functions::Any,
        linux_only: false,
        effects: &[Effect::Net],
    },
    ModuleCallRow {
        modules: &["test"],
        functions: Functions::Named(&["temp_dir", "temp_file"]),
        linux_only: false,
        effects: &[Effect::Fs],
    },
    ModuleCallRow {
        modules: &["test"],
        functions: Functions::Named(&["run_script", "run_xsh", "run_xsht_trace", "expect"]),
        linux_only: false,
        effects: &[Effect::Process],
    },
];

#[cfg(test)]
fn module_call_row_applies(module: &str, function: &str) -> bool {
    table::MODULE_CALL_ROWS
        .iter()
        .chain(EXTRA_MODULE_CALL_ROWS)
        .any(|row| row.applies(module, function))
}

#[cfg(test)]
fn method_row_applies(receiver: MethodReceiver, pure: bool) -> bool {
    table::METHOD_ROWS
        .iter()
        .any(|row| row.receivers.contains(&receiver) && (!row.impure_only || !pure))
}

/// The effects a call of `module.function` requires (`moduleCallEffects`).
pub fn module_call_effects(module: &str, function: &str) -> &'static [Effect] {
    table::MODULE_CALL_ROWS
        .iter()
        .chain(EXTRA_MODULE_CALL_ROWS)
        .find(|row| row.applies(module, function))
        .map_or(&[], |row| row.effects)
}

/// The effects a method call on `receiver` requires (`methodEffects`).
pub fn method_effects(receiver: MethodReceiver, pure: bool) -> &'static [Effect] {
    let row = table::METHOD_ROWS
        .iter()
        .find(|row| row.receivers.contains(&receiver) && (!row.impure_only || !pure));
    row.map_or(&[], |row| row.effects)
}

/// Every method receiver, in the order of the Lean `MethodReceiver`.
#[cfg(test)]
const RECEIVERS: [MethodReceiver; 27] = [
    MethodReceiver::PathConstructor,
    MethodReceiver::Result,
    MethodReceiver::EnvPathList,
    MethodReceiver::Path,
    MethodReceiver::Int,
    MethodReceiver::Float,
    MethodReceiver::List,
    MethodReceiver::Map,
    MethodReceiver::Record,
    MethodReceiver::Stream,
    MethodReceiver::Str,
    MethodReceiver::Bytes,
    MethodReceiver::Status,
    MethodReceiver::Digest,
    MethodReceiver::FsTree,
    MethodReceiver::Regex,
    MethodReceiver::ProcessHandle,
    MethodReceiver::NetJob,
    MethodReceiver::FsRoot,
    MethodReceiver::NonEmpty,
    MethodReceiver::RelPath,
    MethodReceiver::Set,
    MethodReceiver::SqliteDb,
    MethodReceiver::TcpListener,
    MethodReceiver::TcpConnection,
    MethodReceiver::UdpSocket,
    MethodReceiver::HttpStream,
];

/// The Lean constructor of `receiver`. The match has no wildcard, so a new
/// registry receiver does not compile in test builds until it is added here,
/// to `RECEIVERS` and to the Lean `MethodReceiver`.
#[cfg(test)]
fn receiver_lean_name(receiver: MethodReceiver) -> &'static str {
    match receiver {
        MethodReceiver::PathConstructor => "pathConstructor",
        MethodReceiver::Result => "result",
        MethodReceiver::EnvPathList => "envPathList",
        MethodReceiver::Path => "path",
        MethodReceiver::Int => "int",
        MethodReceiver::Float => "float",
        MethodReceiver::List => "list",
        MethodReceiver::Map => "map",
        MethodReceiver::Record => "record",
        MethodReceiver::Stream => "stream",
        MethodReceiver::Str => "str",
        MethodReceiver::Bytes => "bytes",
        MethodReceiver::Status => "status",
        MethodReceiver::Digest => "digest",
        MethodReceiver::FsTree => "fsTree",
        MethodReceiver::Regex => "regex",
        MethodReceiver::ProcessHandle => "processHandle",
        MethodReceiver::NetJob => "netJob",
        MethodReceiver::FsRoot => "fsRoot",
        MethodReceiver::NonEmpty => "nonEmpty",
        MethodReceiver::RelPath => "relPath",
        MethodReceiver::Set => "set",
        MethodReceiver::SqliteDb => "sqliteDb",
        MethodReceiver::TcpListener => "tcpListener",
        MethodReceiver::TcpConnection => "tcpConnection",
        MethodReceiver::UdpSocket => "udpSocket",
        MethodReceiver::HttpStream => "httpStream",
    }
}

/// The receivers rendered as the Lean `MethodReceiver`.
#[cfg(test)]
fn lean_receivers() -> String {
    let mut out = String::from("inductive MethodReceiver where\n");
    for receiver in RECEIVERS {
        out.push_str(&format!("  | {}\n", receiver_lean_name(receiver)));
    }
    out.push_str("  deriving DecidableEq, Repr\n");
    out
}

/// The Rust tables rendered as the Lean `moduleCallRows` and `methodRows`.
#[cfg(test)]
fn lean_tables() -> String {
    fn strings(names: &[&str]) -> String {
        let quoted = names.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>();
        format!("[{}]", quoted.join(", "))
    }
    fn effects(effects: &[Effect]) -> String {
        let names = effects.iter().map(|effect| format!(".{}", effect.as_str())).collect::<Vec<_>>();
        format!("[{}]", names.join(", "))
    }
    let mut out = String::from("def moduleCallRows : List ModuleCallRow := [\n");
    let rows = table::MODULE_CALL_ROWS
        .iter()
        .map(|row| {
            let functions = match row.functions {
                Functions::Any => ".any".to_owned(),
                Functions::Named(names) => format!(".named {}", strings(names)),
            };
            format!(
                "  {{ modules := {}, functions := {functions}, linuxOnly := {}, effects := {} }}",
                strings(row.modules),
                row.linux_only,
                effects(row.effects)
            )
        })
        .collect::<Vec<_>>();
    out.push_str(&rows.join(",\n"));
    out.push_str("\n]\n\ndef methodRows : List MethodRow := [\n");
    let rows = table::METHOD_ROWS
        .iter()
        .map(|row| {
            let receivers = row.receivers.iter().map(|receiver| format!(".{}", receiver_lean_name(*receiver))).collect::<Vec<_>>();
            format!(
                "  {{ receivers := [{}], impureOnly := {}, effects := {} }}",
                receivers.join(", "),
                row.impure_only,
                effects(row.effects)
            )
        })
        .collect::<Vec<_>>();
    out.push_str(&rows.join(",\n"));
    out.push_str("\n]\n");
    out
}

/// The part of the Lean module from the line that starts with `start` up to
/// the line that starts with `end`.
#[cfg(test)]
fn lean_span<'a>(module: &'a str, start: &str, end: &str) -> &'a str {
    let from = module.find(start).unwrap_or_else(|| panic!("{EFFECTS_MODULE} has no `{start}`"));
    let to = from + module[from..].find(end).unwrap_or_else(|| panic!("{EFFECTS_MODULE} has no `{end}`"));
    &module[from..to]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::grammar::lean::normalized;

    /// The Rust table is generated from `ApiClassification.lean`;
    /// rendered back into Lean it must give the same terms.
    #[test]
    fn rust_effect_table_is_generated_from_the_lean_definition() {
        let module = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(EFFECTS_MODULE)).unwrap();
        let written = normalized(&format!(
            "{}{}",
            lean_span(&module, "inductive MethodReceiver where", "/-- One row of the method-call table."),
            lean_span(&module, "def moduleCallRows", "/-- Whether a row's function list covers"),
        ));
        let rendered = normalized(&format!("{}{}", lean_receivers(), lean_tables()));
        if rendered != written {
            let at = rendered.bytes().zip(written.bytes()).take_while(|(a, b)| a == b).count();
            let window = |text: &str| {
                let from = text.floor_char_boundary(at.saturating_sub(80).min(text.len()));
                text[from..text.ceil_char_boundary((at + 80).min(text.len()))].to_owned()
            };
            panic!(
                "src/syntax/effects/table.rs differs from {EFFECTS_MODULE}; after `lake build Xsh.Effects.ApiClassification`, run `lean --run formal/scripts/ExportEffects.lean`. Keep the definition in the record form it uses.\nRust: {}\nLean: {}",
                window(&rendered),
                window(&written)
            );
        }
    }

    #[test]
    fn receivers_are_listed_once_in_lean_order() {
        let names = RECEIVERS.map(receiver_lean_name);
        assert_eq!(names.iter().collect::<std::collections::BTreeSet<_>>().len(), RECEIVERS.len());
    }

    /// Every non-pure operation the registry exposes has an effect row or is
    /// listed as having none; an operation missing from the table cannot pass
    /// as effect-free.
    #[test]
    fn every_registry_operation_declares_its_effects_or_none() {
        let spec = xsh_registry::signature::api_spec();
        let mut missing = Vec::new();
        let mut declared = 0usize;
        for module in &spec.modules {
            for function in &module.sig.functions {
                if function.overloads.iter().all(|overload| overload.pure) {
                    continue;
                }
                let label = format!("{}.{}", module.name, function.name);
                if !module_call_row_applies(module.name, function.name)
                    && !NO_EFFECT_MODULE_CALLS.contains(&(module.name, function.name))
                {
                    missing.push(label);
                } else {
                    declared += 1;
                }
            }
        }
        for receiver in &spec.methods {
            for method in &receiver.methods {
                if method.overloads.iter().all(|overload| overload.sig.pure) {
                    continue;
                }
                let label = format!("{:?}.{}", receiver.receiver, method.name);
                if !method_row_applies(receiver.receiver, false)
                    && !NO_EFFECT_METHODS.contains(&(receiver.receiver, method.name))
                {
                    missing.push(label);
                } else {
                    declared += 1;
                }
            }
        }
        assert!(declared > 0, "no effectful registry operations were checked");
        assert!(
            missing.is_empty(),
            "registry operations declare neither effects nor an explicit none entry: {missing:?}"
        );
    }

    /// The facts `ApiClassification.lean` proves, read through the Rust lookup.
    #[test]
    fn lookup_agrees_with_the_lean_theorems() {
        assert_eq!(module_call_effects("fs", "read_text"), [Effect::Fs]);
        assert_eq!(module_call_effects("random", "int"), [Effect::Env]);
        assert_eq!(module_call_effects("net", "validate_root_bundle"), []);
        assert_eq!(module_call_effects("dns", "lookup"), [Effect::Net]);
        assert_eq!(module_call_effects("time", "seconds"), []);
        assert_eq!(module_call_effects("linux", "connect"), [Effect::Process, Effect::Net]);
        assert_eq!(module_call_effects("process", "command_argv"), []);
        assert_eq!(module_call_effects("codec", "decode"), []);
        let uptime: &[Effect] = if cfg!(target_os = "linux") { &[Effect::Fs] } else { &[Effect::Process] };
        assert_eq!(module_call_effects("unix", "uptime_seconds"), uptime);
        assert_eq!(method_effects(MethodReceiver::Path, false), [Effect::Fs]);
        assert_eq!(method_effects(MethodReceiver::Path, true), []);
        assert_eq!(method_effects(MethodReceiver::SqliteDb, true), [Effect::Fs]);
        assert_eq!(method_effects(MethodReceiver::Str, false), []);
    }
}
