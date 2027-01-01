#![recursion_limit = "256"]
#![feature(allocator_ext)]
// Hypervisor.framework passes and returns a 16-byte SIMD register by value.
#![feature(simd_ffi)]
extern crate self as xsh;

#[doc(hidden)]
pub mod product_allocator {
    #[cfg(all(target_os = "linux", feature = "allocator-bun"))]
    pub use xsh_allocator::Global as Allocator;

    #[cfg(not(all(target_os = "linux", feature = "allocator-bun")))]
    pub use std::alloc::System as Allocator;
}

pub(crate) mod arith;
pub(crate) mod map_key;
pub mod api {
    //! Read-only language API metadata used by tooling.

    pub use super::modules::signature::{ApiDocs, CodecSchemaIntrinsic, ImplBinding, ModuleSig, ParamSig};
    pub use super::modules::{ApiArgCheck, MethodReceiver, MethodSig, ModuleFnSig, api_spec};

    /// The record a built-in enum variant carries, if it carries one.
    pub fn enum_payload_type(variant: &xsh_registry::enums::BuiltinVariant) -> Option<super::sema::types::Type> {
        variant.payload.map(|payload| super::modules::signature::convert_type(&payload()))
    }
}
/// Supported structured and rendered diagnostics.
pub mod diagnostic;
pub(crate) mod duration;
pub mod execution;
/// Tooling-only frontend statistics support for the dedicated profiling binary.
pub mod frontend_stats;
#[path = "runtime/eval/modules/host.rs"]
mod host_impl;
mod host_json;
pub mod host {
    //! Narrow reusable host adapters; XSH standard-module implementations stay internal.

    pub use super::host_impl::{
        CommandSpec, GroupRecord, HostError, HostResult, SpawnedChild, TtyAttrs, UserRecord, exec,
        lookup_group, lookup_user, set_tty_attrs, spawn_with_tty, tty_attrs, user_by_uid,
    };

    pub mod fs {
        pub use crate::modules::fs::gitroot;
    }

    pub mod ini {
        pub use crate::modules::ini::decode;
    }

    pub mod json {
        pub use crate::host_json::{Value, parse, encode, encode_pretty};
    }
}
pub mod ir;
#[cfg(feature = "native-lex")]
#[doc(hidden)]
pub use runtime::eval::native_lex;
#[cfg(feature = "native-lex")]
#[doc(hidden)]
pub use runner::native_program;
pub mod frontend;
#[cfg(test)]
mod lean_corpus;
pub(crate) mod loader;
/// Tooling-only allocation counters used by the `xsht` statistics commands.
pub mod mem_track;
pub(crate) mod modules;
#[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "native-lex"))]
#[doc(hidden)]
pub mod native_executable_cache;
pub(crate) mod prepared_cache;
pub mod process;
pub(crate) mod project;
pub(crate) mod runner;
pub(crate) mod runtime;
#[cfg(target_os = "macos")]
mod inherited_descriptors;
mod script_descriptors;
mod startup_stdio;
/// Tooling-only runtime allocation accounting used by `xsht runtime-stats`.
pub mod runtime_stats;
pub(crate) mod sema;
pub(crate) mod source;
pub(crate) mod stdlib;
pub(crate) mod symbol;
pub(crate) mod syntax;
pub(crate) mod terminal;
pub mod trace;
/// The version line the products print, with the source revision a build was given.
pub mod version;
