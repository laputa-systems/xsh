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
    fn applies(&self, module: &str, function: &str, linux: bool) -> bool {
        self.modules.contains(&module)
            && match self.functions {
                Functions::Any => true,
                Functions::Named(names) => names.contains(&function),
            }
            && (!self.linux_only || linux)
    }
}

/// The effects of a nonpure module overload, if it has a classification.
pub fn module_call_effects(module: &str, function: &str) -> Option<&'static [Effect]> {
    module_call_effects_for(module, function, cfg!(target_os = "linux"))
}

fn module_call_effects_for(module: &str, function: &str, linux: bool) -> Option<&'static [Effect]> {
    table::MODULE_CALL_ROWS
        .iter()
        .find(|row| row.applies(module, function, linux))
        .map(|row| row.effects)
}

/// The effects of a registered method, if it has a classification.
pub fn method_effects(receiver: MethodReceiver, pure: bool) -> Option<&'static [Effect]> {
    match table::METHOD_ROWS
        .iter()
        .find(|row| row.receivers.contains(&receiver) && (!row.impure_only || !pure))
    {
        Some(row) => Some(row.effects),
        None if pure => Some(&[]),
        None => None,
    }
}

/// Every method receiver, in the order of the Lean `MethodReceiver`.
#[cfg(test)]
const RECEIVERS: [MethodReceiver; 30] = [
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
    MethodReceiver::FsFile,
    MethodReceiver::SharedMap,
    MethodReceiver::NonEmpty,
    MethodReceiver::RelPath,
    MethodReceiver::Set,
    MethodReceiver::SqliteDb,
    MethodReceiver::TcpListener,
    MethodReceiver::TcpConnection,
    MethodReceiver::UdpSocket,
    MethodReceiver::HttpStream,
    MethodReceiver::Http2Connection,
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
        MethodReceiver::FsFile => "fsFile",
        MethodReceiver::SharedMap => "sharedMap",
        MethodReceiver::NonEmpty => "nonEmpty",
        MethodReceiver::RelPath => "relPath",
        MethodReceiver::Set => "set",
        MethodReceiver::SqliteDb => "sqliteDb",
        MethodReceiver::TcpListener => "tcpListener",
        MethodReceiver::TcpConnection => "tcpConnection",
        MethodReceiver::UdpSocket => "udpSocket",
        MethodReceiver::HttpStream => "httpStream",
        MethodReceiver::Http2Connection => "http2Connection",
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

    #[test]
    fn every_nonpure_registry_overload_has_an_effect_classification() {
        let registry = xsh_registry::signature::api_spec();
        for module in &registry.modules {
            for function in &module.sig.functions {
                if function.overloads.iter().all(|signature| signature.pure) { continue; }
                for linux in [true, false] {
                    assert!(
                        module_call_effects_for(module.name, function.name, linux).is_some(),
                        "{}.{} has no effect row (linux={linux})",
                        module.name,
                        function.name,
                    );
                }
            }
        }
        for receiver in &registry.methods {
            for method in &receiver.methods {
                for signature in &method.overloads {
                    assert!(
                        method_effects(receiver.receiver, signature.sig.pure).is_some(),
                        "{:?}.{} has no effect row",
                        receiver.receiver,
                        method.name,
                    );
                }
            }
        }
    }

    /// The facts `ApiClassification.lean` proves, read through the Rust lookup.
    #[test]
    fn lookup_agrees_with_the_lean_theorems() {
        assert_eq!(module_call_effects("fs", "read_text").unwrap(), [Effect::Fs]);
        assert_eq!(module_call_effects("random", "int").unwrap(), [Effect::Env]);
        assert_eq!(module_call_effects("net", "validate_root_bundle"), Some(&[][..]));
        assert_eq!(module_call_effects("dns", "lookup").unwrap(), [Effect::Net]);
        assert_eq!(module_call_effects("time", "seconds"), Some(&[][..]));
        assert_eq!(module_call_effects("linux", "connect").unwrap(), [Effect::Process, Effect::Net]);
        assert_eq!(module_call_effects("process", "command_argv"), Some(&[][..]));
        assert_eq!(module_call_effects("codec", "decode"), None); // Registry marks it pure.
        assert_eq!(module_call_effects("cpu", "count").unwrap(), [Effect::Env]);
        assert_eq!(module_call_effects("path", "absolute").unwrap(), [Effect::Fs]);
        assert_eq!(module_call_effects("hash", "sha256").unwrap(), [Effect::Fs]);
        assert_eq!(module_call_effects("test", "run_script").unwrap(), [Effect::Fs, Effect::Process]);
        assert_eq!(module_call_effects("test", "calls"), Some(&[][..]));
        assert_eq!(module_call_effects("test", "temp_path"), Some(&[][..]));
        assert_eq!(module_call_effects("test", "linux_fake").unwrap(), [Effect::Fs]);
        assert_eq!(module_call_effects("test", "unix_fake").unwrap(), [Effect::Fs]);
        assert_eq!(module_call_effects("test", "unclassified"), None);
        let uptime: &[Effect] = if cfg!(target_os = "linux") { &[Effect::Fs] } else { &[Effect::Process] };
        assert_eq!(module_call_effects("unix", "uptime_seconds"), Some(uptime));
        assert_eq!(method_effects(MethodReceiver::Path, false).unwrap(), [Effect::Fs]);
        assert_eq!(method_effects(MethodReceiver::Path, true), Some(&[][..]));
        assert_eq!(method_effects(MethodReceiver::SqliteDb, true).unwrap(), [Effect::Fs]);
        assert_eq!(method_effects(MethodReceiver::Str, false), None);
    }
}
