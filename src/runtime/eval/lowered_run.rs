//! Shared value/type adapters and native module-operation dispatch for the
//! indexed runtime. Domain implementations live in private child modules;
//! `indexed_run` owns expression and statement scheduling.

use super::{LoweredTypeCheck, ProfileState, SiteKey, SiteKind};
use crate::diagnostic::DiagnosticCode;
use crate::map_key::MapKey;

use crate::modules::{
    RuntimeOp, api_spec, archive as archive_module, bytes as bytes_module, cli as cli_module,
    diff as diff_module, dns as dns_module, elf as elf_module, fs as fs_module,
    crypto as crypto_module, group as group_module, hash as hash_module, json as json_module,
    linux as linux_module, mime as mime_module, net as net_module, patch as patch_module,
    ssh as ssh_module,
    process as process_module, regex as regex_module, shlex, system, tui, unix as unix_module,
    user as user_module,
};
use crate::runtime::process::{timeval_ns, 
    CancellationPolicy, ChildWaitOutcome, FileRedirectionMode, ManagedStdio, ProcessEnd,
    ProcessInvocation, ProcessRedirection, ProcessSegmentStatus, ProcessStatus, RedirectionStream,
    ProcessGroupConfig, SpawnManagedOptions, SpawnOptions, cancel_managed, path_bytes,
    resolve_executable, run_capture_with_stderr_policy, run_inherit_with_policy,
    run_pipeline_inherit_with_policy, run_quiet_with_policy, spawn_command_with_policy, spawn_managed_with_policy,
};
use crate::runtime::run::execute_run_with_policy;
use crate::prepared_cache::Unread;
use crate::prepared_cache::receipt::{self, Lookup, Store};
use crate::runtime::value::{
    CommandPlan, CommandRedirection, CommandRedirectionMode, CommandRedirectionStream,
    DurationValue, FunctionName, LiveStream, PathValue, ProcessHandleValue, RecordMap, RegexValue,
    ResultValue, RunError, RuntimeError, StreamItemErrorAttribution, StreamValue, Value, error_constructor,
    identified_structured_error_constructor,
};
use crate::sema::types::Type;
use crate::source::{SourceFile, Span};
use crate::symbol::QualifiedName;
use crate::syntax::arena::ArenaProgram;
use crate::syntax::node::{
    AssignOp, BinaryOp, FormatSpec, FormatSpecKind, RedirectionKind, RunKind,
};
use crate::trace::{
    TraceArg, TraceError, TraceKind, TracePayload, Traceback, TracebackFrame, TracebackFrameKind,
};
use directories::{ProjectDirs, UserDirs};
use rustc_hash::FxHashMap;
use rustix::event as revent;
use std::collections::BTreeMap;
#[cfg(target_os = "macos")]
use std::ffi::CStr;
use std::ffi::{OsStr, OsString};
use std::io::{ErrorKind, Read, Write};
use std::ops::ControlFlow;
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use xsh_root::Root;

pub(in crate::runtime::eval) mod indexed_run;
mod confined;
mod namespaces;
mod module_accounts;
mod module_archive;
mod module_cli;
mod module_codecs;
mod module_structured_data;
mod module_dns;
mod module_env;
mod module_fs;
mod module_host;
mod module_linux;
mod module_loading;
mod module_net;
mod module_net_socket;
#[cfg(feature = "net")]
pub(crate) use module_net_socket::Http2Socket;
mod module_process;
mod module_ssh;
mod module_darwin;
mod module_sqlite;
#[cfg(feature = "native-tests")]
mod module_test;
mod module_unix;
mod units;
pub use units::SharedUnits;
pub(super) use units::{CheckedContracts, build_sharing_units, checked_contracts};
pub(super) mod module_utils;
pub(super) use module_utils::UtilsCacheKey;
use module_linux::with_linux_call_rows;
use module_unix::with_unix_call_rows;

#[cfg(feature = "native-tests")]
use super::display_value;
use super::lower::{
    lowered_match_no_arm, lowered_record_field, lowered_stmt_flow_to_flow, lowered_str_key,
    lowered_sum_records, lowered_sum_values, lowered_tag_key, take_shared,
};
use super::lowered_ops::{
    is_string_keyed_record, published_map,
    append_lowered_map_literal, checked_int_binary,
    select_lowered_extremum, validate_lowered_extrema_item, compare_lowered_sort_keys, lowered_assign_value, lowered_binary_value, lowered_bytes_arg,
    lowered_bytes_parts, lowered_bytes_value, lowered_contains_value, lowered_index_from_end_value,
    lowered_index_value, lowered_map_key_value, lowered_map_literal_key, lowered_method_value,
    lowered_nonnegative_count, lowered_path_method_value, lowered_return_value,
    lowered_slice_value, lowered_sort_key_orderable, lowered_str_byte_at_value,
    lowered_str_byte_len_value, lowered_str_count_lines_value, lowered_str_parts,
    lowered_str_arg, lowered_str_predicate_text, lowered_str_predicate_value, lowered_str_value,
    lowered_trim_is_empty_value, lowered_trim_str_predicate_value, lowered_type_name,
    lowered_binding_for_kind, lowered_value_from_runtime, lowered_value_from_runtime_any, lowered_value_matches,
    push_lowered_display,
};
use super::modules::{
    auth as auth_module, display_spawn_argv, intercept_test_host_call, record_int_field,
    record_path, record_str, run_error_to_runtime, utils_cache_key,
};
#[cfg(feature = "native-tests")]
use super::modules::{
    test_error_kind, test_failure, test_mock_expected_return_type, test_temp_path,
};
use super::net_job::NetJobTask;
use crate::runtime::eval::indexed::IrVerifyError;
use crate::runtime::eval::indexed::full::decode::{CompTargetView, InlineList};
use super::{
    Binding, DeferKind, DynamicFunction, Evaluator, Flow, FsRootHandle, FunctionHeader, LoweredCompTarget,
    LoweredFunctionKey, CallableKind, LoweredParamKind,
    LoweredReturnKind, LoweredStrPredicate, LoweredTagValue, LoweredType, LoweredValue, MethodArgs,
    Name, ReduceByOp,
    StmtFlow, assign_lowered_bytes_view, assign_lowered_str_view, bytes_contains,
    check_env_name, compound_assignment_value, exit_status, lowered_inline_stats_field_value,
    lowered_inline_stats_to_record_vec, lowered_record_vec_field_index, lowered_record_vec_get_mut,
    lowered_record_vec_insert, lowered_record_vec_or_stats, lowered_stats_field_value,
    record_fields_from_iter, record_fields_from_vec,
    lowered_str_view_value, module_error, module_io_error,
    path_absolute_value, path_value_from_pathbuf, pathbuf_from_path_value,
    runtime_error_from_value, splice_to_argv, trace_env_overlay, trace_status,
    ValueView, value_matches_static_type, value_to_argv_bytes, value_to_env_bytes,
};
#[cfg(feature = "native-tests")]
use super::{NativeTestRunKind, NativeTestRunRequest, TestMock};
pub(super) const LOWERED_SHARED_LIST_THRESHOLD: usize = 16;

#[derive(Clone, Copy)]
enum LoweredModuleOpScope {
    Callable,
    Executable,
}

macro_rules! lowered_module_op_support_guard {
    (callable; $scope:expr) => {
        true
    };
    (internal; $scope:expr) => {
        matches!($scope, LoweredModuleOpScope::Executable)
    };
    (fallback; $scope:expr) => {
        false
    };
}

macro_rules! lowered_unix_route_pattern {
    (
        unix_rows {
            first_callable {
                $( callable; $first_pattern:pat $(if $first_guard:expr)? => $first_body:expr $(,)? )*
            }
            internal { $($internal_rows:tt)* }
            callable {
                $( callable; $callable_pattern:pat $(if $callable_guard:expr)? => $callable_body:expr $(,)? )*
            }
            fallback { $($fallback_rows:tt)* }
        }
    ) => {
        $($first_pattern)|* | $($callable_pattern)|*
    };
}

macro_rules! lowered_linux_route_pattern {
    (
        linux_rows {
            host_rows {
                $( callable; $host_pattern:pat $(if $host_guard:expr)? => $host_body:expr $(,)? )*
            }
            host_fallback { $($fallback_rows:tt)* }
            fake_rows { $($fake_rows:tt)* }
        }
    ) => {
        $($host_pattern)|*
    };
}

// The same rows drive evaluation and lowering capability. Capability matching
// ignores argument guards so malformed calls retain their evaluator errors.
macro_rules! define_lowered_module_op_authority {
    (
        fn $eval_fn:ident(
            &mut $this:ident,
            $op:ident: RuntimeOp,
            mut $values:ident: NativeArgumentValues,
            $span:ident: Span,
            $cli_plan:ident: Option<&crate::modules::cli::CliDescriptorPlan>,
        ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError>;
        prelude { $($prelude:tt)* }
        pre_unix_rows {
            $(
                $(#[$pre_attribute:meta])*
                $pre_class:ident; $pre_pattern:pat $(if $pre_guard:expr)? => $pre_body:expr $(,)?
            )*
        }
        post_unix_rows {
            $(
                $(#[$post_attribute:meta])*
                $post_class:ident; $post_pattern:pat $(if $post_guard:expr)? => $post_body:expr $(,)?
            )*
        }
        tail_rows {
            $(
                $(#[$tail_attribute:meta])*
                $tail_class:ident; $tail_pattern:pat $(if $tail_guard:expr)? => $tail_body:expr $(,)?
            )*
        }
    ) => {
        fn $eval_fn(
            &mut $this,
            $op: RuntimeOp,
            mut $values: NativeArgumentValues,
            $span: Span,
            $cli_plan: Option<&crate::modules::cli::CliDescriptorPlan>,
        ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
            $($prelude)*
            let value = match $op {
                $(
                    $(#[$pre_attribute])*
                    $pre_pattern $(if $pre_guard)? => $pre_body,
                )*
                with_unix_call_rows! {
                    lowered_unix_route_pattern! {}
                    using $this, $op, $values, $span
                } => {
                    $this.eval_lowered_unix_call($op, $values, $span)?
                }
                $(
                    $(#[$post_attribute])*
                    $post_pattern $(if $post_guard)? => $post_body,
                )*
                with_linux_call_rows! {
                    lowered_linux_route_pattern! {}
                    using $this, $op, $values, $span
                } => {
                    $this.eval_lowered_linux_call($op, $values, $span)?
                }
                $(
                    $(#[$tail_attribute])*
                    $tail_pattern $(if $tail_guard)? => $tail_body,
                )*
            };
            Ok(ControlFlow::Continue(value))
        }

        pub(super) fn lowered_module_op_supported($op: RuntimeOp) -> bool {
            Self::lowered_module_op_has_route($op, LoweredModuleOpScope::Callable)
        }

        pub(super) fn lowered_module_op_executable($op: RuntimeOp) -> bool {
            Self::lowered_module_op_has_route($op, LoweredModuleOpScope::Executable)
        }

        fn lowered_module_op_has_route($op: RuntimeOp, scope: LoweredModuleOpScope) -> bool {
            if process_module::is_prim($op)
                || unix_module::is_prim($op)
                || linux_module::is_prim($op)
                || linux_module::is_net_prim($op)
                || linux_module::storage::handles($op)
            {
                return true;
            }
            match $op {
                $(
                    $(#[$pre_attribute])*
                    $pre_pattern if lowered_module_op_support_guard!($pre_class; scope) => true,
                )*
                with_unix_call_rows! {
                    lowered_unix_route_pattern! {}
                    using $this, $op, $values, $span
                } => true,
                $(
                    $(#[$post_attribute])*
                    $post_pattern if lowered_module_op_support_guard!($post_class; scope) => true,
                )*
                with_linux_call_rows! {
                    lowered_linux_route_pattern! {}
                    using $this, $op, $values, $span
                } => true,
                $(
                    $(#[$tail_attribute])*
                    $tail_pattern if lowered_module_op_support_guard!($tail_class; scope) => true,
                )*
                _ => false,
            }
        }
    };
}

#[cfg(feature = "native-tests")]
impl Evaluator {
    fn lowered_test_run_script(
        &mut self,
        ctx: &RecordMap,
        source: &str,
        args: &[std::ffi::OsString],
        env: &BTreeMap<String, Vec<u8>>,
        stdin: &[u8],
        name: &str,
        span: Span,
    ) -> Result<BTreeMap<Arc<str>, LoweredValue>, RuntimeError> {
        self.lowered_test_run_xsh(ctx, source, &[], args, env, stdin, name, span)
    }

    fn lowered_test_run_xsh(
        &mut self,
        ctx: &RecordMap,
        source: &str,
        xsh_args: &[String],
        script_args: &[std::ffi::OsString],
        env: &BTreeMap<String, Vec<u8>>,
        stdin: &[u8],
        name: &str,
        span: Span,
    ) -> Result<BTreeMap<Arc<str>, LoweredValue>, RuntimeError> {
        self.lowered_native_test_run(
            NativeTestRunKind::Xsh,
            ctx,
            source,
            xsh_args,
            script_args,
            env,
            stdin,
            name,
            span,
            "test-run-xsh",
        )
    }

    fn lowered_test_run_xsht_trace(
        &mut self,
        ctx: &RecordMap,
        source: &str,
        trace_args: &[String],
        script_args: &[std::ffi::OsString],
        env: &BTreeMap<String, Vec<u8>>,
        stdin: &[u8],
        name: &str,
        span: Span,
    ) -> Result<BTreeMap<Arc<str>, LoweredValue>, RuntimeError> {
        self.lowered_native_test_run(
            NativeTestRunKind::XshtTrace,
            ctx,
            source,
            trace_args,
            script_args,
            env,
            stdin,
            name,
            span,
            "test-run-xsht-trace",
        )
    }

    fn lowered_native_test_run(
        &mut self,
        kind: NativeTestRunKind,
        ctx: &RecordMap,
        source: &str,
        tool_args: &[String],
        script_args: &[std::ffi::OsString],
        env: &BTreeMap<String, Vec<u8>>,
        stdin: &[u8],
        name: &str,
        span: Span,
        error_kind: &str,
    ) -> Result<BTreeMap<Arc<str>, LoweredValue>, RuntimeError> {
        let script_name = if name.is_empty() { "script.xsh" } else { name };
        let script_path = test_temp_path(self, ctx, script_name, span)?;
        let Some(host) = self.native_test_host.clone() else {
            return Err(
                RuntimeError::new(error_kind, "native test host is not installed").with_span(span),
            );
        };
        let route_witness_output = if let Some(invocation) = &self.route_witness_invocation {
            if kind != NativeTestRunKind::Xsh
                || self.linux_fake.is_some()
                || self.unix_fake.is_some()
            {
                return Err(RuntimeError::new(
                    error_kind,
                    "route-witness capture requires a direct xsh child without test fakes",
                )
                .with_span(span));
            }
            Some(
                tempfile::TempDir::new_in(&invocation.output_dir).map_err(|error| {
                    RuntimeError::new(
                        error_kind,
                        format!("failed to create child route-witness directory: {error}"),
                    )
                    .with_span(span)
                })?,
            )
        } else {
            None
        };
        let route_witness_transport = match (
            &self.route_witness_invocation,
            route_witness_output.as_ref(),
        ) {
            (Some(invocation), Some(output_dir)) => Some(
                super::route_witness::NativeTestRouteWitnessTransport::new(
                    &invocation.test_id,
                    output_dir.path(),
                    source.as_bytes(),
                )
                .map_err(|error| {
                    RuntimeError::new(
                        error_kind,
                        format!("failed to prepare route-witness descriptor: {error}"),
                    )
                    .with_span(span)
                })?,
            ),
            (None, None) => None,
            _ => {
                return Err(RuntimeError::new(
                    error_kind,
                    "route-witness context and child directory are inconsistent",
                )
                .with_span(span));
            }
        };
        let value = super::route_witness::with_transport(route_witness_transport, || {
            host(NativeTestRunRequest {
                kind,
                script_path,
                source: source.to_string(),
                tool_args: tool_args.to_vec(),
                script_args: script_args.to_vec(),
                env: env.clone(),
                force_frames: self.force_frames,
                stdin: stdin.to_vec(),
                linux_fake: self.linux_fake.as_deref().cloned(),
                unix_fake: self.unix_fake.as_deref().cloned(),
                cancellation: self.test_cancellation.clone(),
                span,
            })
        })?;
        if let Some(output_dir) = route_witness_output {
            let child_succeeded = matches!(
                &value,
                Value::Record(record)
                    if record.get("success") == Some(&Value::Bool(true))
            );
            if child_succeeded
                || super::route_witness::artifact_exists(output_dir.path())
                    .map_err(|message| RuntimeError::new(error_kind, message).with_span(span))?
            {
                super::route_witness::validate_artifact(
                    output_dir.path(),
                    &self
                        .route_witness_invocation
                        .as_ref()
                        .expect("route-witness output has its invocation context")
                        .test_id,
                    source.as_bytes(),
                    self.force_frames,
                )
                .map_err(|message| RuntimeError::new(error_kind, message).with_span(span))?;
                let _ = output_dir.keep();
            }
        }
        match lowered_runtime_value(value, span)? {
            LoweredValue::Record(record) => Ok(take_shared(record)),
            LoweredValue::RecordVec(fields) => Ok(fields
                .iter()
                .map(|(name, value)| (Arc::<str>::from(name.as_str().as_str()), value.clone()))
                .collect()),
            other => Err(RuntimeError::new(
                error_kind,
                format!(
                    "native test host returned {}, expected Record",
                    other.type_name()
                ),
            )
            .with_span(span)),
        }
    }
}

/// Why a finished script run is not the one a test expected: every mismatch
/// of the exit status and of the required output fragments, followed by the
/// whole captured output, so one failed run shows everything a rerun would.
/// `None` when the run matches.
#[cfg(feature = "native-tests")]
fn script_expectation_failure(
    output: &BTreeMap<Arc<str>, LoweredValue>,
    status: i64,
    stderr: &[String],
    stdout: &[String],
) -> Option<String> {
    let text = |field: &str| output.get(field).and_then(lowered_str_value).unwrap_or("");
    let actual_status = match output.get("status") {
        Some(LoweredValue::Int(status)) => Some(*status),
        _ => None,
    };
    let mut mismatches = Vec::new();
    if actual_status != Some(status) {
        mismatches.push(format!("  expected status {status}"));
    }
    for (stream, fragments) in [("stderr", stderr), ("stdout", stdout)] {
        let captured = text(stream);
        for fragment in fragments {
            if !captured.contains(fragment.as_str()) {
                mismatches.push(format!("  {stream} does not contain {fragment:?}"));
            }
        }
    }
    if mismatches.is_empty() {
        return None;
    }
    let actual_status =
        actual_status.map_or_else(|| "unknown".to_string(), |status| status.to_string());
    Some(format!(
        "test.expect: the script did not behave as expected\n{}\nstatus: {actual_status}\nstdout:\n{}\nstderr:\n{}",
        mismatches.join("\n"),
        text("stdout"),
        text("stderr"),
    ))
}

#[cfg(all(test, feature = "native-tests"))]
mod route_witness_capture_tests {
    use super::*;
    use crate::runtime::eval::route_witness::InvocationContext;

    fn scratch() -> tempfile::TempDir {
        let scratch = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".work/tmp");
        std::fs::create_dir_all(&scratch).expect("create repository scratch directory");
        tempfile::tempdir_in(scratch).expect("create native test fixture")
    }

    fn child_result(success: bool, status: i64) -> Value {
        Value::Record(RecordMap::from([
            (Arc::from("success"), Value::Bool(success)),
            (Arc::from("status"), Value::Int(status)),
            (Arc::from("stdout"), Value::Str(Arc::from("child stdout\n"))),
            (Arc::from("stderr"), Value::Str(Arc::from("child stderr\n"))),
        ]))
    }

    fn run_child(
        write_artifact: bool,
        success: bool,
        status: i64,
        forced: bool,
    ) -> (
        tempfile::TempDir,
        PathBuf,
        Result<BTreeMap<Arc<str>, LoweredValue>, RuntimeError>,
    ) {
        let fixture = scratch();
        let output_dir = fixture.path().join("route-witnesses");
        std::fs::create_dir(&output_dir).expect("create route-witness parent");
        let source = "let empty: Map[Str, Int] = {}\n";
        let test_id = "tests/xsh/expression-route-oracles.xsh::test_expr_empty_map";
        let host = Arc::new(move |request: NativeTestRunRequest| {
            if write_artifact {
                crate::runtime::eval::route_witness::write_active_artifact_for_test(
                    request.source.as_bytes(),
                    request.force_frames,
                )
                .expect("write authentic child artifact through active transport");
            }
            Ok(child_result(success, status))
        });
        let mut evaluator = Evaluator::new(Vec::new()).with_native_test_host(host);
        evaluator.force_frames = forced;
        evaluator.route_witness_invocation = Some(InvocationContext {
            test_id: test_id.to_string(),
            output_dir: output_dir.clone(),
        });
        let ctx = RecordMap::from([(
            Arc::from("temp_root"),
            Value::Path(PathValue::new(path_bytes(fixture.path())).expect("valid fixture path")),
        )]);
        let span = Span::new(crate::source::SourceId::new(0), 0, 1);
        let output = evaluator.lowered_native_test_run(
            NativeTestRunKind::Xsh,
            &ctx,
            source,
            &[],
            &[],
            &BTreeMap::new(),
            &[],
            "child.xsh",
            span,
            "test-run-xsh",
        );
        (fixture, output_dir, output)
    }

    #[test]
    fn nonzero_executed_child_retains_its_authenticated_route_witness() {
        for forced in [false, true] {
            let (_fixture, output_dir, output) = run_child(true, false, 23, forced);
            let output = output.expect("native test host result is preserved");

            assert_eq!(output.get("success"), Some(&LoweredValue::Bool(false)));
            assert_eq!(output.get("status"), Some(&LoweredValue::Int(23)));
            assert_eq!(
                output.get("stdout"),
                Some(&LoweredValue::Str(Arc::from("child stdout\n")))
            );
            assert_eq!(
                output.get("stderr"),
                Some(&LoweredValue::Str(Arc::from("child stderr\n")))
            );

            let retained = std::fs::read_dir(&output_dir)
                .expect("inspect route-witness output")
                .map(|entry| entry.expect("read route-witness output entry").path())
                .collect::<Vec<_>>();
            assert_eq!(retained.len(), 1);
            assert!(crate::runtime::eval::route_witness::artifact_path(&retained[0]).is_file());
        }
    }

    #[test]
    fn nonzero_child_without_an_artifact_preserves_its_result_without_coverage() {
        let (_fixture, output_dir, output) = run_child(false, false, 2, false);
        let output = output.expect("native test host result is preserved");

        assert_eq!(output.get("success"), Some(&LoweredValue::Bool(false)));
        assert_eq!(output.get("status"), Some(&LoweredValue::Int(2)));
        assert_eq!(
            output.get("stdout"),
            Some(&LoweredValue::Str(Arc::from("child stdout\n")))
        );
        assert_eq!(
            output.get("stderr"),
            Some(&LoweredValue::Str(Arc::from("child stderr\n")))
        );
        assert_eq!(
            std::fs::read_dir(output_dir)
                .expect("inspect route-witness output")
                .count(),
            0,
        );
    }

    #[test]
    fn successful_child_without_an_artifact_still_fails_capture() {
        let (_fixture, _output_dir, error) = run_child(false, true, 0, false);

        assert!(error
            .expect_err("successful child must write route-witness artifact")
            .message
            .contains("failed to read route-witness artifact"));
    }
}

fn btree_map<K: Ord, V>(entries: Vec<(K, V)>) -> BTreeMap<K, V> {
    let mut map = BTreeMap::new();
    map.extend(entries);
    map
}

/// Display a fmt-string interpolation, applying an optional `:>N`/`:<N`/`:0N`
/// width/alignment format spec (matches the deleted evaluator).
fn push_lowered_fmt_value(
    text: &mut String,
    value: &LoweredValue,
    span: Span,
    spec: Option<&FormatSpec>,
) -> Result<(), RuntimeError> {
    let Some(spec) = spec else {
        return push_lowered_display(text, value, span);
    };
    let mut rendered = String::new();
    push_lowered_display(&mut rendered, value, span)?;
    let width = spec.width;
    let len = rendered.chars().count();
    if len >= width {
        text.push_str(&rendered);
        return Ok(());
    }
    let pad = width - len;
    match spec.kind {
        FormatSpecKind::RightAlign => {
            text.extend(std::iter::repeat_n(' ', pad));
            text.push_str(&rendered);
        }
        FormatSpecKind::LeftAlign => {
            text.push_str(&rendered);
            text.extend(std::iter::repeat_n(' ', pad));
        }
        FormatSpecKind::ZeroPad => {
            // Zero-pad after a leading sign so `-7:04` renders `-007`.
            if let Some(rest) = rendered.strip_prefix('-') {
                text.push('-');
                text.extend(std::iter::repeat_n('0', pad));
                text.push_str(rest);
            } else {
                text.extend(std::iter::repeat_n('0', pad));
                text.push_str(&rendered);
            }
        }
    }
    Ok(())
}

/// Native path fragments retain their bytes; other fragments use ordinary
/// display conversion. Width affects padding, never the native fragment data.
fn push_lowered_native_fmt_value(
    bytes: &mut Vec<u8>,
    value: &LoweredValue,
    span: Span,
    spec: Option<&FormatSpec>,
) -> Result<(), RuntimeError> {
    if let LoweredValue::Path(path) = value {
        if let Some(spec) = spec {
            let padding = spec.width.saturating_sub(path.display().chars().count());
            match spec.kind {
                FormatSpecKind::RightAlign => {
                    bytes.extend(std::iter::repeat_n(b' ', padding));
                    bytes.extend_from_slice(&path.bytes);
                }
                FormatSpecKind::LeftAlign => {
                    bytes.extend_from_slice(&path.bytes);
                    bytes.extend(std::iter::repeat_n(b' ', padding));
                }
                FormatSpecKind::ZeroPad => {
                    if let Some(rest) = path.bytes.strip_prefix(b"-") {
                        bytes.push(b'-');
                        bytes.extend(std::iter::repeat_n(b'0', padding));
                        bytes.extend_from_slice(rest);
                    } else {
                        bytes.extend(std::iter::repeat_n(b'0', padding));
                        bytes.extend_from_slice(&path.bytes);
                    }
                }
            }
        } else {
            bytes.extend_from_slice(&path.bytes);
        }
    } else {
        let mut text = String::new();
        push_lowered_fmt_value(&mut text, value, span, spec)?;
        bytes.extend_from_slice(text.as_bytes());
    }
    Ok(())
}

/// The number of items entering a pipeline stage, for the `item_count` field of
/// a `stream.stage` trace event. `None` for non-collection inputs (adapters,
/// scalars), matching the old evaluator which only reported it for streams.
fn lowered_pipeline_item_count(value: &LoweredValue) -> Option<usize> {
    match value {
        LoweredValue::List(items) => Some(items.len()),
        LoweredValue::SharedList(items) => Some(items.len()),
        LoweredValue::DenseList(items) => Some(items.len()),
        LoweredValue::Map(entries) => Some(entries.len()),
        _ => None,
    }
}

// Synthesized fields on compact records have the same visible values as stored
// fields. Validation and method reads share this owned view.
pub(super) fn lowered_record_field_value(
    value: &LoweredValue,
    field: Name,
) -> Option<LoweredValue> {
    match value {
        LoweredValue::Stats {
            blanks,
            code,
            comments,
        } => lowered_inline_stats_field_value(*blanks, *code, *comments, field.as_str().as_str()),
        LoweredValue::StatsBlob(stats) => lowered_stats_field_value(stats, field.as_str().as_str()),
        _ => lowered_record_field(value, field).cloned(),
    }
}

fn lowered_freeze_large_slot_list(slot: &mut LoweredValue) {
    let LoweredValue::List(items) = slot else {
        return;
    };
    if items.len() < LOWERED_SHARED_LIST_THRESHOLD {
        return;
    }
    let items = std::mem::take(items);
    *slot = match super::DenseList::from_list_items(items) {
        Ok(dense) => LoweredValue::DenseList(dense),
        Err(items) => LoweredValue::SharedList(Arc::new(items)),
    };
}

/// The value a prepared constant list holds. A scalar integer list at the
/// shared-list threshold takes dense storage, which the prepared image
/// carries by tag; any other list shares its elements.
pub(super) fn lowered_constant_list(items: Vec<LoweredValue>) -> LoweredValue {
    if items.len() >= LOWERED_SHARED_LIST_THRESHOLD {
        match super::DenseList::from_list_items(items) {
            Ok(dense) => return LoweredValue::DenseList(dense),
            Err(items) => return LoweredValue::SharedList(Arc::new(items)),
        }
    }
    LoweredValue::SharedList(Arc::new(items))
}

pub(super) enum LoweredListBuilder {
    Ints(Vec<i64>),
    OptInts { values: Vec<i64>, present: Vec<u64> },
    Bools { len: usize, bits: Vec<u64> },
    Items(Vec<LoweredValue>),
}

impl LoweredListBuilder {
    pub(super) fn new() -> Self {
        Self::Ints(Vec::new())
    }

    pub(super) fn with_capacity(capacity: usize) -> Self {
        Self::Ints(Vec::with_capacity(capacity))
    }

    /// A builder for a literal with known item count below the dense
    /// threshold: the items vector is the only allocation.
    pub(super) fn for_items(capacity: usize) -> Self {
        Self::Items(Vec::with_capacity(capacity))
    }

    pub(super) fn visit_retained(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        if let Self::Items(items) = self {
            super::visit_retained_lowered_values(items, visitor);
        }
    }

    fn degrade_to_items(&mut self) {
        match self {
            Self::Items(_) => {}
            Self::Ints(values) => {
                let values = std::mem::take(values);
                *self = Self::Items(values.into_iter().map(LoweredValue::Int).collect());
            }
            Self::OptInts { values, present } => {
                let values = std::mem::take(values);
                let present = std::mem::take(present);
                *self = Self::Items(values.into_iter().enumerate().map(|(index, number)| {
                    if present.get(index / 64).is_some_and(|word| word & (1u64 << (index % 64)) != 0) {
                        LoweredValue::Int(number)
                    } else {
                        LoweredValue::Null
                    }
                }).collect());
            }
            Self::Bools { len, bits } => {
                let len = std::mem::take(len);
                let bits = std::mem::take(bits);
                *self = Self::Items((0..len).map(|index| {
                    LoweredValue::Bool(bits.get(index / 64).is_some_and(|word| word & (1u64 << (index % 64)) != 0))
                }).collect());
            }
        }
    }

    pub(super) fn push_held(&mut self, value: LoweredValue) {
        match self {
            Self::Items(items) => items.push(value),
            Self::Ints(values) => match value {
                LoweredValue::Int(number) => values.push(number),
                LoweredValue::Null => {
                    let values = std::mem::take(values);
                    let mut present = vec![0u64; (values.len() + 1).div_ceil(64)];
                    for index in 0..values.len() {
                        present[index / 64] |= 1u64 << (index % 64);
                    }
                    let index = values.len();
                    let mut values = values;
                    values.push(0);
                    if present.len() <= index / 64 { present.resize(index / 64 + 1, 0); }
                    *self = Self::OptInts { values, present };
                }
                LoweredValue::Bool(flag) if values.is_empty() => {
                    *self = Self::Bools { len: 1, bits: vec![u64::from(flag)] };
                }
                other => {
                    let values = std::mem::take(values);
                    let mut items = Vec::with_capacity(values.len() + 1);
                    items.extend(values.into_iter().map(LoweredValue::Int));
                    items.push(other);
                    *self = Self::Items(items);
                }
            },
            Self::OptInts { values, present } => match value {
                LoweredValue::Int(number) => {
                    let index = values.len();
                    values.push(number);
                    if present.len() <= index / 64 { present.resize(index / 64 + 1, 0); }
                    present[index / 64] |= 1u64 << (index % 64);
                }
                LoweredValue::Null => {
                    let index = values.len();
                    values.push(0);
                    if present.len() <= index / 64 { present.resize(index / 64 + 1, 0); }
                }
                other => {
                    self.degrade_to_items();
                    self.push_held(other);
                }
            },
            Self::Bools { len, bits } => match value {
                LoweredValue::Bool(flag) => {
                    let index = *len;
                    *len += 1;
                    if bits.len() <= index / 64 { bits.push(0); }
                    if flag { bits[index / 64] |= 1u64 << (index % 64); }
                }
                other => {
                    self.degrade_to_items();
                    self.push_held(other);
                }
            },
        }
    }

    pub(super) fn append_held(
        &mut self,
        value: LoweredValue,
        splice: bool,
        span: Span,
    ) -> Result<(), RuntimeError> {
        if splice {
            self.degrade_to_items();
        } else if !matches!(self, Self::Items(_)) && !matches!(value, LoweredValue::Int(_) | LoweredValue::Null | LoweredValue::Bool(_)) {
            self.degrade_to_items();
        }
        if let Self::Items(items) = self {
            return super::lowered_ops::append_lowered_list_element(items, value, splice, span);
        }
        self.push_held(value);
        Ok(())
    }

    pub(super) fn finish(self) -> LoweredValue {
        match self {
            Self::Ints(values) if values.len() >= LOWERED_SHARED_LIST_THRESHOLD => {
                LoweredValue::DenseList(super::DenseList::Ints(Arc::new(values)))
            }
            Self::OptInts { values, present } if values.len() >= LOWERED_SHARED_LIST_THRESHOLD => {
                LoweredValue::DenseList(super::DenseList::OptInts(Arc::new(super::DenseOptInts { values, present })))
            }
            Self::Bools { len, bits } if len >= LOWERED_SHARED_LIST_THRESHOLD => {
                LoweredValue::DenseList(super::DenseList::Bools(Arc::new(super::DenseBools { len, bits })))
            }
            Self::Ints(values) => LoweredValue::List(values.into_iter().map(LoweredValue::Int).collect()),
            Self::OptInts { values, present } => LoweredValue::List(values.into_iter().enumerate().map(|(index, number)| {
                if present.get(index / 64).is_some_and(|word| word & (1u64 << (index % 64)) != 0) {
                    LoweredValue::Int(number)
                } else {
                    LoweredValue::Null
                }
            }).collect()),
            Self::Bools { len, bits } => LoweredValue::List((0..len).map(|index| {
                LoweredValue::Bool(bits.get(index / 64).is_some_and(|word| word & (1u64 << (index % 64)) != 0))
            }).collect()),
            Self::Items(items) => lowered_held_value(LoweredValue::List(items)),
        }
    }
}

/// A value about to become part of a record, list or map. Reading it back out
/// then shares a long list instead of copying it.
pub(super) fn lowered_held_value(mut value: LoweredValue) -> LoweredValue {
    lowered_freeze_large_slot_list(&mut value);
    value
}

/// The value a record field holds. A list is shared whatever its length, so
/// reading the field clones one Arc rather than the elements, and a write
/// copies only while another holder shares the list.
pub(super) fn lowered_held_record_field_value(mut value: LoweredValue) -> LoweredValue {
    lowered_freeze_large_slot_list(&mut value);
    match value {
        LoweredValue::List(items) if items.is_empty() => LoweredValue::SharedList(super::empty_shared_list()),
        LoweredValue::List(items) => LoweredValue::SharedList(Arc::new(items)),
        value => value,
    }
}


#[cfg(test)]
mod held_value_tests {
    use super::*;

    #[test]
    fn a_held_list_is_shared_only_at_the_threshold() {
        let empty = lowered_held_value(LoweredValue::List(Vec::new()));
        assert!(matches!(empty, LoweredValue::List(items) if items.is_empty()));
        let fifteen = lowered_held_value(LoweredValue::List(vec![LoweredValue::Int(0); 15]));
        assert!(matches!(fifteen, LoweredValue::List(items) if items.len() == 15));
        let sixteen = lowered_held_value(LoweredValue::List(vec![LoweredValue::Int(0); 16]));
        let LoweredValue::DenseList(items) = sixteen else {
            panic!("a held list of sixteen Ints lives in dense storage")
        };
        assert_eq!(items.len(), 16);
        let held_again = lowered_held_value(LoweredValue::DenseList(items.clone()));
        assert!(matches!(held_again, LoweredValue::DenseList(same) if same.len() == 16));
        let bools = lowered_held_value(LoweredValue::List(vec![LoweredValue::Bool(true); 16]));
        assert!(matches!(bools, LoweredValue::DenseList(super::super::DenseList::Bools(values)) if values.len() == 16));
        let shared = lowered_held_value(LoweredValue::List(vec![LoweredValue::Str("a".into()); 16]));
        let LoweredValue::SharedList(items) = shared else {
            panic!("a held list of sixteen non-scalar items shares its storage")
        };
        assert_eq!(items.len(), 16);
        let held_again = lowered_held_value(LoweredValue::SharedList(Arc::clone(&items)));
        assert!(matches!(held_again, LoweredValue::SharedList(same) if Arc::ptr_eq(&same, &items)));
        let scalar = lowered_held_value(LoweredValue::Int(1));
        assert!(matches!(scalar, LoweredValue::Int(1)));
    }

    #[test]
    fn a_constant_list_is_dense_at_the_threshold_regardless_of_length() {
        let empty = lowered_constant_list(Vec::new());
        assert!(matches!(empty, LoweredValue::SharedList(items) if items.is_empty()));
        let fifteen = lowered_constant_list(vec![LoweredValue::Int(1); 15]);
        assert!(matches!(fifteen, LoweredValue::SharedList(items) if items.len() == 15));
        let sixteen = lowered_constant_list(vec![LoweredValue::Int(1); 16]);
        assert!(matches!(sixteen, LoweredValue::DenseList(super::super::DenseList::Ints(values)) if values.len() == 16));
        let optional = (0..20)
            .map(|index| if index % 2 == 0 { LoweredValue::Null } else { LoweredValue::Int(index) })
            .collect();
        let optional = lowered_constant_list(optional);
        assert!(matches!(optional, LoweredValue::DenseList(super::super::DenseList::OptInts(values)) if values.len() == 20));
        let flags = (0..20).map(|index| LoweredValue::Bool(index % 2 == 0)).collect();
        let flags = lowered_constant_list(flags);
        assert!(matches!(flags, LoweredValue::DenseList(super::super::DenseList::Bools(values)) if values.len() == 20 && values.bits.len() == 1));
        let names = lowered_constant_list(vec![LoweredValue::Str("x".into()); 16]);
        assert!(matches!(names, LoweredValue::SharedList(items) if items.len() == 16));
    }

    #[test]
    fn a_bool_list_literal_builds_a_bitmap_and_degrades_when_a_non_bool_arrives() {
        let statement_span = Span::new(crate::source::SourceId::new(0), 0, 1);
        let mut built = LoweredListBuilder::new();
        for index in 0..16 {
            built.append_held(LoweredValue::Bool(index % 2 == 0), false, statement_span).unwrap();
        }
        assert!(matches!(built.finish(), LoweredValue::DenseList(super::super::DenseList::Bools(values)) if values.len() == 16 && values.bits.len() == 1));
        let mut mixed = LoweredListBuilder::with_capacity(17);
        for index in 0..16 {
            mixed.push_held(LoweredValue::Bool(index % 2 == 0));
        }
        mixed.push_held(LoweredValue::Int(7));
        assert!(matches!(mixed.finish(), LoweredValue::SharedList(items) if items.len() == 17 && items[16] == LoweredValue::Int(7)));
        let mut small = LoweredListBuilder::new();
        for index in 0..15 {
            small.push_held(LoweredValue::Bool(index % 2 == 0));
        }
        assert!(matches!(small.finish(), LoweredValue::List(items) if items.len() == 15));
    }

    #[test]
    fn a_shared_list_written_after_construction_detaches_from_its_snapshot() {
        let LoweredValue::SharedList(mut items) =
            lowered_held_value(LoweredValue::List(vec![LoweredValue::Str("x".into()); 32]))
        else {
            panic!("a held list of thirty-two strings shares its storage")
        };
        let snapshot = Arc::clone(&items);
        store_list_item(&mut items, 0, LoweredValue::Str("-".into()));
        assert_eq!(snapshot[0], LoweredValue::Str("x".into()));
        assert_eq!(items[0], LoweredValue::Str("-".into()));
        assert_eq!(snapshot.len(), items.len());
        let mut appended = vec![LoweredValue::Str("y".into())];
        super::super::append_shared_list(&mut items, &mut appended);
        assert_eq!(snapshot.len(), 32);
        assert_eq!(items.len(), 33);
        assert_eq!(items[32], LoweredValue::Str("y".into()));
    }
}

fn lowered_reduce_fields_owned(
    output: LoweredValue,
    key_field: &str,
    value_field: &str,
    span: Span,
) -> Result<(LoweredValue, LoweredValue), RuntimeError> {
    match output {
        LoweredValue::Record(entries) => {
            let mut entries = take_shared(entries);
            let key = entries.remove(key_field).ok_or_else(|| {
                RuntimeError::new("reduce-by-key", "reduce-by record is missing field `key`")
                    .with_span(span)
            })?;
            let value = entries.remove(value_field).ok_or_else(|| {
                RuntimeError::new(
                    "reduce-by-value",
                    "reduce-by record is missing field `value`",
                )
                .with_span(span)
            })?;
            Ok((key, value))
        }
        LoweredValue::RecordVec(entries) => {
            let mut entries: Vec<(Name, LoweredValue)> = entries.iter().cloned().collect();
            let key_index =
                Name::with_lookup(key_field, |name| lowered_record_vec_field_index(&entries, name)).flatten().ok_or_else(|| {
                    RuntimeError::new("reduce-by-key", "reduce-by record is missing field `key`")
                        .with_span(span)
                })?;
            let value_index =
                Name::with_lookup(value_field, |name| lowered_record_vec_field_index(&entries, name)).flatten().ok_or_else(|| {
                    RuntimeError::new(
                        "reduce-by-value",
                        "reduce-by record is missing field `value`",
                    )
                    .with_span(span)
                })?;
            if key_index == value_index {
                return Err(RuntimeError::new(
                    "reduce-by-value",
                    "reduce-by record key and value fields overlap",
                )
                .with_span(span));
            }
            let value = entries.swap_remove(value_index).1;
            let key_index = if value_index < key_index {
                key_index - 1
            } else {
                key_index
            };
            let key = entries.swap_remove(key_index).1;
            Ok((key, value))
        }
        _ => Err(
            RuntimeError::new("reduce-by-value", "reduce-by block must return a record")
                .with_span(span),
        ),
    }
}

fn lowered_reduce_key_value_owned(key: LoweredValue, span: Span) -> Result<String, RuntimeError> {
    match key {
        LoweredValue::Str(value) => Ok(value.to_string()),
        LoweredValue::StrView(value) => Ok(value.as_str().to_string()),
        LoweredValue::Int(value) => Ok(value.to_string()),
        LoweredValue::Bool(value) => Ok(value.to_string()),
        other => Err(RuntimeError::new(
            "type-error",
            format!(
                "reduce-by key must be Str, Int, or Bool, found {}",
                other.type_name()
            ),
        )
        .with_span(span)),
    }
}

fn lowered_reduce_key_value(key: &LoweredValue, span: Span) -> Result<String, RuntimeError> {
    match key {
        LoweredValue::Str(value) => Ok(value.to_string()),
        LoweredValue::StrView(value) => Ok(value.as_str().to_string()),
        LoweredValue::Int(value) => Ok(value.to_string()),
        LoweredValue::Bool(value) => Ok(value.to_string()),
        other => Err(RuntimeError::new(
            "type-error",
            format!(
                "reduce-by key must be Str, Int, or Bool, found {}",
                other.type_name()
            ),
        )
        .with_span(span)),
    }
}

/// Combine the per-key accumulator with the next item's `value` using the
/// `reduce-by` reducer (`--sum`/`--min`/`--max`).
fn lowered_reduce_combine(
    op: ReduceByOp,
    acc: LoweredValue,
    value: LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match op {
        ReduceByOp::Sum => lowered_reduce_sum(acc, value, span),
        ReduceByOp::Min => select_lowered_extremum(acc, value, std::cmp::Ordering::Less, span),
        ReduceByOp::Max => select_lowered_extremum(acc, value, std::cmp::Ordering::Greater, span),
    }
}

fn lowered_reduce_sum(
    acc: LoweredValue,
    value: LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match (acc, value) {
        (LoweredValue::Int(a), LoweredValue::Int(b)) => Ok(LoweredValue::Int(checked_int_binary(BinaryOp::Add, a, b, span)?)),
        (LoweredValue::Float(a), LoweredValue::Float(b)) => Ok(LoweredValue::Float(
            crate::runtime::value::FloatValue::new(a.0 + b.0),
        )),
        (acc @ LoweredValue::Record(_), value @ LoweredValue::Record(_))
        | (acc @ LoweredValue::RecordVec(_), value @ LoweredValue::RecordVec(_))
        | (acc @ LoweredValue::Record(_), value @ LoweredValue::RecordVec(_))
        | (acc @ LoweredValue::RecordVec(_), value @ LoweredValue::Record(_)) => {
            lowered_sum_records(acc, value, span)
        }
        (acc, value) => Err(RuntimeError::new(
            "type-error",
            format!(
                "reduce-by --sum cannot add {} and {}",
                acc.type_name(),
                value.type_name()
            ),
        )
        .with_span(span)),
    }
}

fn lowered_reduce_group_insert(
    groups: &mut BTreeMap<String, LoweredValue>,
    key: String,
    value: LoweredValue,
    op: ReduceByOp,
    span: Span,
) -> Result<(), RuntimeError> {
    if op != ReduceByOp::Sum { validate_lowered_extrema_item(&value, span)?; }
    match groups.entry(key) {
        std::collections::btree_map::Entry::Vacant(slot) => {
            slot.insert(value);
        }
        std::collections::btree_map::Entry::Occupied(mut slot) => {
            let prev = std::mem::replace(slot.get_mut(), LoweredValue::Unit);
            *slot.get_mut() = lowered_reduce_combine(op, prev, value, span)?;
        }
    }
    Ok(())
}

struct LoweredReduceProjection {
    key_field: Name,
    value_fields: Vec<(Name, Name)>,
}

struct LoweredProjectedReduceState {
    projection: LoweredReduceProjection,
    record_indices: Option<LoweredProjectedRecordIndices>,
    output_fields_unique: bool,
}

#[derive(Clone)]
struct LoweredProjectedRecordIndices {
    key: usize,
    values: Vec<usize>,
}

impl LoweredProjectedReduceState {
    fn new(projection: LoweredReduceProjection) -> Self {
        let output_fields_unique = lowered_projected_output_fields_unique(&projection);
        Self {
            projection,
            record_indices: None,
            output_fields_unique,
        }
    }

    fn record_indices_for(&mut self, item: &LoweredValue) -> Option<LoweredProjectedRecordIndices> {
        let LoweredValue::RecordVec(record) = item else {
            return None;
        };
        if let Some(indices) = &self.record_indices
            && lowered_projected_record_indices_match(&self.projection, record, indices)
        {
            return Some(indices.clone());
        }
        self.record_indices = lowered_projected_record_indices(&self.projection, record);
        self.record_indices.clone()
    }
}

fn lowered_projected_output_fields_unique(projection: &LoweredReduceProjection) -> bool {
    for index in 0..projection.value_fields.len() {
        let name = projection.value_fields[index].0;
        if projection.value_fields[..index]
            .iter()
            .any(|(previous, _)| *previous == name)
        {
            return false;
        }
    }
    true
}

fn lowered_projected_record_indices(
    projection: &LoweredReduceProjection,
    record: &[(Name, LoweredValue)],
) -> Option<LoweredProjectedRecordIndices> {
    let key = lowered_record_vec_field_index(record, projection.key_field)?;
    let mut values = Vec::with_capacity(projection.value_fields.len());
    for (_, source_field) in &projection.value_fields {
        values.push(lowered_record_vec_field_index(record, *source_field)?);
    }
    Some(LoweredProjectedRecordIndices { key, values })
}

fn lowered_projected_record_indices_match(
    projection: &LoweredReduceProjection,
    record: &[(Name, LoweredValue)],
    indices: &LoweredProjectedRecordIndices,
) -> bool {
    record
        .get(indices.key)
        .is_some_and(|(name, _)| *name == projection.key_field)
        && indices.values.len() == projection.value_fields.len()
        && indices
            .values
            .iter()
            .zip(&projection.value_fields)
            .all(|(index, (_, source_field))| {
                record
                    .get(*index)
                    .is_some_and(|(name, _)| name == source_field)
            })
}

fn lowered_projected_key_value(
    projection: &LoweredReduceProjection,
    item: &LoweredValue,
    indices: Option<&LoweredProjectedRecordIndices>,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    if let (LoweredValue::RecordVec(record), Some(indices)) = (item, indices) {
        return Ok(record[indices.key].1.clone());
    }
    lowered_record_field_value(item, projection.key_field)
        .ok_or_else(|| RuntimeError::new("missing-field", projection.key_field.to_string()).with_span(span))
}

fn lowered_projected_record_value(
    projection: &LoweredReduceProjection,
    item: &LoweredValue,
    indices: Option<&LoweredProjectedRecordIndices>,
    span: Span,
) -> Result<Vec<(Name, LoweredValue)>, RuntimeError> {
    let mut value = Vec::with_capacity(projection.value_fields.len());
    for (index, (name, source_field)) in projection.value_fields.iter().enumerate() {
        let field_value = if let (LoweredValue::RecordVec(record), Some(indices)) = (item, indices)
        {
            record[indices.values[index]].1.clone()
        } else {
            lowered_record_field_value(item, *source_field)
                .ok_or_else(|| RuntimeError::new("missing-field", source_field.to_string()).with_span(span))?
        };
        value.push((*name, field_value));
    }
    Ok(value)
}

fn lowered_projected_acc_layout_matches(
    projection: &LoweredReduceProjection,
    acc: &[(Name, LoweredValue)],
) -> bool {
    acc.len() == projection.value_fields.len()
        && acc
            .iter()
            .zip(&projection.value_fields)
            .all(|((acc_name, _), (name, _))| acc_name == name)
}

/// The delays a `retry` takes between its attempts.
enum LoweredRetryDelays {
    /// The written delays, one after each failed attempt but the last.
    Listed(Vec<DurationValue>),
    /// Delays that double from the first interval to the cap. Another delay
    /// is taken only while it would end within the limit, measured from the
    /// start of the first attempt.
    Backoff {
        next: u64,
        cap: u64,
        limit: Duration,
        started: Instant,
    },
}

impl LoweredRetryDelays {
    fn backoff(first: u64, cap: u64, limit: u64) -> Self {
        Self::Backoff {
            next: first,
            cap,
            limit: Duration::from_millis(limit),
            started: Instant::now(),
        }
    }

    /// The delay after failed attempt `attempt_index` (from zero), or `None`
    /// when that attempt was the last.
    fn next_delay(&mut self, attempt_index: usize) -> Option<u64> {
        match self {
            Self::Listed(delays) => delays.get(attempt_index).map(|delay| delay.millis),
            Self::Backoff {
                next,
                cap,
                limit,
                started,
            } => {
                let delay = *next;
                let ends = started
                    .elapsed()
                    .checked_add(Duration::from_millis(delay))?;
                if ends > *limit {
                    return None;
                }
                *next = backoff_step(delay, *cap);
                Some(delay)
            }
        }
    }

    /// The most attempts the schedule allows: for a backoff, the count if
    /// every attempt took no time.
    fn max_attempts(&self) -> usize {
        match self {
            Self::Listed(delays) => delays.len() + 1,
            Self::Backoff {
                next, cap, limit, ..
            } => {
                let limit = u64::try_from(limit.as_millis()).unwrap_or(u64::MAX);
                let mut delay = *next;
                let mut waited = 0u64;
                let mut attempts = 1usize;
                loop {
                    let Some(total) = waited.checked_add(delay).filter(|total| *total <= limit)
                    else {
                        return attempts;
                    };
                    let following = backoff_step(delay, *cap);
                    if following == delay {
                        // The delay no longer changes: the rest of the limit
                        // divides into equal steps.
                        let more = (limit - total).checked_div(delay).unwrap_or(u64::MAX);
                        return attempts
                            .saturating_add(1)
                            .saturating_add(usize::try_from(more).unwrap_or(usize::MAX));
                    }
                    waited = total;
                    attempts += 1;
                    delay = following;
                }
            }
        }
    }
}

/// The delay after `delay` in a backoff: twice as long, and never above the
/// cap. A first interval above the cap is taken as written, once.
fn backoff_step(delay: u64, cap: u64) -> u64 {
    if delay > cap / 2 { cap } else { delay * 2 }
}

fn lowered_trace_error_from_value(value: &Value) -> TraceError {
    TraceError::from_value(value)
}

fn lowered_elf_info_value(path: PathValue, info: elf_module::ElfInfo) -> LoweredValue {
    LoweredValue::Record(Arc::new(BTreeMap::from([
        (Arc::from("path"), LoweredValue::Path(path)),
        (Arc::from("class"), LoweredValue::Str(info.class.into())),
        (Arc::from("endian"), LoweredValue::Str(info.endian.into())),
        (Arc::from("machine"), LoweredValue::Str(info.machine.into())),
        (Arc::from("os_abi"), LoweredValue::Str(info.os_abi.into())),
        (Arc::from("type"), LoweredValue::Str(info.elf_type.into())),
        (
            Arc::from("interpreter"),
            LoweredValue::Str(info.interpreter.into()),
        ),
        (Arc::from("soname"), LoweredValue::Str(info.soname.into())),
        (
            Arc::from("needed"),
            LoweredValue::List(
                info.needed
                    .into_iter()
                    .map(|item| LoweredValue::Str(item.into()))
                    .collect(),
            ),
        ),
        (Arc::from("rpath"), LoweredValue::Str(info.rpath.into())),
        (Arc::from("runpath"), LoweredValue::Str(info.runpath.into())),
        (
            Arc::from("flags"),
            LoweredValue::List(
                info.flags
                    .into_iter()
                    .map(|item| LoweredValue::Str(item.into()))
                    .collect(),
            ),
        ),
        (
            Arc::from("dynamic_tags"),
            LoweredValue::List(
                info.dynamic_tags
                    .into_iter()
                    .map(|entry| {
                        LoweredValue::Record(Arc::new(BTreeMap::from([
                            (Arc::from("tag"), LoweredValue::Str(entry.tag.into())),
                            (Arc::from("value"), LoweredValue::Int(entry.value)),
                        ])))
                    })
                    .collect(),
            ),
        ),
    ])))
}

fn child_cpu_ns() -> (i64, i64) {
    // SAFETY: structure(none): reads no prepared IR; rusage is plain integers, for which all-zero bytes are valid.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: structure(none): reads no prepared IR; getrusage writes one rusage into the structure it is given.
    if unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, &mut usage) } != 0 {
        return (0, 0);
    }
    (timeval_ns(usage.ru_utime), timeval_ns(usage.ru_stime))
}

fn cpu_ns_delta(before: (i64, i64)) -> (i64, i64) {
    let (user, system) = child_cpu_ns();
    ((user - before.0).max(0), (system - before.1).max(0))
}

fn lowered_measured_command_record(
    status: ProcessStatus,
    wall_ns: i64,
    user_ns: i64,
    system_ns: i64,
) -> LoweredValue {
    LoweredValue::Record(Arc::new(BTreeMap::from([
        (Arc::from("status"), LoweredValue::Status(Box::new(status))),
        (
            Arc::from("duration_ms"),
            LoweredValue::Int(wall_ns / 1_000_000),
        ),
        (Arc::from("wall_ns"), LoweredValue::Int(wall_ns)),
        (Arc::from("user_ns"), LoweredValue::Int(user_ns)),
        (Arc::from("system_ns"), LoweredValue::Int(system_ns)),
    ])))
}

fn read_host_path_bytes_vec(path: &Path, span: Span) -> Result<Vec<u8>, RuntimeError> {
    std::fs::read(path).map_err(|error| {
        RuntimeError::new("fs-read", format!("{}: {error}", path.display()))
            .with_host_facet(&error)
            .with_span(span)
    })
}

/// The UTF-8 text of a file: the one read behind `read_text` and `read_lines`,
/// so the two cannot disagree on which files they accept or how they fail.
fn read_host_path_text(path: &Path, span: Span) -> Result<String, RuntimeError> {
    String::from_utf8(read_host_path_bytes_vec(path, span)?).map_err(|error| {
        RuntimeError::new(
            "invalid-utf8",
            format!(
                "file is not valid UTF-8 at byte {}",
                error.utf8_error().valid_up_to()
            ),
        )
        .with_span(span)
    })
}

fn read_host_path_prefix(path: &Path, count: i64, span: Span) -> Result<Vec<u8>, RuntimeError> {
    let name = |mut error: RuntimeError| {
        error.message = format!("{}: {}", path.display(), error.message);
        error
    };
    let count = u64::try_from(count).map_err(|_| {
        name(RuntimeError::new("fs-read", "count must not be negative").with_span(span))
    })?;
    let file = std::fs::File::open(path)
        .map_err(|error| name(RuntimeError::host("fs-read", &error).with_span(span)))?;
    let mut bytes = Vec::new();
    file.take(count)
        .read_to_end(&mut bytes)
        .map_err(|error| name(RuntimeError::host("fs-read", &error).with_span(span)))?;
    Ok(bytes)
}

fn read_host_path_bytes(path: &Path, span: Span) -> Result<Arc<[u8]>, RuntimeError> {
    read_host_path_bytes_unnamed(path, span).map_err(|mut error| {
        error.message = format!("{}: {}", path.display(), error.message);
        error
    })
}

fn read_host_path_bytes_unnamed(path: &Path, span: Span) -> Result<Arc<[u8]>, RuntimeError> {
    let mut file = std::fs::File::open(path)
        .map_err(|error| RuntimeError::host("fs-read", &error).with_span(span))?;
    let len = file
        .metadata()
        .map_err(|error| RuntimeError::host("fs-read", &error).with_span(span))?
        .len()
        .try_into()
        .map_err(|_| RuntimeError::new("fs-read", "file is too large").with_span(span))?;
    if len == 0 {
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|error| RuntimeError::host("fs-read", &error).with_span(span))?;
        return Ok(bytes.into());
    }

    // SAFETY: structure(none): reads no prepared IR; zero is a valid u8,
    // and new_zeroed_slice initializes the entire allocation to zero.
    let mut bytes = unsafe { Arc::<[u8]>::new_zeroed_slice(len).assume_init() };
    let buffer = Arc::get_mut(&mut bytes).expect("new Arc has no aliases");
    let mut initialized = 0usize;
    while initialized < len {
        let chunk = &mut buffer[initialized..];
        match file.read(chunk) {
            Ok(0) => return Ok(Arc::from(&buffer[..initialized])),
            Ok(read) => initialized += read,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => {
                return Err(RuntimeError::host("fs-read", &error).with_span(span));
            }
        }
    }

    let mut extra = [0u8; 1];
    loop {
        match file.read(&mut extra) {
            Ok(0) => return Ok(bytes),
            Ok(read) => {
                let mut value = bytes.to_vec();
                value.extend_from_slice(&extra[..read]);
                file.read_to_end(&mut value)
                    .map_err(|error| RuntimeError::host("fs-read", &error).with_span(span))?;
                return Ok(value.into());
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => {
                return Err(RuntimeError::host("fs-read", &error).with_span(span));
            }
        }
    }
}

#[cfg(test)]
#[test]
fn unnamed_host_file_read_preserves_contents_and_empty_files() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("input");
    let span = Span::at(crate::source::SourceId::new(0), 0);
    for contents in [b"\0data\xff".as_slice(), b"".as_slice()] {
        std::fs::write(&path, contents).unwrap();
        assert_eq!(&*read_host_path_bytes_unnamed(&path, span).unwrap(), contents);
    }
}

#[cfg(feature = "native-tests")]
fn create_host_dir_all(path: &Path, operation: &str, span: Span) -> Result<(), RuntimeError> {
    std::fs::create_dir_all(path)
        .map_err(|error| RuntimeError::host(operation, &error).with_span(span))
}

/// Builds a `module-load` error naming the module and its first diagnostics,
/// so a failed `module.load` points at the broken file instead of only the
/// loading call site.
fn module_load_failure(
    stage: &str,
    display_path: &str,
    diagnostics: &[crate::diagnostic::Diagnostic],
    sources: &crate::source::SourceMap,
    span: Span,
) -> RuntimeError {
    const SHOWN: usize = 3;
    let mut causes = diagnostics
        .iter()
        .take(SHOWN)
        .map(|diagnostic| {
            let primary = diagnostic
                .labels
                .iter()
                .find(|label| label.style == crate::diagnostic::LabelStyle::Primary)
                .or_else(|| diagnostic.labels.first());
            let location = primary
                .map(|label| label.span)
                .or(diagnostic.span)
                .and_then(|span| sources.location(span.source_id, span.start()))
                .map(|location| {
                    format!("{}:{}:{}: ", location.file, location.line, location.column)
                })
                .unwrap_or_default();
            let code = diagnostic
                .code
                .map(|code| format!("{code}: "))
                .unwrap_or_default();
            let detail = primary
                .and_then(|label| label.message.as_deref())
                .map(|message| format!(" ({message})"))
                .unwrap_or_default();
            format!("{location}{code}{}{detail}", diagnostic.message)
        })
        .collect::<Vec<_>>();
    if diagnostics.len() > SHOWN {
        causes.push(format!("and {} more", diagnostics.len() - SHOWN));
    }
    RuntimeError::new(
        "module-load",
        format!("module `{display_path}` {stage}: {}", causes.join("; ")),
    )
    .with_span(span)
}

#[derive(PartialEq, Eq)]
struct ModuleSearchContext {
    roots: Arc<[PathBuf]>,
    byte_script_arguments: bool,
    importer_directory: Option<crate::loader::FileIdentity>,
    working_directory: Option<PathBuf>,
    module_path: Option<OsString>,
}

impl ModuleSearchContext {
    fn new(operand: &crate::loader::EntryOperand<'_>, roots: Arc<[PathBuf]>, byte_script_arguments: bool) -> Self {
        Self {
            roots, byte_script_arguments, importer_directory: operand.directory(),
            working_directory: std::env::current_dir().ok(), module_path: std::env::var_os("XSH_MODULE_PATH"),
        }
    }
}

struct PreparedDynamicModule {
    file: Option<crate::loader::FileIdentity>,
    search: ModuleSearchContext,
    entry_source: SourceFile,
    import_resolutions: Vec<crate::loader::ImportResolutionSnapshot>,
    implicit_pure_effects: rustc_hash::FxHashSet<LoweredFunctionKey>,
    local_schemes: FxHashMap<(Name, CallableKind), Arc<crate::sema::schemes::TypeScheme>>,
    checked_contracts: FxHashMap<(Option<Name>, Name, CallableKind), crate::sema::check::CheckedCallableContract>,
    qualified_schemes: BTreeMap<QualifiedName, Arc<crate::sema::schemes::TypeScheme>>,
    export_signatures: Vec<(Name, super::ModuleExportSignature)>,
    module_program: Arc<super::indexed::full::FullProgram>,
    exported_functions: Vec<(Name, CallableKind)>,
    exported_let_names: Vec<Name>,
    harvest: Arc<super::LoweredSharedState>,
}

impl PreparedDynamicModule {
    fn unchanged(&self, search: &ModuleSearchContext, entry_bytes: &[u8], reads: &crate::loader::ModuleSourceReads) -> bool {
        search.working_directory.is_some() && search.importer_directory.is_some() && &self.search == search
            && self.entry_source.text().as_bytes() == entry_bytes
            && self
                .import_resolutions
                .iter()
                .all(|resolution| resolution.unchanged(&search.roots, reads))
    }
}

#[derive(Clone)]
pub(super) struct CachedModule {
    prepared: Arc<PreparedDynamicModule>,
    record: RecordMap,
}

struct ModuleTopLevelValues {
    exports: RecordMap,
    visible_bindings: Vec<(Name, super::RuntimeBindingIdentity)>,
    lexical_bindings: Arc<super::BindingStore>,
    binding_graph_edges: Arc<FxHashMap<super::RuntimeBindingIdentity, Vec<u64>>>,
    dynamic_functions: Arc<FxHashMap<QualifiedName, super::DynamicFunction>>,
    export_signatures: Arc<FxHashMap<FunctionName, super::ModuleExportSignature>>,
    module_cache: Arc<FxHashMap<OsString, CachedModule>>,
}

type PreparedDynamicModules = std::sync::Mutex<FxHashMap<OsString, Arc<PreparedDynamicModule>>>;

fn prepared_dynamic_modules() -> &'static PreparedDynamicModules {
    static MODULES: std::sync::OnceLock<PreparedDynamicModules> = std::sync::OnceLock::new();
    MODULES.get_or_init(Default::default)
}

fn dynamic_workspaces() -> &'static std::sync::Mutex<FxHashMap<Arc<[PathBuf]>, crate::loader::DynamicLoadWorkspace>> {
    static WORKSPACES: std::sync::OnceLock<std::sync::Mutex<FxHashMap<Arc<[PathBuf]>, crate::loader::DynamicLoadWorkspace>>> = std::sync::OnceLock::new();
    WORKSPACES.get_or_init(Default::default)
}

/// The key of a loaded module: the path of the module already loaded from this
/// file, whatever its spelling, or else the exact bytes of the resolved path.
fn dynamic_module_key(operand: &crate::loader::EntryOperand<'_>) -> OsString {
    let path = operand.resolved_path().as_os_str();
    let modules = prepared_dynamic_modules().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let same_file = |module: &PreparedDynamicModule| module.file.is_some() && module.file == operand.file();
    if modules.get(path).is_some_and(|module| same_file(module)) {
        return path.to_os_string();
    }
    modules.iter().find(|(spelling, module)| same_file(module) && operand.is_spelled(Path::new(spelling)))
        .map_or_else(|| path.to_os_string(), |(spelling, _)| spelling.clone())
}

fn lookup_prepared_dynamic_module(
    key: &OsStr,
    search: &ModuleSearchContext,
    entry_bytes: &[u8],
    reads: &crate::loader::ModuleSourceReads,
) -> Option<Arc<PreparedDynamicModule>> {
    let prepared = prepared_dynamic_modules()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(key)
        .cloned()?;
    prepared.unchanged(search, entry_bytes, reads).then_some(prepared)
}

fn store_prepared_dynamic_module(key: &OsStr, prepared: &Arc<PreparedDynamicModule>) {
    prepared_dynamic_modules()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key.to_os_string(), Arc::clone(prepared));
}

fn profile_prepare_phase<T>(profile: &mut Option<Box<ProfileState>>, kind: SiteKind, span: Span, module: &Option<Arc<str>>, operation: impl FnOnce() -> T) -> T {
    if let Some(profile) = profile.as_mut() { profile.enter(SiteKey { kind, definition: None, call_site: Some(span), module: module.clone(), function_name: None }); }
    let result = operation();
    if let Some(profile) = profile.as_mut() { profile.exit(); }
    result
}

fn prepare_dynamic_module(
    operand: &crate::loader::EntryOperand<'_>,
    display_path: &str,
    bytes: Vec<u8>,
    search: ModuleSearchContext,
    span: Span,
    profile: &mut Option<Box<ProfileState>>,
    module: Option<Arc<str>>,
    reads: &crate::loader::ModuleSourceReads,
    cache: Option<&crate::prepared_cache::PreparedCache>,
) -> Result<PreparedDynamicModule, RuntimeError> {
    use crate::loader::entry_source_from_path;

    let key = crate::loader::path_key(operand.resolved_path());
    let roots = Arc::clone(&search.roots);
    let module_roots = &roots;
    let byte_script_arguments = search.byte_script_arguments;
    let entry_source = entry_source_from_path(operand.path, bytes.clone());
    if !entry_source.diagnostics.is_empty() {
        return Err(module_load_failure(
            "failed to load",
            display_path,
            &entry_source.diagnostics,
            &entry_source.sources,
            span,
        ));
    }
    let locator = cache.and_then(|cache| cache.module_manifest(operand, module_roots, byte_script_arguments, &entry_source.sources));
    let mut lookup = if cache.is_some() { Lookup::Miss } else { Lookup::Disabled };
    let manifest = match locator.as_ref().map(crate::prepared_cache::PreparedCacheEntry::read_manifest) {
        Some(Ok(manifest)) => Some(manifest),
        Some(Err(Unread::Refused)) => {
            lookup = Lookup::Rejected;
            None
        }
        Some(Err(Unread::Absent)) | None => None,
    };
    let early_image = locator.as_ref().zip(manifest.as_deref()).and_then(|(locator, manifest)| {
        let sources = crate::prepared_cache::replay_module_manifest(entry_source.sources.clone(), manifest, reads)?;
        let image = locator.closure_entry(&sources, manifest);
        let bytes = image.read_module_image();
        Some((image, bytes))
    });
    let mut probes = locator.as_ref().map(|_| crate::loader::EntryProbes::default());
    let loaded = profile_prepare_phase(profile, SiteKind::PrepareParse, span, &module, || {
        let mut workspaces = dynamic_workspaces().lock().unwrap_or_else(|poisoned| {
            let mut workspaces = poisoned.into_inner();
            workspaces.clear();
            workspaces
        });
        let workspace = workspaces.entry(Arc::clone(module_roots)).or_default();
        match workspace.load_entry(display_path, &operand.importer, bytes.clone(), module_roots, reads, probes.as_mut()) {
            Ok(loaded) => loaded,
            Err(_) => {
                *workspace = Default::default();
                probes = locator.as_ref().map(|_| crate::loader::EntryProbes::default());
                workspace.load_entry(display_path, &operand.importer, bytes, module_roots, reads, probes.as_mut()).unwrap_or_else(|_| unreachable!("fresh workspace cannot be stale"))
            }
        }
    });
    let mut module_sources = loaded.sources;
    let parsed = loaded.parsed;
    let module_source_id = loaded.entry_id;
    if let Some(origin) = entry_source.sources.get(entry_source.source_id).and_then(SourceFile::origin) {
        module_sources.record_origin(module_source_id, origin.to_owned());
    }
    let records = loaded.records;
    let import_resolutions = loaded.import_resolutions;
    if !parsed.diagnostics.is_empty() {
        return Err(module_load_failure(
            "failed to parse",
            display_path,
            &parsed.diagnostics,
            &module_sources,
            span,
        ));
    }
    let owner = parsed.arena.symbol_owner().clone();
    owner.with_current(|| {
        let mut parsed = parsed;
        parsed.arena.root_nominal_namespace = Some(Name::intern(&key));
        validate_dynamic_module_top_level(&parsed.arena, display_path, span)?;
        let exported_functions = Evaluator::module_namespace_export_functions(&parsed.arena);
        let exported_let_names = Evaluator::module_namespace_export_let_names(&parsed.arena);
        let module_source = module_sources.get(module_source_id).expect("loaded module source exists");
        let module_text = module_source.text();
        let type_program = Arc::new(parsed.arena);
        let program = type_program.as_ref();

        let doc_diagnostics =
            crate::sema::check::Checker::check_public_module_docs(program, module_text);
        if let Some(diagnostic) = doc_diagnostics.first() {
            return Err(RuntimeError::new(
                "module-load",
                format!(
                    "loaded module has undocumented exports: {}",
                    diagnostic.message
                ),
            )
            .with_span(span));
        }

        let binding_namespace = super::indexed::full::FullProgram::fresh_binding_namespace();
        let shared_sources = Arc::new(module_sources.clone());
        let publication = locator.zip(probes).and_then(|(locator, probes)| {
            let layout = Arc::new(super::indexed::full::program_image::ModuleImageLayout::new(program, module_source_id, &shared_sources)?);
            let store = locator.prepare_module_store(&shared_sources, program, &layout.sources, &probes, &import_resolutions, manifest.as_deref())?;
            Some((store, layout))
        });
        let image = publication.as_ref().and_then(|(store, _)| match early_image {
            Some((entry, bytes)) if entry.same_image(&store.image) => bytes,
            _ => store.image.read_module_image(),
        }.inspect_err(|unread| if *unread == Unread::Refused { lookup = Lookup::Rejected }).ok());
        if image.is_some() {
            lookup = Lookup::Rejected;
        }
        let check = |records: &crate::sema::check::SharedModuleRecords, profile: &mut Option<Box<ProfileState>>| {
            let (checked, contracts) = profile_prepare_phase(profile, SiteKind::PrepareCheck, span, &module, || {
                let checked = records.check_compact_root(&type_program, &module_sources, program.statements, module_source_id, byte_script_arguments);
                let contracts = units::checked_contracts(checked.declarations());
                (checked, contracts)
            });
            let errors = checked.errors();
            if !errors.is_empty() {
                return Err(module_load_failure(
                    "failed to check",
                    display_path,
                    &errors,
                    &module_sources,
                    span,
                ));
            }
            Ok((checked, contracts))
        };
        let shared_units = units::shared_dynamic_units(module_roots, &owner);
        let units = units::Units::new(program, &shared_sources, &shared_units, byte_script_arguments, cache);
        let mut hit_lower_samples = None;
        let mut kept_proof = None;
        let hit = image.and_then(|stored| {
            let started = profile.is_some().then(super::profile::SiteStart::now);
            let (store, layout) = publication.as_ref()?;
            let (decoded, proof) = super::indexed::full::program_image::load_module_image(
                stored.image(), stored.image_digest(), stored.proof(), &shared_sources, store.image.digests(), &owner, layout, store.image.proof_policy(),
            )?;
            if !units.link_root(&decoded) { return None; }
            let identities = decoded.function_identities().ok()?;
            let derived = derived_module_interface(&identities, &decoded, program, &exported_functions);
            hit_lower_samples = started.map(|started| (started, super::profile::SiteStart::now()));
            kept_proof = Some((stored, proof));
            Some((decoded, derived))
        });
        let implicit_pure_effects = implicit_pure_effects(program);
        let mut refused_check = None;
        let hit = match hit {
            Some((decoded, None)) => {
                let (checked, contracts) = check(&records, profile)?;
                if exports_run_under_verified_signatures(&decoded, &implicit_pure_effects, checked.declarations(), &exported_functions) {
                    let declarations = checked.into_runtime_declarations();
                    let interface = checked_module_interface(program, &declarations, contracts, &exported_functions, &decoded);
                    receipt::module(Lookup::HitChecked, Store::Unattempted);
                    Some((decoded, interface))
                } else {
                    refused_check = Some((checked, contracts));
                    None
                }
            }
            Some((decoded, Some(derived))) => {
                receipt::module(Lookup::Hit, Store::Unattempted);
                #[cfg(test)]
                CHECKLESS_MODULE_HITS.with(|hits| hits.set(hits.get() + 1));
                let export_signatures = exported_functions.iter().map(|&(name, kind)| {
                    let sig = verified_export_signature(&decoded, &implicit_pure_effects, LoweredFunctionKey::Name(name), kind)
                        .expect("a bound module has a verified signature for every lowered function");
                    (name, super::ModuleExportSignature { kind, sig })
                }).collect::<Vec<_>>();
                if module_interface_oracle() {
                    let (checked, contracts) = check(&records.detached(), &mut None)
                        .unwrap_or_else(|error| panic!("module `{display_path}`: the checker refuses a module its image runs: {error:?}"));
                    let declarations = checked.into_runtime_declarations();
                    let checked = checked_module_interface(program, &declarations, contracts, &exported_functions, &decoded);
                    fn keyed(contracts: &[((Option<Name>, Name, CallableKind), crate::sema::check::CheckedCallableContract)])
                        -> BTreeMap<(Option<Name>, Name, CallableKind), &crate::sema::check::CheckedCallableContract>
                    {
                        contracts.iter().map(|(key, contract)| (*key, contract)).collect()
                    }
                    let (derived_contracts, checked_contracts) = (keyed(&derived.checked_contracts), keyed(&checked.checked_contracts));
                    let differing = derived_contracts.keys().chain(checked_contracts.keys()).collect::<std::collections::BTreeSet<_>>().into_iter()
                        .filter(|key| match (derived_contracts.get(key), checked_contracts.get(key)) {
                            (Some(derived), Some(checked)) => !derived.matches_prepared_cache_oracle(checked),
                            _ => true,
                        })
                        .map(|key| {
                            let (derived, checked) = (derived_contracts.get(key), checked_contracts.get(key));
                            (key, derived, checked, derived.map(|contract| contract.to_string()), checked.map(|contract| contract.to_string()))
                        }).collect::<Vec<_>>();
                    assert!(differing.is_empty(), "module `{display_path}`: the derived contracts differ from the checked ones\n(key, derived, checked, derived spelling, checked spelling): {differing:#?}");
                    assert!(checked.qualified_schemes == derived.qualified_schemes,
                        "module `{display_path}`: the derived qualified schemes differ from the checked ones\nderived: {:#?}\nchecked: {:#?}", derived.qualified_schemes, checked.qualified_schemes);
                    assert!(checked.local_schemes.is_empty(), "module `{display_path}`: a bound module has local schemes: {:#?}", checked.local_schemes);
                    assert!(same_export_signatures(&export_signatures, &checked.export_signatures),
                        "module `{display_path}`: the verified export signatures differ from the checked ones\nverified: {export_signatures:#?}\nchecked: {:#?}", checked.export_signatures);
                }
                let DerivedModuleInterface { checked_contracts, qualified_schemes } = derived;
                Some((decoded, CheckedModuleInterface { checked_contracts, qualified_schemes, export_signatures, local_schemes: Vec::new() }))
            }
            None => None,
        };
        if hit.is_some() {
            if let (Some(profile), Some((started, ended))) = (profile.as_mut(), hit_lower_samples) {
                profile.record_completed_between(
                    SiteKey { kind: SiteKind::PrepareLower, definition: None, call_site: Some(span), module: module.clone(), function_name: None },
                    started,
                    ended,
                );
            }
            if let Some((store, _)) = publication.as_ref() {
                store.restore_manifest();
                if let Some((stored, proof)) = kept_proof.take() {
                    store.image.keep_proof(&stored, proof);
                }
            }
        }
        let (mut module_program, interface) = match hit {
            Some(hit) => hit,
            None => {
                let (checked, contracts) = match refused_check {
                    Some(checked) => checked,
                    None => check(&records, profile)?,
                };
                let mut declarations = checked.into_compact();
                declarations.loaded_with_byte_arguments = byte_script_arguments;
                let view = crate::sema::check::CheckBundleView::for_root(program, program.statements, Some(&module_sources), Some(module_source_id));
                let (built, interface) = profile_prepare_phase(profile, SiteKind::PrepareLower, span, &module, || {
                    let build = |scope: &super::lower::CompactRootScope<'_>| super::indexed::full::FullBuilder::build_compact_with_scope(
                        program,
                        &declarations,
                        module_text,
                        Arc::clone(&shared_sources),
                        module_source_id,
                        false,
                        super::lower::StdlibLowerLinkage::External,
                        scope,
                    );
                    let root_scope = super::lower::CompactRootScope::from_view(&view).without_dynamic_tests(program);
                    let built = units.build_root(
                        module_source_id, units::Checked { declarations: &declarations, contracts: &contracts }, &root_scope, &[], build,
                    )?;
                    let interface = checked_module_interface(program, &declarations, contracts, &exported_functions, &built);
                    let store = if let Some((store, layout)) = publication
                        && let Ok(bytes) = super::indexed::full::program_image::encode_module_image(&built, store.image.digests(), layout)
                    {
                        if store.store_module(&bytes) { Store::Stored } else { Store::Failed }
                    } else if lookup == Lookup::Disabled {
                        Store::Unattempted
                    } else {
                        Store::Declined
                    };
                    receipt::module(lookup, store);
                    Ok((built, interface))
                })
                .map_err(|error: super::indexed::IrBuildError| {
                    let message = match error.detail {
                        Some(detail) => format!(
                            "loaded module could not encode `{}`: {detail}",
                            error.construct
                        ),
                        None => format!("loaded module could not encode `{}`", error.construct),
                    };
                    RuntimeError::new(
                        "module-load",
                        message,
                    )
                    .with_span(span)
                })?;
                (built, interface)
            }
        };
        module_program.set_binding_namespace(binding_namespace);
        module_program.mark_dynamic_module();
        let module_program = Arc::new(module_program);

        let CheckedModuleInterface { checked_contracts, qualified_schemes, export_signatures, local_schemes } = interface;
        let mut child = Evaluator::new_with_sources(Vec::new(), module_sources.clone());
        child.indexed_program = Some(Arc::clone(&module_program));
        child.module_roots = Arc::clone(module_roots);
        let harvest = child.lowered_shared_state();
        units.record();
        Ok(PreparedDynamicModule {
            file: operand.file(),
            local_schemes: local_schemes.into_iter().collect(),
            checked_contracts: checked_contracts.into_iter().collect(),
            search,
            entry_source: module_source.clone(),
            import_resolutions,
            implicit_pure_effects,
            qualified_schemes: qualified_schemes.into_iter().collect(),
            export_signatures,
            module_program,
            exported_functions,
            exported_let_names,
            harvest,
        })
    })
}

#[cfg(test)]
thread_local! {
    static CHECKLESS_MODULE_HITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn module_interface_oracle() -> bool {
    static ORACLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ORACLE.get_or_init(|| cfg!(test) || std::env::var_os("XSH_PREPARED_CACHE_ORACLE").is_some_and(|value| value == "1"))
}

struct CheckedModuleInterface {
    checked_contracts: Vec<((Option<Name>, Name, CallableKind), crate::sema::check::CheckedCallableContract)>,
    qualified_schemes: Vec<(QualifiedName, Arc<crate::sema::schemes::TypeScheme>)>,
    export_signatures: Vec<(Name, super::ModuleExportSignature)>,
    local_schemes: Vec<((Name, CallableKind), Arc<crate::sema::schemes::TypeScheme>)>,
}

fn checked_module_interface(
    program: &ArenaProgram,
    declarations: &crate::sema::check::CompactDeclOutput,
    checked_contracts: FxHashMap<(Option<Name>, Name, CallableKind), crate::sema::check::CheckedCallableContract>,
    exported_functions: &[(Name, CallableKind)],
    lowered: &super::indexed::full::FullProgram,
) -> CheckedModuleInterface {
    let local_schemes = program.statement_ids().filter_map(|statement| {
        let statement = program.arena.core_stmt_id(statement);
        let statement = match program.arena.stmt_kind(statement) {
            crate::syntax::arena::ArenaStmtKind::Export(inner) => program.arena.core_stmt_id(inner),
            _ => statement,
        };
        let (definition, kind) = match program.arena.stmt_kind(statement) {
            crate::syntax::arena::ArenaStmtKind::PureDef(id) => (id, CallableKind::Pure),
            crate::syntax::arena::ArenaStmtKind::ProcDef(id) => (id, CallableKind::Proc),
            crate::syntax::arena::ArenaStmtKind::StreamDef(id) => (id, CallableKind::Stream),
            _ => return None,
        };
        let definition = program.arena.function_def(definition);
        let body = program.arena.span(program.arena.block(definition.body).span);
        declarations.scheme_bodies.get(&body).map(|facts| ((definition.name, kind), Arc::clone(facts.scheme())))
    }).collect::<Vec<_>>();
    let mut consumed = rustc_hash::FxHashSet::default();
    let export_signatures = exported_functions.iter().filter_map(|&(name, kind)| {
        let signatures = match kind {
            CallableKind::Pure => &declarations.pures,
            CallableKind::Proc => &declarations.procs,
            CallableKind::Stream => &declarations.streams,
        };
        let signature = signatures.get(&name).filter(|_| consumed.insert((name, kind)))?;
        let sig = super::CallableType {
            params: signature.params.clone(),
            return_ty: Box::new(signature.return_ty.clone()),
            effects: crate::sema::types::CallableEffects::from_clause(signature.effects.clone()),
        };
        Some((name, super::ModuleExportSignature { kind, sig }))
    }).collect();
    let lowered_functions = lowered.function_identities().unwrap_or_default().into_iter().collect::<rustc_hash::FxHashSet<_>>();
    let lowered_function = |namespace: Option<Name>, name: Name, kind: CallableKind| lowered_functions.contains(&(match namespace {
        None => LoweredFunctionKey::Name(name),
        Some(namespace) => LoweredFunctionKey::Qualified(QualifiedName::new(namespace, name)),
    }, kind));
    let checked_contracts = checked_contracts.into_iter()
        .filter(|((namespace, name, kind), _)| lowered_function(*namespace, *name, *kind)).collect();
    let qualified_schemes = declarations.function_schemes.iter()
        .filter(|(name, scheme)| lowered_function(Some(name.namespace), name.member, scheme.kind()))
        .map(|(name, scheme)| (*name, Arc::clone(scheme))).collect();
    CheckedModuleInterface { checked_contracts, qualified_schemes, export_signatures, local_schemes }
}

fn same_export_signatures(left: &[(Name, super::ModuleExportSignature)], right: &[(Name, super::ModuleExportSignature)]) -> bool {
    fn keyed(signatures: &[(Name, super::ModuleExportSignature)]) -> BTreeMap<(Name, CallableKind), &super::CallableType> {
        signatures.iter().map(|(name, signature)| ((*name, signature.kind), &signature.sig)).collect()
    }
    left.len() == right.len() && keyed(left).len() == left.len() && keyed(left) == keyed(right)
}

fn implicit_pure_effects(source: &ArenaProgram) -> rustc_hash::FxHashSet<LoweredFunctionKey> {
    use crate::syntax::arena::ArenaStmtKind;
    let implicit = |statement| {
        let statement = source.arena.core_stmt_id(statement);
        let statement = match source.arena.stmt_kind(statement) {
            ArenaStmtKind::Export(inner) => source.arena.core_stmt_id(inner),
            _ => statement,
        };
        let ArenaStmtKind::PureDef(definition) = source.arena.stmt_kind(statement) else { return None };
        let definition = source.arena.function_def(definition);
        (definition.effects.is_none() && !definition.test_declaration).then_some(definition.name)
    };
    source.statement_ids().filter_map(implicit).map(LoweredFunctionKey::Name)
        .chain(source.modules.iter().flat_map(|module| source.module_statements(module).filter_map(implicit)
            .map(|name| LoweredFunctionKey::Qualified(QualifiedName::new(module.name, name)))))
        .collect()
}

fn verified_export_signature(
    program: &super::indexed::full::FullProgram,
    implicit_pure_effects: &rustc_hash::FxHashSet<LoweredFunctionKey>,
    key: LoweredFunctionKey,
    kind: CallableKind,
) -> Option<super::CallableType> {
    let mut sig = program.verified_callable_type(key, kind)?;
    if kind == CallableKind::Pure && implicit_pure_effects.contains(&key) {
        sig.effects = crate::sema::types::CallableEffects::from_clause(None::<Vec<crate::syntax::node::Effect>>);
    }
    Some(sig)
}

fn exports_run_under_verified_signatures(
    program: &super::indexed::full::FullProgram,
    implicit_pure_effects: &rustc_hash::FxHashSet<LoweredFunctionKey>,
    declarations: &crate::sema::check::CheckedDeclarations,
    exported_functions: &[(Name, CallableKind)],
) -> bool {
    use crate::sema::check::CheckedFunctionKind;
    let lowered = |&(name, kind): &(Name, CallableKind)| program.function_view(LoweredFunctionKey::Name(name), kind).is_ok_and(|function| function.is_some());
    exported_functions.iter().all(lowered) && declarations.functions.values().all(|declaration| {
        let kind = match declaration.kind {
            CheckedFunctionKind::Pure => CallableKind::Pure,
            CheckedFunctionKind::Proc => CallableKind::Proc,
            CheckedFunctionKind::Stream => CallableKind::Stream,
            CheckedFunctionKind::CliMain => return true,
        };
        let Some(signature) = declaration.signature.as_ref()
            .filter(|_| declaration.namespace.is_none() && exported_functions.contains(&(declaration.name, kind)))
        else {
            return true;
        };
        let checked = super::CallableType {
            params: signature.params.iter().cloned()
                .map(|mut parameter| { parameter.ty = canonical_error_facets(parameter.ty); parameter }).collect(),
            return_ty: Box::new(canonical_error_facets(signature.return_ty.clone())),
            effects: crate::sema::types::CallableEffects::from_clause(signature.effects.clone()),
        };
        verified_export_signature(program, implicit_pure_effects, LoweredFunctionKey::Name(declaration.name), kind)
            .is_some_and(|verified| verified == checked)
    })
}

/// Lowering resolves an error facet written through an imported module, such
/// as `errors.Timeout`, to the facet itself, so the checked signature of a
/// prepared export is compared in that form.
fn canonical_error_facets(ty: Type) -> Type {
    match ty {
        Type::ErrorFacet(facet) => Type::ErrorFacet(facet.as_str().rsplit_once('.').map_or(facet, |(_, facet)| Name::intern(facet))),
        Type::List(item) => Type::List(Box::new(canonical_error_facets(*item))),
        Type::Stream(item) => Type::Stream(Box::new(canonical_error_facets(*item))),
        Type::Set(item) => Type::Set(Box::new(canonical_error_facets(*item))),
        Type::Optional(item) => Type::Optional(Box::new(canonical_error_facets(*item))),
        Type::Map(key, value) => Type::Map(Box::new(canonical_error_facets(*key)), Box::new(canonical_error_facets(*value))),
        Type::Result(ok, error) => Type::Result(Box::new(canonical_error_facets(*ok)), Box::new(canonical_error_facets(*error))),
        Type::Union(members) => Type::Union(members.into_iter().map(canonical_error_facets).collect()),
        Type::Record(fields) => Type::Record(fields.iter().map(|(name, ty)| (*name, canonical_error_facets(ty.clone()))).collect::<BTreeMap<_, _>>().into()),
        ty => ty,
    }
}

struct DerivedModuleInterface {
    checked_contracts: Vec<((Option<Name>, Name, CallableKind), crate::sema::check::CheckedCallableContract)>,
    qualified_schemes: Vec<(QualifiedName, Arc<crate::sema::schemes::TypeScheme>)>,
}

fn derived_module_interface(
    identities: &[(LoweredFunctionKey, CallableKind)],
    program: &super::indexed::full::FullProgram,
    source: &ArenaProgram,
    exported_functions: &[(Name, CallableKind)],
) -> Option<DerivedModuleInterface> {
    if program.has_scheme_contracts() {
        return None;
    }
    let named_identities: std::collections::BTreeSet<_> = identities.iter().filter_map(|&(key, kind)| {
        match key {
            LoweredFunctionKey::Name(name) => Some((name, kind)),
            LoweredFunctionKey::Qualified(_) => None,
        }
    }).collect();
    if !exported_functions.iter().all(|identity| named_identities.contains(identity)) {
        return None;
    }
    let schemas = SourceSchemas { source, constructors: std::cell::OnceCell::new(), wire_enums: std::cell::OnceCell::new(), verified: std::cell::RefCell::default() };
    let mut interface = DerivedModuleInterface { checked_contracts: Vec::new(), qualified_schemes: Vec::new() };
    let definitions = source_function_definitions(source);
    for &(key, kind) in identities {
        let (namespace, name) = match key {
            LoweredFunctionKey::Name(name) => (None, name),
            LoweredFunctionKey::Qualified(name) => (Some(name.namespace), name.member),
        };
        let (definition, exported) = definitions.get(&(namespace, name, kind)).copied()
            .filter(|(definition, _)| !definition.test_declaration)?;
        let contract = derived_ground_contract(program, &schemas, key, namespace, kind, definition)?;
        if exported && let Some(namespace) = namespace {
            interface.qualified_schemes.push((QualifiedName::new(namespace, name), Arc::clone(contract.scheme())));
        }
        interface.checked_contracts.push(((namespace, name, kind), contract));
    }
    interface.checked_contracts.sort_by_key(|entry| entry.0);
    interface.qualified_schemes.sort_by_key(|entry| entry.0);
    if interface.checked_contracts.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return None;
    }
    Some(interface)
}

struct SourceSchemas<'a> {
    source: &'a ArenaProgram,
    constructors: std::cell::OnceCell<crate::sema::constants::RecordConstructors>,
    wire_enums: std::cell::OnceCell<Option<crate::sema::wire_enums::PreparedWireEnums>>,
    verified: std::cell::RefCell<BTreeMap<crate::syntax::arena::TypeDefId, crate::sema::check::SchemaIdentity>>,
}

impl SourceSchemas<'_> {
    fn constructors(&self) -> &crate::sema::constants::RecordConstructors {
        self.constructors.get_or_init(|| crate::sema::constants::RecordConstructors::collect(self.source))
    }

    fn identities(
        &self,
        program: &super::indexed::full::FullProgram,
        definitions: std::collections::BTreeSet<crate::syntax::arena::TypeDefId>,
    ) -> Option<Arc<BTreeMap<crate::syntax::arena::TypeDefId, crate::sema::check::SchemaIdentity>>> {
        if definitions.is_empty() { return Some(Arc::default()); }
        let constructors = self.constructors();
        let declared = definitions.iter().all(|&definition| {
            definition.index() < self.source.arena.type_defs.len() && {
                let namespace = constructors.namespace(definition);
                constructors.definition(namespace, self.source.arena.type_def(definition).name) == Some(definition)
                    && namespace.is_none_or(|namespace| self.source.modules.iter().any(|module| module.name == namespace))
            }
        });
        if !declared { return None; }
        let wire_enums = self.wire_enums.get_or_init(|| {
            let literals = crate::sema::constants::PreparedConstants::default();
            let (wire_enums, unresolved) = crate::sema::wire_enums::PreparedWireEnums::prepare(self.source, |expr| literals.analyze_expression(&self.source.arena, expr));
            unresolved.is_empty().then_some(wire_enums)
        }).as_ref()?;
        let mut verified = self.verified.borrow_mut();
        let unverified = definitions.iter().copied().filter(|definition| !verified.contains_key(definition)).collect::<Vec<_>>();
        if !unverified.is_empty() {
            let identities = crate::sema::check::schema_identities(self.source, constructors, wire_enums, unverified);
            if !identities.iter().all(|(definition, identity)| program.owned_schema_identity(*definition) == Some(identity)) { return None; }
            verified.extend(identities.iter().map(|(definition, identity)| (*definition, identity.clone())));
        }
        Some(Arc::new(definitions.into_iter().map(|definition| (definition, verified[&definition].clone())).collect()))
    }
}

fn derived_ground_contract(
    program: &super::indexed::full::FullProgram,
    schemas: &SourceSchemas<'_>,
    key: LoweredFunctionKey,
    namespace: Option<Name>,
    kind: CallableKind,
    definition: &crate::syntax::arena::ArenaFunctionDef,
) -> Option<crate::sema::check::CheckedCallableContract> {
    use crate::sema::schemes::{SchemeParameter, TypeScheme};
    let verified = program.verified_callable_type(key, kind)?;
    let (parameters, result) = program.verified_ground_schemas(key, kind)?;
    let (arena, constructors) = (&schemas.source.arena, schemas.constructors());
    let declared = arena.params(definition.params);
    if declared.len() != verified.params.len() || parameters.len() != verified.params.len() { return None; }
    let declared_result = crate::sema::check::declared_return_schema(constructors, arena, definition, namespace);
    let declared_parameters = declared.iter()
        .map(|parameter| crate::sema::check::declared_parameter_schema(constructors, arena, parameter, namespace)).collect::<Vec<_>>();
    let proven = |declared: &Option<crate::sema::constants::SchemaExpectation>, verified: &Option<crate::sema::constants::SchemaExpectation>|
        declared.as_ref().filter(|schema| !schema.is_vacuous()) == verified.as_ref();
    fn names_error_facet(ty: &crate::sema::types::Type) -> bool {
        let mut facet = matches!(ty, crate::sema::types::Type::ErrorFacet(_));
        ty.for_each_child(|child| facet |= names_error_facet(child));
        facet
    }
    let annotated = |annotation: crate::syntax::arena::TypeExprId, verified: &crate::sema::types::Type|
        constructors.resolve_type_checked(arena, annotation, namespace).ok().as_ref() == Some(verified);
    if names_error_facet(&verified.return_ty) || verified.params.iter().any(|parameter| names_error_facet(&parameter.ty))
        || !proven(&declared_result, &result)
        || declared.iter().zip(&verified.params).any(|(declared, verified)|
            declared.name != verified.name || declared.default.is_some() != verified.defaulted || declared.rest != verified.rest
                || declared.annotation.is_some_and(|annotation| !annotated(annotation, &verified.ty)))
        || declared_parameters.iter().zip(&parameters).any(|(declared, verified)| !proven(declared, verified))
        || (!definition.return_ty_defaulted && !annotated(definition.return_ty, &verified.return_ty))
        || definition.effects.is_some_and(|effects| verified.effects != crate::sema::types::CallableEffects::finite(arena.effects(effects)))
    {
        return None;
    }
    let types = verified.params.iter().map(|parameter| parameter.ty.clone()).chain(std::iter::once((*verified.return_ty).clone())).collect::<Vec<_>>();
    let constraints = crate::sema::constraints::TypeConstraints::default();
    let generalized = constraints.generalize_types(&types, 0).ok()?;
    if !generalized.type_parameters.is_empty() || !generalized.row_parameters.is_empty() { return None; }
    let generalize = |schema: Option<crate::sema::constants::SchemaExpectation>|
        schema.map(|schema| constraints.generalize_scoped_schema(&schema, &generalized)).transpose().ok();
    let return_schema = generalize(declared_result)?;
    let parameter_schemas = declared_parameters.into_iter().map(generalize).collect::<Option<Vec<_>>>()?;
    let crate::sema::constraints::GeneralizedTypes { mut types, requirements, .. } = generalized;
    let return_type = types.pop()?;
    let params = declared.iter().zip(types).zip(parameter_schemas).map(|((parameter, ty), schema_expectation)| SchemeParameter {
        name: parameter.name,
        ty,
        schema_expectation,
        defaulted: parameter.default.is_some(),
        rest: parameter.rest,
    }).collect();
    let implicit = definition.effects.is_none();
    let effects = if kind == CallableKind::Pure && implicit { None } else { Some(verified.effects.concrete().ok()??) };
    let callable = crate::sema::schemes::CallableScheme::new(
        Vec::new(), Vec::new(), params, return_type, return_schema, !definition.return_ty_defaulted, requirements,
    ).ok()?;
    let scheme = TypeScheme::with_callable(kind, Arc::new(callable), crate::sema::effects::CheckedEffects::from_clause(effects),
        kind != CallableKind::Pure && implicit).ok()?;
    let identities = schemas.identities(program, crate::sema::check::scheme_schema_definitions(&scheme))?;
    Some(crate::sema::check::CheckedCallableContract::from_parts(Arc::new(scheme), schemas.source.symbol_owner().clone(), identities))
}

type SourceFunctionDefinitions<'a> = BTreeMap<
    (Option<Name>, Name, CallableKind),
    (&'a crate::syntax::arena::ArenaFunctionDef, bool),
>;

fn source_function_definitions(source: &ArenaProgram) -> SourceFunctionDefinitions<'_> {
    use crate::syntax::arena::ArenaStmtKind;
    let mut definitions = BTreeMap::new();
    let mut collect = |namespace, statements: &mut dyn Iterator<Item = _>| {
        for statement in statements {
            let statement = source.arena.core_stmt_id(statement);
            let (statement, exported) = match source.arena.stmt_kind(statement) {
                ArenaStmtKind::Export(inner) => (source.arena.core_stmt_id(inner), true),
                _ => (statement, false),
            };
            let (kind, definition) = match source.arena.stmt_kind(statement) {
                ArenaStmtKind::PureDef(definition) => (CallableKind::Pure, definition),
                ArenaStmtKind::ProcDef(definition) => (CallableKind::Proc, definition),
                ArenaStmtKind::StreamDef(definition) => (CallableKind::Stream, definition),
                _ => continue,
            };
            let definition = source.arena.function_def(definition);
            // Retain the first match, including test declarations. The
            // caller applies its existing test-declaration guard afterward.
            definitions.entry((namespace, definition.name, kind)).or_insert((definition, exported));
        }
    };
    collect(None, &mut source.statement_ids());
    let mut namespaces = std::collections::BTreeSet::new();
    for module in &source.modules {
        if namespaces.insert(module.name) {
            collect(Some(module.name), &mut source.module_statements(module));
        }
    }
    definitions
}

fn validate_dynamic_module_top_level(
    program: &ArenaProgram,
    display_path: &str,
    span: Span,
) -> Result<(), RuntimeError> {
    for stmt in program.statement_ids() {
        let code = match program.arena.stmt(program.arena.core_stmt_id(stmt)).kind {
            crate::syntax::arena::ArenaStmtKind::SignalHook(_) => {
                Some(DiagnosticCode::CheckSignalHookModule)
            }
            crate::syntax::arena::ArenaStmtKind::Var { .. }
            | crate::syntax::arena::ArenaStmtKind::Command(_) => {
                Some(DiagnosticCode::CheckModuleTopLevel)
            }
            crate::syntax::arena::ArenaStmtKind::Expr(expr)
                if matches!(
                    program.arena.expr(expr).kind,
                    crate::syntax::arena::ArenaExprKind::ValueBlock(_)
                ) =>
            {
                Some(DiagnosticCode::CheckModuleTopLevel)
            }
            _ => None,
        };
        if let Some(code) = code {
            return Err(RuntimeError::new(
                "module-check",
                format!("{display_path}: {code}: invalid dynamic module top-level statement"),
            )
            .with_span(span));
        }
    }
    Ok(())
}

fn lowered_result_ok(value: LoweredValue) -> LoweredValue {
    LoweredValue::ResultOk(Box::new(value))
}

fn lowered_result_err_value(error: RuntimeError) -> LoweredValue {
    LoweredValue::ResultErr(Box::new(Value::Error(Box::new(error))))
}

fn lowered_unit_result(result: Result<(), RuntimeError>) -> LoweredValue {
    match result {
        Ok(()) => lowered_result_ok(LoweredValue::Unit),
        Err(error) => lowered_result_err_value(error),
    }
}

fn lowered_path_arg(
    value: LoweredValue,
    operation: &str,
    span: Span,
) -> Result<PathValue, RuntimeError> {
    match value {
        LoweredValue::Path(path) => Ok(path),
        other => Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected Path, found {}", other.type_name()),
        )
        .with_span(span)),
    }
}

fn lowered_path_from_value(
    value: LoweredValue,
    operation: &str,
    span: Span,
) -> Result<PathValue, RuntimeError> {
    let Some(text) = lowered_str_value(&value) else {
        return Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected Str, found {}", value.type_name()),
        )
        .with_span(span));
    };
    PathValue::from_text(text).map_err(|error| error.with_span(span))
}

fn lowered_str_arg_owned(
    value: Option<LoweredValue>,
    default: &str,
    operation: &str,
    span: Span,
) -> Result<String, RuntimeError> {
    match value {
        Some(LoweredValue::Str(value)) => Ok(value.to_string()),
        Some(LoweredValue::StrView(value)) => Ok(value.as_str().to_string()),
        Some(other) => Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected Str, found {}", other.type_name()),
        )
        .with_span(span)),
        None => Ok(default.to_string()),
    }
}

fn lowered_bool_arg_or(
    value: Option<LoweredValue>,
    default: bool,
    operation: &str,
    span: Span,
) -> Result<bool, RuntimeError> {
    match value {
        Some(LoweredValue::Bool(value)) => Ok(value),
        Some(other) => Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected Bool, found {}", other.type_name()),
        )
        .with_span(span)),
        None => Ok(default),
    }
}

fn lowered_int_arg(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<i64, RuntimeError> {
    match value {
        Some(LoweredValue::Int(value)) => Ok(value),
        Some(other) => Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected Int, found {}", other.type_name()),
        )
        .with_span(span)),
        None => Err(
            RuntimeError::new("arity", format!("{operation} expected an argument")).with_span(span),
        ),
    }
}

fn lowered_optional_int_arg(
    value: Option<&LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<Option<i64>, RuntimeError> {
    match value {
        None | Some(LoweredValue::Null) => Ok(None),
        Some(LoweredValue::Int(value)) => Ok(Some(*value)),
        Some(other) => Err(RuntimeError::new(
            "type-error",
            format!(
                "{operation} expected Int or null, found {}",
                other.type_name()
            ),
        )
        .with_span(span)),
    }
}

fn lowered_durability_arg(
    value: Option<&LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<fs_module::Durability, RuntimeError> {
    let durability = match value {
        None => return Ok(fs_module::Durability::Full),
        Some(LoweredValue::Tag(tag))
            if tag.type_name == crate::symbol::Name::intern(xsh_registry::enums::FS_DURABILITY) =>
        {
            fs_module::Durability::from_variant(&tag.name)
        }
        Some(_) => None,
    };
    durability.ok_or_else(|| {
        RuntimeError::new("type-error", format!("{operation} expected fs.Durability")).with_span(span)
    })
}

fn lowered_range_mode_arg(
    value: Option<&LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<fs_module::RangeMode, RuntimeError> {
    let mode = match value {
        Some(LoweredValue::Tag(tag))
            if tag.type_name == crate::symbol::Name::intern(xsh_registry::enums::FS_RANGE_MODE) =>
        {
            fs_module::RangeMode::from_variant(&tag.name)
        }
        _ => None,
    };
    mode.ok_or_else(|| {
        RuntimeError::new("type-error", format!("{operation} expected fs.RangeMode")).with_span(span)
    })
}

fn lowered_memory_order_arg(
    value: Option<&LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<fs_module::MemoryOrder, RuntimeError> {
    let order = match value {
        Some(LoweredValue::Tag(tag))
            if tag.type_name == crate::symbol::Name::intern(xsh_registry::enums::FS_MEMORY_ORDER) =>
        {
            fs_module::MemoryOrder::from_variant(&tag.name)
        }
        _ => None,
    };
    order.ok_or_else(|| {
        RuntimeError::new("type-error", format!("{operation} expected fs.MemoryOrder")).with_span(span)
    })
}

fn lowered_int_arg_or(
    value: Option<LoweredValue>,
    default: i64,
    operation: &str,
    span: Span,
) -> Result<i64, RuntimeError> {
    match value {
        Some(value) => lowered_int_arg(Some(value), operation, span),
        None => Ok(default),
    }
}

fn lowered_session_user_record(
    record: RecordMap,
    home: PathBuf,
    span: Span,
) -> Result<auth_module::SessionUser, RuntimeError> {
    let uid = lowered_record_u32(&record, "uid", span)?;
    let gid = lowered_record_u32(&record, "gid", span)?;
    Ok(auth_module::SessionUser {
        name: record_str(&record, "name", None, span)?,
        uid,
        gid,
        home,
        shell: record_str(&record, "shell", Some(""), span)?,
    })
}

fn lowered_record_u32(record: &RecordMap, name: &str, span: Span) -> Result<u32, RuntimeError> {
    let value = record_int_field(record, name, "applet-session", span)?;
    if !(0..=u32::MAX as i64).contains(&value) {
        return Err(
            RuntimeError::new("uid-range", format!("{name} is out of range")).with_span(span),
        );
    }
    Ok(value as u32)
}

fn lowered_duration_arg(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<DurationValue, RuntimeError> {
    match value {
        Some(LoweredValue::Duration(value)) => Ok(value),
        Some(value) => Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected Duration, found {}", value.type_name()),
        )
        .with_span(span)),
        None => Err(RuntimeError::new(
            "arity-error",
            format!("{operation} expected Duration argument"),
        )
        .with_span(span)),
    }
}

fn lowered_json_path_arg(
    value: &LoweredValue,
    operation: &str,
    span: Span,
) -> Result<Value, RuntimeError> {
    let path = value.clone().into_value();
    match path {
        Value::List(_) => Ok(path),
        other => Err(RuntimeError::new(
            "type-error",
            format!(
                "{operation} path expected List[Any], found {}",
                other.type_name()
            ),
        )
        .with_span(span)),
    }
}

fn json_encoding(
    values: &NativeArgumentValues, start: usize, lines: bool, operation: &str, span: Span,
) -> Result<super::json::Encoding, RuntimeError> {
    let flag = |slot| lowered_bool_arg_or(values.get(slot).cloned(), false, operation, span);
    let mut options = super::json::Encoding::default();
    let order_slot = if lines {
        options.ensure_ascii = flag(start)?;
        start + 1
    } else {
        options.pretty = flag(start)?;
        options.ensure_ascii = flag(start + 1)?;
        options.spaced = flag(start + 2)?;
        start + 3
    };
    if let Some(names) = values.get(order_slot) {
        for (index, name) in lowered_str_list_arg(Some(names.clone()), operation, span)?.into_iter().enumerate() {
            options.field_order.entry(name).or_insert(index);
        }
    }
    Ok(options)
}

fn lowered_str_list_arg(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<Vec<String>, RuntimeError> {
    let Some(value) = value else {
        return Err(
            RuntimeError::new("type-error", format!("{operation} expected List[Str]"))
                .with_span(span),
        );
    };
    let items = match value {
        LoweredValue::List(items) => items,
        LoweredValue::SharedList(items) => items.iter().cloned().collect(),
        LoweredValue::DenseList(items) => items.to_values(),
        _ => {
            return Err(
                RuntimeError::new("type-error", format!("{operation} expected List[Str]"))
                    .with_span(span),
            );
        }
    };
    let mut strings = Vec::with_capacity(items.len());
    for item in items {
        if let Some(text) = lowered_str_value(&item) {
            strings.push(text.to_string());
        } else {
            return Err(RuntimeError::new(
                "type-error",
                format!(
                    "{operation} expected List[Str], found List containing {}",
                    item.type_name()
                ),
            )
            .with_span(span));
        }
    }
    Ok(strings)
}

fn lowered_argv_list(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<Vec<Vec<u8>>, RuntimeError> {
    let Some(value) = value else {
        return Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected List[Str] or List[Path]"),
        )
        .with_span(span));
    };
    let items = match value {
        LoweredValue::List(items) => items,
        LoweredValue::SharedList(items) => items.iter().cloned().collect(),
        LoweredValue::DenseList(items) => items.to_values(),
        _ => {
            return Err(RuntimeError::new(
                "type-error",
                format!("{operation} expected List[Str] or List[Path]"),
            )
            .with_span(span));
        }
    };
    let mut words = Vec::with_capacity(items.len());
    for item in items {
        match item {
            LoweredValue::Str(text) => words.push(text.as_bytes().to_vec()),
            LoweredValue::StrView(view) => words.push(view.as_str().as_bytes().to_vec()),
            LoweredValue::Path(path) => words.push(path.bytes),
            other => {
                return Err(RuntimeError::new(
                    "type-error",
                    format!(
                        "{operation} expected List[Str] or List[Path], found List containing {}",
                        other.type_name()
                    ),
                )
                .with_span(span));
            }
        }
    }
    Ok(words)
}

fn lowered_optional_str_list(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<Vec<String>, RuntimeError> {
    match value {
        Some(value) => lowered_str_list_arg(Some(value), operation, span),
        None => Ok(Vec::new()),
    }
}

/// An optional list of argv words, each as the bytes a child receives: text
/// as UTF-8 and a Path as its native bytes.
#[cfg(feature = "native-tests")]
fn lowered_optional_argv_words(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<Vec<std::ffi::OsString>, RuntimeError> {
    match value {
        Some(value) => Ok(lowered_argv_list(Some(value), operation, span)?
            .into_iter()
            .map(std::ffi::OsString::from_vec)
            .collect()),
        None => Ok(Vec::new()),
    }
}

fn lowered_path_list(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<Vec<PathValue>, RuntimeError> {
    let Some(value) = value else {
        return Err(
            RuntimeError::new("type-error", format!("{operation} expected List[Path]"))
                .with_span(span),
        );
    };
    let items = match value {
        LoweredValue::List(items) => items,
        LoweredValue::SharedList(items) => items.iter().cloned().collect(),
        LoweredValue::DenseList(items) => items.to_values(),
        _ => {
            return Err(RuntimeError::new(
                "type-error",
                format!("{operation} expected List[Path]"),
            )
            .with_span(span));
        }
    };
    items
        .into_iter()
        .map(|item| lowered_path_arg(item, operation, span))
        .collect()
}

pub(super) fn lowered_int_list_arg(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<Vec<i64>, RuntimeError> {
    let Some(value) = value else {
        return Err(
            RuntimeError::new("type-error", format!("{operation} expected List[Int]"))
                .with_span(span),
        );
    };
    let items = match value {
        LoweredValue::List(items) => items,
        LoweredValue::SharedList(items) => items.iter().cloned().collect(),
        LoweredValue::DenseList(items) => items.to_values(),
        _ => {
            return Err(
                RuntimeError::new("type-error", format!("{operation} expected List[Int]"))
                    .with_span(span),
            );
        }
    };
    let mut ints = Vec::with_capacity(items.len());
    for item in items {
        let LoweredValue::Int(value) = item else {
            return Err(RuntimeError::new(
                "type-error",
                format!(
                    "{operation} expected List[Int], found List containing {}",
                    item.type_name()
                ),
            )
            .with_span(span));
        };
        ints.push(value);
    }
    Ok(ints)
}

fn lowered_bytes_from_ints(value: &LoweredValue, span: Span) -> Result<Result<LoweredValue, RuntimeError>, RuntimeError> {
    let dense;
    let items = match value {
        LoweredValue::List(items) => items.as_slice(),
        LoweredValue::SharedList(items) => items.as_slice(),
        LoweredValue::DenseList(items) => { dense = items.to_values(); dense.as_slice() }
        _ => {
            return Err(RuntimeError::new("type-error", "bytes.from_ints expected List[Int]")
                .with_span(span));
        }
    };
    // Preserve the checked-list conversion's error precedence: a noninteger
    // anywhere in the list is rejected before any byte range is checked.
    if let Some(item) = items.iter().find(|item| !matches!(item, LoweredValue::Int(_))) {
        return Err(RuntimeError::new(
            "type-error",
            format!("bytes.from_ints expected List[Int], found List containing {}", item.type_name()),
        )
        .with_span(span));
    }
    let ints = items.iter().map(|item| {
        let LoweredValue::Int(value) = item else { unreachable!("validated integer list") };
        *value
    });
    Ok(bytes_module::from_ints(ints, span).map(|bytes| LoweredValue::Bytes(bytes.into())))
}

fn lowered_bytes_list<'a>(value: &'a LoweredValue, name: &str, span: Span) -> Result<Vec<&'a [u8]>, RuntimeError> {
    let items = match value {
        LoweredValue::List(items) => items.as_slice(),
        LoweredValue::SharedList(items) => items.as_slice(),
        _ => {
            return Err(RuntimeError::new("type-error", format!("{name} expected List[Bytes]")).with_span(span));
        }
    };
    let mut chunks = Vec::with_capacity(items.len());
    for item in items {
        if let Some(bytes) = lowered_bytes_value(item) {
            chunks.push(bytes);
        } else {
            return Err(RuntimeError::new(
                "type-error",
                format!(
                    "{name} expected List[Bytes], found List containing {}",
                    item.type_name()
                ),
            )
            .with_span(span));
        }
    }
    Ok(chunks)
}

/// What a call that only turns numbers, text and bytes into each other gives:
/// a value, or the language `Result` of one that can refuse its input.
enum Converted {
    Value(LoweredValue),
    Result(Result<LoweredValue, RuntimeError>),
}

impl Converted {
    pub(super) fn into_value(self) -> LoweredValue {
        match self {
            Self::Value(value) => value,
            Self::Result(Ok(value)) => lowered_result_ok(value),
            Self::Result(Err(error)) => lowered_result_err_value(error),
        }
    }
}

const MAX_CONVERSION_ARGUMENTS: usize = 4;

pub(super) fn is_bytes_with_op(op: RuntimeOp) -> bool {
    matches!(op, RuntimeOp::BytesWithLe | RuntimeOp::BytesWithBe | RuntimeOp::BytesWithBytes)
}

fn lowered_bytes_with_int(
    receiver: &mut Option<LoweredValue>,
    value: i64,
    width: i64,
    offset: i64,
    little_endian: bool,
    operation: &str,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let Some(data) = receiver.take() else {
        return Err(RuntimeError::new("arity", format!("{operation} expected Bytes")).with_span(span));
    };
    let result = match data {
        LoweredValue::Bytes(bytes) => {
            let patched = if little_endian {
                bytes_module::with_int_le_arc(bytes, value, width, offset)
            } else {
                bytes_module::with_int_be_arc(bytes, value, width, offset)
            };
            match patched {
                Ok(bytes) => LoweredValue::Bytes(bytes),
                Err(bytes) => {
                    *receiver = Some(LoweredValue::Bytes(bytes));
                    LoweredValue::Null
                }
            }
        }
        LoweredValue::BytesView(view) => {
            let owned = view.as_slice().into();
            let patched = if little_endian {
                bytes_module::with_int_le_arc(owned, value, width, offset)
            } else {
                bytes_module::with_int_be_arc(owned, value, width, offset)
            };
            match patched {
                Ok(bytes) => LoweredValue::Bytes(bytes),
                Err(_) => {
                    *receiver = Some(LoweredValue::BytesView(view));
                    LoweredValue::Null
                }
            }
        }
        other => {
            let error = RuntimeError::new(
                "type-error",
                format!("{operation} expected Bytes, found {}", other.type_name()),
            )
            .with_span(span);
            *receiver = Some(other);
            return Err(error);
        }
    };
    Ok(result)
}

fn lowered_bytes_with_patch(
    receiver: &mut Option<LoweredValue>,
    offset: i64,
    patch: &[u8],
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let Some(data) = receiver.take() else {
        return Err(RuntimeError::new("arity", "bytes.with_bytes expected Bytes").with_span(span));
    };
    let result = match data {
        LoweredValue::Bytes(bytes) => match bytes_module::with_bytes_arc(bytes, offset, patch) {
            Ok(bytes) => LoweredValue::Bytes(bytes),
            Err(bytes) => {
                *receiver = Some(LoweredValue::Bytes(bytes));
                LoweredValue::Null
            }
        },
        LoweredValue::BytesView(view) => {
            let owned = view.as_slice().into();
            match bytes_module::with_bytes_arc(owned, offset, patch) {
                Ok(bytes) => LoweredValue::Bytes(bytes),
                Err(_) => {
                    *receiver = Some(LoweredValue::BytesView(view));
                    LoweredValue::Null
                }
            }
        }
        other => {
            let error = RuntimeError::new(
                "type-error",
                format!("bytes.with_bytes expected Bytes, found {}", other.type_name()),
            )
            .with_span(span);
            *receiver = Some(other);
            return Err(error);
        }
    };
    Ok(result)
}

/// Runs one of the calls `converts_values` names on borrowed arguments.
fn convert_values(op: RuntimeOp, values: &mut [Option<LoweredValue>], span: Span) -> Result<Converted, RuntimeError> {
    let int = |index: usize, operation: &str| match values.get(index) {
        Some(Some(LoweredValue::Int(value))) => Ok(*value),
        other => lowered_int_arg(other.cloned().flatten(), operation, span),
    };
    let text = |index: usize, operation: &str| match values.get(index) {
        Some(Some(value)) => lowered_str_value(value).ok_or_else(|| {
            RuntimeError::new("type-error", format!("{operation} expected Str, found {}", value.type_name())).with_span(span)
        }),
        _ => Ok(""),
    };
    let data = |operation: &str| {
        let value = values.first().and_then(Option::as_ref).expect("checked value length");
        lowered_bytes_arg(value, operation, span)
    };
    let float = |value: f64| LoweredValue::Float(crate::runtime::value::FloatValue::new(value));
    Ok(match (op, values.len()) {
        (RuntimeOp::ErrorFailure, 1) => Converted::Value(lowered_runtime_value(
            error_constructor("validation", text(0, "error.failure")?.to_owned()),
            span,
        )?),
        (RuntimeOp::BytesFromText, 1) => Converted::Value(LoweredValue::Bytes(bytes_module::from_text(text(0, "bytes.from_text")?).into())),
        (RuntimeOp::BytesConcat, 1) => {
            let chunks = lowered_bytes_list(values[0].as_ref().expect("checked value length"), "bytes.concat", span)?;
            Converted::Value(LoweredValue::Bytes(bytes_module::concat(&chunks).into()))
        }
        (RuntimeOp::BytesFromInts, 1) => {
            Converted::Result(lowered_bytes_from_ints(values[0].as_ref().expect("checked value length"), span)?)
        }
        (RuntimeOp::BytesPackLe, 2) => Converted::Result(
            bytes_module::pack_int_le(int(0, "bytes.pack_le")?, int(1, "bytes.pack_le")?, span)
                .map(|bytes| LoweredValue::Bytes(bytes.into())),
        ),
        (RuntimeOp::BytesPackBe, 2) => Converted::Result(
            bytes_module::pack_int_be(int(0, "bytes.pack_be")?, int(1, "bytes.pack_be")?, span)
                .map(|bytes| LoweredValue::Bytes(bytes.into())),
        ),
        (RuntimeOp::BytesUnpackLe, 2 | 3) => {
            let offset = if values.len() == 3 { int(2, "bytes.unpack_le")? } else { 0 };
            Converted::Result(
                bytes_module::unpack_int_le(data("bytes.unpack_le")?, offset, int(1, "bytes.unpack_le")?, span).map(LoweredValue::Int),
            )
        }
        (RuntimeOp::BytesUnpackBe, 2 | 3) => {
            let offset = if values.len() == 3 { int(2, "bytes.unpack_be")? } else { 0 };
            Converted::Result(
                bytes_module::unpack_int_be(data("bytes.unpack_be")?, offset, int(1, "bytes.unpack_be")?, span).map(LoweredValue::Int),
            )
        }
        (RuntimeOp::BytesReadLe, 2 | 3) => {
            let offset = if values.len() == 3 { int(2, "bytes.read_le")? } else { 0 };
            Converted::Value(match bytes_module::read_int_le(data("bytes.read_le")?, offset, int(1, "bytes.read_le")?) {
                Some(value) => LoweredValue::Int(value),
                None => LoweredValue::Null,
            })
        }
        (RuntimeOp::BytesReadBe, 2 | 3) => {
            let offset = if values.len() == 3 { int(2, "bytes.read_be")? } else { 0 };
            Converted::Value(match bytes_module::read_int_be(data("bytes.read_be")?, offset, int(1, "bytes.read_be")?) {
                Some(value) => LoweredValue::Int(value),
                None => LoweredValue::Null,
            })
        }
        (RuntimeOp::BytesWithLe, 3 | 4) => {
            let offset = if values.len() == 4 { int(3, "bytes.with_le")? } else { 0 };
            let value = int(1, "bytes.with_le")?;
            let width = int(2, "bytes.with_le")?;
            Converted::Value(lowered_bytes_with_int(
                &mut values[0], value, width, offset, true, "bytes.with_le", span,
            )?)
        }
        (RuntimeOp::BytesWithBe, 3 | 4) => {
            let offset = if values.len() == 4 { int(3, "bytes.with_be")? } else { 0 };
            let value = int(1, "bytes.with_be")?;
            let width = int(2, "bytes.with_be")?;
            Converted::Value(lowered_bytes_with_int(
                &mut values[0], value, width, offset, false, "bytes.with_be", span,
            )?)
        }
        (RuntimeOp::BytesWithBytes, 3) => {
            let offset = int(1, "bytes.with_bytes")?;
            let (first, rest) = values.split_at_mut(1);
            let patch = match rest.get(1).and_then(Option::as_ref) {
                Some(value) => lowered_bytes_arg(value, "bytes.with_bytes", span)?,
                None => {
                    return Err(RuntimeError::new("type-error", "bytes.with_bytes expected Bytes").with_span(span));
                }
            };
            Converted::Value(lowered_bytes_with_patch(&mut first[0], offset, patch, span)?)
        }
        (RuntimeOp::BytesPackSigned, 3) => Converted::Result(
            bytes_module::pack_signed(
                int(0, "bytes.pack_signed")?, int(1, "bytes.pack_signed")?, text(2, "bytes.pack_signed")?, span,
            ).map(|bytes| LoweredValue::Bytes(bytes.into())),
        ),
        (RuntimeOp::BytesUnpackSigned, 4) => Converted::Result(
            bytes_module::unpack_signed(
                data("bytes.unpack_signed")?, int(1, "bytes.unpack_signed")?, int(2, "bytes.unpack_signed")?,
                text(3, "bytes.unpack_signed")?, span,
            ).map(LoweredValue::Int),
        ),
        (RuntimeOp::BytesReadSigned, 4) => Converted::Value(
            match bytes_module::read_signed(
                data("bytes.read_signed")?, int(1, "bytes.read_signed")?, int(2, "bytes.read_signed")?,
                text(3, "bytes.read_signed")?,
            ) {
                Some(value) => LoweredValue::Int(value),
                None => LoweredValue::Null,
            },
        ),
        (RuntimeOp::BytesPackFloat, 3) => {
            let Some(LoweredValue::Float(value)) = &values[0] else {
                return Err(RuntimeError::new("type-error", "bytes.pack_float expected Float").with_span(span));
            };
            Converted::Result(
                bytes_module::pack_float(value.0, text(1, "bytes.pack_float")?, text(2, "bytes.pack_float")?, span)
                    .map(|bytes| LoweredValue::Bytes(bytes.into())),
            )
        }
        (RuntimeOp::BytesMixSigned, 4) => {
            let Some(LoweredValue::Float(gain)) = &values[1] else {
                return Err(RuntimeError::new("type-error", "bytes.mix_signed expected Float").with_span(span));
            };
            let blocks = lowered_bytes_list(values[0].as_ref().expect("checked value length"), "bytes.mix_signed", span)?;
            Converted::Result(
                bytes_module::mix_signed(
                    &blocks, gain.0, int(2, "bytes.mix_signed")?, text(3, "bytes.mix_signed")?, span,
                ).map(|bytes| LoweredValue::Bytes(bytes.into())),
            )
        }
        (RuntimeOp::BytesUnpackFloat, 4) => Converted::Result(
            bytes_module::unpack_float(
                data("bytes.unpack_float")?, int(1, "bytes.unpack_float")?, text(2, "bytes.unpack_float")?,
                text(3, "bytes.unpack_float")?, span,
            ).map(float),
        ),
        _ => return Err(RuntimeError::new("unsupported-call", "unsupported lowered module call").with_span(span)),
    })
}

fn lowered_record_arg(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<RecordMap, RuntimeError> {
    match value {
        Some(LoweredValue::FsEntry(entry)) => {
            entry.to_record_map().map_err(|error| error.with_span(span))
        }
        Some(LoweredValue::Record(fields) | LoweredValue::Module(fields)) => {
            Ok(RecordMap::from_name_values(
                take_shared(fields)
                    .into_iter()
                    .map(|(key, value)| (Name::intern(key.as_ref()), value.into_value()))
                    .collect(),
            ))
        }
        Some(LoweredValue::RecordVec(fields)) => RecordMap::try_from_name_values(
            fields
                .iter()
                .map(|(key, value)| (*key, value.clone().into_value()))
                .collect(),
        ).map_err(|name| RuntimeError::new(
            "indexed-ir",
            format!("record field symbol {} outlived the program that named it", name.symbol().raw()),
        ).with_span(span)),
        Some(LoweredValue::Stats {
            blanks,
            code,
            comments,
        }) => Ok(super::lowered_inline_stats_to_record_map(
            blanks, code, comments,
        )),
        Some(LoweredValue::StatsBlob(stats)) => Ok(stats.to_record_map()),
        Some(other) => Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected Record, found {}", other.type_name()),
        )
        .with_span(span)),
        None => Err(
            RuntimeError::new("arity", format!("{operation} expected an argument")).with_span(span),
        ),
    }
}

#[cfg(feature = "native-tests")]
fn lowered_optional_env_record(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<BTreeMap<String, Vec<u8>>, RuntimeError> {
    let Some(value) = value else {
        return Ok(BTreeMap::new());
    };
    let fields = match value {
        LoweredValue::Record(fields) | LoweredValue::Module(fields) => fields,
        LoweredValue::RecordVec(fields) => Arc::new(
            fields
                .iter()
                .map(|(name, value)| (Arc::<str>::from(name.as_str().as_str()), value.clone()))
                .collect::<BTreeMap<_, _>>(),
        ),
        other => {
            return Err(RuntimeError::new(
                "type-error",
                format!("{operation} expected Record, found {}", other.type_name()),
            )
            .with_span(span));
        }
    };

    let mut env = BTreeMap::new();
    for (key, value) in fields.iter() {
        // Text as UTF-8, a Path as its native bytes, and a list of paths as
        // a search path; nothing else is an environment value here.
        let bytes = match value {
            LoweredValue::Path(path) => path.bytes.clone(),
            LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_) => {
                value_to_env_bytes(value.clone().into_value(), span)?
            }
            value => match lowered_str_value(value) {
                Some(text) => text.as_bytes().to_vec(),
                None => {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!(
                            "{operation} env field `{key}` expected Str or Path, found {}",
                            value.type_name()
                        ),
                    )
                    .with_span(span));
                }
            },
        };
        env.insert(key.to_string(), bytes);
    }
    Ok(env)
}

fn lowered_bytes_arg_or_empty(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<Vec<u8>, RuntimeError> {
    match value {
        Some(LoweredValue::Bytes(bytes)) => Ok(bytes.to_vec()),
        Some(LoweredValue::BytesView(bytes)) => Ok(bytes.as_slice().to_vec()),
        Some(other) => Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected Bytes, found {}", other.type_name()),
        )
        .with_span(span)),
        None => Ok(Vec::new()),
    }
}

fn lowered_command_target_bytes(value: LoweredValue, span: Span) -> Result<Vec<u8>, RuntimeError> {
    let target = match value {
        LoweredValue::Str(value) => value.as_bytes().to_vec(),
        LoweredValue::StrView(value) => value.as_str().as_bytes().to_vec(),
        LoweredValue::Path(value) => value.bytes,
        other => {
            return Err(RuntimeError::new(
                "type-error",
                format!("expected Str or Path, found {}", other.type_name()),
            )
            .with_span(span));
        }
    };
    if target.contains(&0) {
        return Err(
            RuntimeError::new("nul-target", "run target cannot contain NUL").with_span(span),
        );
    }
    Ok(target)
}

fn lowered_path_like_arg(
    value: LoweredValue,
    operation: &str,
    span: Span,
) -> Result<PathValue, RuntimeError> {
    match value {
        LoweredValue::Path(path) => Ok(path),
        LoweredValue::Str(text) => {
            PathValue::from_text(text).map_err(|error| error.with_span(span))
        }
        LoweredValue::StrView(text) => {
            PathValue::from_text(text.as_str()).map_err(|error| error.with_span(span))
        }
        other => Err(RuntimeError::new(
            "type-error",
            format!(
                "{operation} expected Path or Str, found {}",
                other.type_name()
            ),
        )
        .with_span(span)),
    }
}

/// The bytes one environment value hands to a child: a Path's native bytes,
/// and for every other value its display text, which is what an argv word
/// carries. Converting a Path through its display text would replace every
/// byte sequence that is not UTF-8. A list is a search path: its entries
/// must be paths, joined by the separator.
fn lowered_env_value_bytes(value: &LoweredValue, span: Span) -> Result<Vec<u8>, RuntimeError> {
    if let LoweredValue::Path(path) = value {
        return Ok(path.bytes.clone());
    }
    if matches!(value, LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_)) {
        return value_to_env_bytes(value.clone().into_value(), span);
    }
    let mut text = String::new();
    push_lowered_display(&mut text, value, span)?;
    Ok(text.into_bytes())
}

fn lowered_command_env_arg(
    value: LoweredValue,
    operation: &str,
    span: Span,
) -> Result<BTreeMap<String, Vec<u8>>, RuntimeError> {
    let mut env = BTreeMap::new();
    match value {
        LoweredValue::Record(fields) => {
            for (name, value) in fields.iter() {
                env.insert(name.to_string(), lowered_env_value_bytes(value, span)?);
            }
        }
        LoweredValue::RecordVec(fields) => {
            for (name, value) in fields.iter() {
                env.insert(name.to_string(), lowered_env_value_bytes(value, span)?);
            }
        }
        LoweredValue::Map(fields) => {
            for (key, value) in fields.iter() {
                let MapKey::Str(name) = key else {
                    return Err(RuntimeError::new("type-error", format!("{operation} env expected string keys")).with_span(span));
                };
                let bytes = lowered_bytes_value(value).ok_or_else(|| RuntimeError::new("type-error", format!("{operation} env expected byte values")).with_span(span))?;
                env.insert(name.to_string(), bytes.to_vec());
            }
        }
        _ => {
            return Err(
                RuntimeError::new("type-error", format!("{operation} expected Record or Map[Str, Bytes]"))
                    .with_span(span),
            );
        }
    }
    Ok(env)
}

fn lowered_command_arg(
    value: LoweredValue,
    operation: &str,
    span: Span,
) -> Result<CommandPlan, RuntimeError> {
    match value {
        LoweredValue::Command(plan) => Ok(*plan),
        other => Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected Command, found {}", other.type_name()),
        )
        .with_span(span)),
    }
}

fn lowered_command_redirections(
    stdin: Option<LoweredValue>,
    stdout: Option<LoweredValue>,
    stderr: Option<LoweredValue>,
    stdout_append: bool,
    stderr_append: bool,
    operation: &str,
    span: Span,
) -> Result<Vec<CommandRedirection>, RuntimeError> {
    let mut redirections = Vec::new();

    if let Some(value) = stdin {
        match value {
            LoweredValue::Bytes(bytes) => redirections.push(CommandRedirection::Input { bytes: bytes.to_arc() }),
            // A child owns its stdin bytes after the evaluator frame ends.
            LoweredValue::BytesView(view) => redirections.push(CommandRedirection::Input {
                bytes: Arc::from(view.as_slice()),
            }),
            value => redirections.push(CommandRedirection::File {
                stream: CommandRedirectionStream::Stdin,
                mode: CommandRedirectionMode::Read,
                path: lowered_path_like_arg(value, operation, span)?,
            }),
        }
    }

    if let Some(value) = stdout {
        redirections.push(CommandRedirection::File {
            stream: CommandRedirectionStream::Stdout,
            mode: if stdout_append {
                CommandRedirectionMode::Append
            } else {
                CommandRedirectionMode::Write
            },
            path: lowered_path_like_arg(value, operation, span)?,
        });
    }

    if let Some(value) = stderr {
        redirections.push(CommandRedirection::File {
            stream: CommandRedirectionStream::Stderr,
            mode: if stderr_append {
                CommandRedirectionMode::Append
            } else {
                CommandRedirectionMode::Write
            },
            path: lowered_path_like_arg(value, operation, span)?,
        });
    }

    Ok(redirections)
}

fn lowered_accepted_exit_codes(
    value: LoweredValue,
    span: Span,
) -> Result<crate::runtime::process::AcceptedExitCodes, RuntimeError> {
    let dense;
    let items = match &value {
        LoweredValue::List(items) => items.as_slice(),
        LoweredValue::SharedList(items) => items.as_slice(),
        LoweredValue::DenseList(items) => { dense = items.to_values(); dense.as_slice() }
        _ => {
            return Err(
                RuntimeError::new("accept-policy", "accept must be a nonempty List[Int]")
                    .with_span(span),
            );
        }
    };
    let codes = items
        .iter()
        .map(|item| match item {
            LoweredValue::Int(code) => Ok(*code),
            _ => {
                Err(RuntimeError::new("accept-policy", "accept items must be Int").with_span(span))
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    crate::runtime::process::AcceptedExitCodes::new(&codes)
        .map_err(|error| RuntimeError::new(error.kind, error.message).with_span(span))
}

fn empty_command_plan() -> CommandPlan {
    CommandPlan {
        target: Vec::new(),
        argv0: Vec::new(),
        argv: Vec::new(),
        cwd: None,
        env: BTreeMap::new(),
        env_clear: false,
        redirections: Vec::new(),
        timeout: None,
        cpu_max: None,
        accepted_exit_codes: None,
        detach: false,
        new_session: false,
        ignore_hup: false,
        same_group: false,
        rooted_executable: None,
        cgroup: None, credentials: None, confinement: None,
    }
}

fn lowered_command_plan_value(
    target: LoweredValue,
    argv: LoweredValue,
    cwd: Option<LoweredValue>,
    env: Option<LoweredValue>,
    stdin: Option<LoweredValue>,
    stdout: Option<LoweredValue>,
    stderr: Option<LoweredValue>,
    stdout_append: Option<LoweredValue>,
    stderr_append: Option<LoweredValue>,
    timeout: Option<LoweredValue>,
    detach: Option<LoweredValue>,
    new_session: Option<LoweredValue>,
    ignore_hup: Option<LoweredValue>,
    cpu_max: Option<LoweredValue>,
    accept: Option<LoweredValue>,
    same_group: Option<LoweredValue>,
    env_clear: Option<LoweredValue>,
    span: Span,
) -> Result<Box<CommandPlan>, RuntimeError> {
    let target = lowered_command_target_bytes(target, span)?;
    let mut argv_words = lowered_argv_list(Some(argv), "process.command_argv", span)?.into_iter();
    let Some(argv0) = argv_words.next() else {
        return Err(RuntimeError::new(
            "argv-empty",
            "argv must include argv[0], the child program name",
        )
        .with_span(span));
    };
    let argv: Vec<Vec<u8>> = argv_words.collect();
    if argv0.contains(&0) || argv.iter().any(|word| word.contains(&0)) {
        return Err(
            RuntimeError::new("nul-argv", "argv items cannot contain NUL bytes").with_span(span),
        );
    }
    let cwd = cwd
        .map(|value| lowered_path_like_arg(value, "process.command_argv", span))
        .transpose()?;
    let env = env
        .map(|value| lowered_command_env_arg(value, "process.command_argv", span))
        .transpose()?
        .unwrap_or_default();
    let stdout_append = lowered_bool_arg_or(stdout_append, false, "process.command_argv", span)?;
    let stderr_append = lowered_bool_arg_or(stderr_append, false, "process.command_argv", span)?;
    let redirections = lowered_command_redirections(
        stdin,
        stdout,
        stderr,
        stdout_append,
        stderr_append,
        "process.command_argv",
        span,
    )?;
    let timeout = timeout
        .map(|value| lowered_duration_arg(Some(value), "process.command_argv", span))
        .transpose()?;
    let detach = lowered_bool_arg_or(detach, false, "process.command_argv", span)?;
    let new_session = lowered_bool_arg_or(new_session, false, "process.command_argv", span)?;
    let ignore_hup = lowered_bool_arg_or(ignore_hup, false, "process.command_argv", span)?;
    let same_group = lowered_bool_arg_or(same_group, false, "process.command_argv", span)?;
    let cpu_max = match cpu_max {
        Some(value) => {
            let value = lowered_int_arg(Some(value), "process.command_argv", span)?;
            if value <= 0 {
                return Err(
                    RuntimeError::new("cpu-max", "cpu_max must be positive").with_span(span)
                );
            }
            Some(value)
        }
        None => None,
    };

    let mut plan = empty_command_plan();
    plan.target = target;
    plan.argv0 = argv0;
    plan.argv = argv;
    plan.cwd = cwd;
    plan.env = env;
    plan.redirections = redirections;
    plan.timeout = timeout;
    plan.cpu_max = cpu_max;
    plan.accepted_exit_codes = accept
        .map(|value| lowered_accepted_exit_codes(value, span))
        .transpose()?;
    plan.detach = detach;
    plan.new_session = new_session;
    plan.ignore_hup = ignore_hup;
    plan.same_group = same_group;
    plan.env_clear = lowered_bool_arg_or(env_clear, false, "process.command_argv", span)?;
    Ok(Box::new(plan))
}

impl Evaluator {
    fn eval_lowered_fs_root_command(
        &mut self,
        values: NativeArgumentValues,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let option = |index: usize| values.get(index).cloned();
        let path = values[1].clone();
        let plan = lowered_command_plan_value(
            path.clone(),
            values[2].clone(),
            option(3),
            option(4),
            option(5),
            option(6),
            option(7),
            option(8),
            option(9),
            option(10),
            option(11),
            option(12),
            option(13),
            option(14),
            option(15),
            option(16),
            None,
            span,
        );
        let mut plan = match plan {
            Ok(plan) => plan,
            Err(error) => return Ok(lowered_result_err_value(error)),
        };
        let rel = pathbuf_from_path_value(&lowered_path_arg(path, "FsRoot.command", span)?);
        match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &values[0], span)
            .and_then(|root| fs_module::rooted_command_executable(root, &rel, span))
        {
            Ok(executable) => {
                plan.argv0 = plan.target.clone();
                plan.rooted_executable = Some(executable);
                Ok(lowered_result_ok(LoweredValue::Command(plan)))
            }
            Err(error) => Ok(lowered_result_err_value(error)),
        }
    }
}

fn lowered_runtime_value(value: Value, span: Span) -> Result<LoweredValue, RuntimeError> {
    lowered_value_from_runtime_any(&value).ok_or_else(|| {
        RuntimeError::new("type-error", "unsupported lowered module value").with_span(span)
    })
}

fn lowered_runtime_result(
    result: Result<Value, RuntimeError>,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    lowered_runtime_value(
        match result {
            // Module functions (e.g. linux real-mode) may already return a
            // wrapped Result value — don't double-wrap.
            Ok(value @ Value::Result(_)) => value,
            Ok(value) => Value::ok(value),
            Err(error) => Value::err(Value::Error(Box::new(error))),
        },
        span,
    )
}

fn lowered_module_result_value(
    result: Result<Value, RuntimeError>,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    lowered_runtime_value(
        match result {
            Ok(value) => value,
            Err(error) => Value::err(Value::Error(Box::new(error))),
        },
        span,
    )
}

fn unix_require_arg(
    value: Option<LoweredValue>,
    operation: &str,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    value.ok_or_else(|| {
        RuntimeError::new("arity", format!("{operation} expected an argument")).with_span(span)
    })
}

fn pid1_event_record(event: unix_module::Pid1Event) -> Value {
    let kind = match event.kind {
        unix_module::Pid1EventKind::Ready => "ready",
        unix_module::Pid1EventKind::Signal => "signal",
        unix_module::Pid1EventKind::Children => "children",
        unix_module::Pid1EventKind::Poll => "poll",
        unix_module::Pid1EventKind::Timeout => "timeout",
    };
    Value::Record(RecordMap::from([
        (Arc::from("kind"), Value::Str(kind.into())),
        (Arc::from("signal"), Value::Str(event.signal.into())),
        (
            Arc::from("children"),
            Value::List(
                event
                    .children
                    .into_iter()
                    .map(|child| {
                        Value::Record(RecordMap::from([
                            (Arc::from("pid"), Value::Int(child.pid)),
                            (Arc::from("status"), Value::Status(child.status)),
                        ]))
                    })
                    .collect(),
            ),
        ),
        (Arc::from("ready"), Value::List(event.ready.into_iter().map(Value::Int).collect())),
    ]))
}

fn pid1_shutdown_record(shutdown: unix_module::Pid1Shutdown) -> Value {
    Value::Record(RecordMap::from([
        (Arc::from("term_sent"), Value::Int(shutdown.term_sent)),
        (Arc::from("kill_sent"), Value::Int(shutdown.kill_sent)),
        (
            Arc::from("reaped"),
            Value::List(
                shutdown
                    .reaped
                    .into_iter()
                    .map(|child| {
                        Value::Record(RecordMap::from([
                            (Arc::from("pid"), Value::Int(child.pid)),
                            (Arc::from("status"), Value::Status(child.status)),
                        ]))
                    })
                    .collect(),
            ),
        ),
        (
            Arc::from("remaining"),
            Value::List(shutdown.remaining.into_iter().map(Value::Int).collect()),
        ),
    ]))
}

fn spawned_child_record(child: unix_module::SpawnedChild) -> Value {
    Value::ok(Value::Record(RecordMap::from([
        (Arc::from("pid"), Value::Int(child.pid)),
        (Arc::from("command"), Value::Str(child.command.into())),
        (
            Arc::from("argv"),
            Value::List(
                child
                    .argv
                    .into_iter()
                    .map(|arg| Value::Str(arg.into()))
                    .collect(),
            ),
        ),
        (Arc::from("detach"), Value::Bool(child.detach)),
        (Arc::from("new_session"), Value::Bool(child.new_session)),
        (Arc::from("ignore_hup"), Value::Bool(child.ignore_hup)),
        (Arc::from("notify_fd"), Value::Int(child.notify_fd)),
    ])))
}

fn unix_fake_tty_attrs() -> Value {
    Value::Record(RecordMap::from([
        (Arc::from("iflag"), Value::Int(0)),
        (Arc::from("oflag"), Value::Int(0)),
        (Arc::from("cflag"), Value::Int(0)),
        (Arc::from("lflag"), Value::Int(0)),
        (Arc::from("line"), Value::Int(0)),
        (Arc::from("ispeed"), Value::Int(0)),
        (Arc::from("ospeed"), Value::Int(0)),
        (Arc::from("echo"), Value::Bool(false)),
        (Arc::from("raw"), Value::Bool(true)),
        (Arc::from("crnl"), Value::Bool(false)),
        (Arc::from("control_chars"), Value::List(Vec::new())),
    ]))
}

fn validate_mknod_args(kind: &str, major: i64, minor: i64, span: Span) -> Result<(), RuntimeError> {
    if !matches!(kind, "block" | "char" | "fifo") {
        return Err(
            RuntimeError::new("linux-mknod", "kind must be `block`, `char`, or `fifo`")
                .with_span(span),
        );
    }
    if !(0..=u32::MAX as i64).contains(&major) || !(0..=u32::MAX as i64).contains(&minor) {
        return Err(RuntimeError::new(
            "linux-mknod",
            "major and minor must be between 0 and 4294967295",
        )
        .with_span(span));
    }
    Ok(())
}

fn validate_linux_sysctl_key(key: &str, span: Span) -> Result<(), RuntimeError> {
    if key.is_empty()
        || key.contains('\0')
        || key.contains("..")
        || key
            .split('.')
            .any(|part| part.is_empty() || part.contains('/'))
    {
        Err(RuntimeError::new("linux-sysctl", "invalid sysctl key").with_span(span))
    } else {
        Ok(())
    }
}

fn validate_linux_file_attrs_flags(flags: i64, span: Span) -> Result<(), RuntimeError> {
    if (0..=u32::MAX as i64).contains(&flags) {
        Ok(())
    } else {
        Err(
            RuntimeError::new("linux-file-attrs", "flags must be between 0 and 4294967295")
                .with_span(span),
        )
    }
}

fn validate_linux_file_version(version: i64, span: Span) -> Result<(), RuntimeError> {
    if (0..=u32::MAX as i64).contains(&version) {
        Ok(())
    } else {
        Err(RuntimeError::new(
            "linux-file-version",
            "version must be between 0 and 4294967295",
        )
        .with_span(span))
    }
}

fn linux_file_attrs_record(flags: i64) -> Value {
    const FS_SECRM_FL: i64 = 0x0000_0001;
    const FS_UNRM_FL: i64 = 0x0000_0002;
    const FS_COMPR_FL: i64 = 0x0000_0004;
    const FS_SYNC_FL: i64 = 0x0000_0008;
    const FS_IMMUTABLE_FL: i64 = 0x0000_0010;
    const FS_APPEND_FL: i64 = 0x0000_0020;
    const FS_NODUMP_FL: i64 = 0x0000_0040;
    const FS_NOATIME_FL: i64 = 0x0000_0080;
    const FS_INDEX_FL: i64 = 0x0000_1000;
    const FS_JOURNAL_DATA_FL: i64 = 0x0000_4000;
    const FS_NOTAIL_FL: i64 = 0x0000_8000;
    const FS_DIRSYNC_FL: i64 = 0x0001_0000;
    const FS_TOPDIR_FL: i64 = 0x0002_0000;

    Value::Record(RecordMap::from([
        (Arc::from("flags"), Value::Int(flags)),
        (
            Arc::from("indexed_directory"),
            Value::Bool(flags & FS_INDEX_FL != 0),
        ),
        (
            Arc::from("secure_deletion"),
            Value::Bool(flags & FS_SECRM_FL != 0),
        ),
        (Arc::from("undelete"), Value::Bool(flags & FS_UNRM_FL != 0)),
        (Arc::from("sync"), Value::Bool(flags & FS_SYNC_FL != 0)),
        (
            Arc::from("dirsync"),
            Value::Bool(flags & FS_DIRSYNC_FL != 0),
        ),
        (
            Arc::from("immutable"),
            Value::Bool(flags & FS_IMMUTABLE_FL != 0),
        ),
        (
            Arc::from("append_only"),
            Value::Bool(flags & FS_APPEND_FL != 0),
        ),
        (Arc::from("no_dump"), Value::Bool(flags & FS_NODUMP_FL != 0)),
        (
            Arc::from("no_atime"),
            Value::Bool(flags & FS_NOATIME_FL != 0),
        ),
        (
            Arc::from("compression_requested"),
            Value::Bool(flags & FS_COMPR_FL != 0),
        ),
        (
            Arc::from("journaled_data"),
            Value::Bool(flags & FS_JOURNAL_DATA_FL != 0),
        ),
        (
            Arc::from("no_tailmerging"),
            Value::Bool(flags & FS_NOTAIL_FL != 0),
        ),
        (
            Arc::from("top_of_directory_hierarchies"),
            Value::Bool(flags & FS_TOPDIR_FL != 0),
        ),
    ]))
}

fn linux_dry_run_partition_table() -> Value {
    Value::Record(RecordMap::from([
        (Arc::from("label"), Value::Str("gpt".into())),
        (
            Arc::from("id"),
            Value::Str("00000000-0000-0000-0000-000000000003".into()),
        ),
        (Arc::from("sector_size"), Value::Int(512)),
        (
            Arc::from("partitions"),
            Value::List(vec![Value::Record(RecordMap::from([
                (Arc::from("index"), Value::Int(1)),
                (Arc::from("start"), Value::Int(2048)),
                (Arc::from("end"), Value::Int(4095)),
                (Arc::from("size"), Value::Int(2048)),
                (Arc::from("type"), Value::Str("linux".into())),
                (
                    Arc::from("uuid"),
                    Value::Str("00000000-0000-0000-0000-000000000004".into()),
                ),
                (Arc::from("name"), Value::Str("root".into())),
            ]))]),
        ),
    ]))
}

fn linux_dry_run_uevent() -> Value {
    Value::Record(RecordMap::from([
        (Arc::from("action"), Value::Str("add".into())),
        (Arc::from("subsystem"), Value::Str("block".into())),
        (Arc::from("devname"), Value::Str("sda".into())),
        (
            Arc::from("devpath"),
            Value::Str("/devices/virtual/block/sda".into()),
        ),
        (
            Arc::from("env"),
            Value::List(vec![
                Value::Record(RecordMap::from([
                    (Arc::from("name"), Value::Str("ACTION".into())),
                    (Arc::from("value"), Value::Str("add".into())),
                ])),
                Value::Record(RecordMap::from([
                    (Arc::from("name"), Value::Str("SUBSYSTEM".into())),
                    (Arc::from("value"), Value::Str("block".into())),
                ])),
                Value::Record(RecordMap::from([
                    (Arc::from("name"), Value::Str("DEVNAME".into())),
                    (Arc::from("value"), Value::Str("sda".into())),
                ])),
                Value::Record(RecordMap::from([
                    (Arc::from("name"), Value::Str("DEVPATH".into())),
                    (
                        Arc::from("value"),
                        Value::Str("/devices/virtual/block/sda".into()),
                    ),
                ])),
            ]),
        ),
    ]))
}

#[derive(Default)]
struct DryRunUeventStream {
    emitted: bool,
}

impl LiveStream for DryRunUeventStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        if self.emitted {
            return Ok(None);
        }
        self.emitted = true;
        Ok(Some(linux_dry_run_uevent()))
    }
}

fn lowered_runtime_list_result(
    result: Result<Vec<Value>, RuntimeError>,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    // Only callers whose declared result is List may cross this boundary. A
    // declared Stream must stay a Value::Stream until its consumer pulls it.
    lowered_runtime_value(
        match result {
            Ok(values) => Value::ok(Value::List(values)),
            Err(error) => Value::err(Value::Error(Box::new(error))),
        },
        span,
    )
}

fn lowered_runtime_stream_result(
    result: Result<crate::runtime::value::StreamValue, RuntimeError>,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    lowered_runtime_value(
        match result {
            Ok(stream) => Value::ok(Value::stream(stream)),
            Err(error) => Value::err(Value::Error(Box::new(error))),
        },
        span,
    )
}

fn lowered_process_handle_list_arg(
    value: LoweredValue,
    operation: &str,
    span: Span,
    owner: &Arc<()>,
) -> Result<Result<Vec<ProcessHandleValue>, RunError>, RuntimeError> {
    let Some(items) = value.into_list_items() else {
        return Err(RuntimeError::new(
            "type-error",
            format!("{operation} expects List[ProcessHandle]"),
        )
        .with_span(span));
    };
    if items.is_empty() {
        return Ok(Err(RunError::new(
            "unknown",
            format!("{operation} requires at least one handle"),
        )
        .with_span(span)));
    }

    let mut handles = Vec::with_capacity(items.len());
    for item in items {
        let LoweredValue::ProcessHandle(handle) = item else {
            return Ok(Err(RunError::new(
                "unknown",
                format!("{operation} list items must be ProcessHandle"),
            )
            .with_span(span)));
        };
        if !Arc::ptr_eq(&handle.owner, owner) {
            return Ok(Err(RunError::new("unknown", "process handle is no longer live").with_span(span)));
        }
        handles.push(*handle);
    }
    Ok(Ok(handles))
}

fn lowered_process_wait_any_record(index: usize, pid: u32, status: ProcessStatus) -> LoweredValue {
    LoweredValue::Record(Arc::new(BTreeMap::from([
        (Arc::from("index"), LoweredValue::Int(index as i64)),
        (Arc::from("pid"), LoweredValue::Int(pid as i64)),
        (Arc::from("status"), LoweredValue::Status(Box::new(status))),
    ])))
}

fn lowered_process_run_error(error: RunError) -> LoweredValue {
    LoweredValue::ResultErr(Box::new(Value::RunError(Box::new(error))))
}

fn lowered_str_list_runtime_arg(
    value: LoweredValue,
    operation: &str,
    span: Span,
) -> Result<Vec<String>, RuntimeError> {
    let Value::List(items) = value.into_value() else {
        return Err(
            RuntimeError::new("type-error", format!("{operation} expected List[Str]"))
                .with_span(span),
        );
    };
    let mut strings = Vec::with_capacity(items.len());
    for item in items {
        match item {
            Value::Str(value) => strings.push(value.to_string()),
            other => {
                return Err(RuntimeError::new(
                    "type-error",
                    format!(
                        "{operation} expected List[Str], found {}",
                        other.type_name()
                    ),
                )
                .with_span(span));
            }
        }
    }
    Ok(strings)
}

fn lowered_record_runtime_arg(
    value: LoweredValue,
    operation: &str,
    span: Span,
) -> Result<RecordMap, RuntimeError> {
    match value.into_value() {
        Value::Record(record) => Ok(record),
        Value::FsEntry(entry) => entry.to_record_map().map_err(|error| error.with_span(span)),
        other => Err(RuntimeError::new(
            "type-error",
            format!("{operation} expected Record, found {}", other.type_name()),
        )
        .with_span(span)),
    }
}

fn lowered_pipeline_input(value: LoweredValue, span: Span) -> Result<LoweredValue, RuntimeError> {
    match value {
        LoweredValue::ResultOk(value) => Ok(*value),
        LoweredValue::ResultErr(value) => Err(crate::runtime::value::pull_failure(runtime_error_from_value(*value, span))),
        value => Ok(value),
    }
}

fn lowered_error_message(value: &LoweredValue) -> String {
    match value {
        LoweredValue::Error(error) | LoweredValue::ResultErr(error) => error
            .error_message()
            .filter(|_| matches!(error.as_ref(), Value::Error(_)))
            .unwrap_or("error")
            .to_string(),
        _ => value.type_name().to_string(),
    }
}

fn lowered_pipeline_record_list(
    value: &LoweredValue,
    span: Span,
) -> Result<Vec<Arc<BTreeMap<Arc<str>, LoweredValue>>>, RuntimeError> {
    match value {
        LoweredValue::List(items) => items
            .iter()
            .map(|item| match item {
                LoweredValue::Record(record) => Ok(Arc::clone(record)),
                LoweredValue::RecordVec(record) => Ok(Arc::new(
                    record
                        .iter()
                        .map(|(key, value)| {
                            (Arc::<str>::from(key.as_str().as_str()), value.clone())
                        })
                        .collect::<BTreeMap<_, _>>(),
                )),
                LoweredValue::Map(map) => Ok(Arc::new(
                    map.iter()
                        .map(|(k, v)| {
                            k.as_str()
                                .map(|key| (Arc::from(key), v.clone()))
                                .ok_or_else(|| {
                                    RuntimeError::new(
                                        "type-error",
                                        "table rows require Str map keys",
                                    )
                                    .with_span(span)
                                })
                        })
                        .collect::<Result<BTreeMap<_, _>, _>>()?,
                )),
                other => Err(RuntimeError::new(
                    "type-error",
                    format!("table.print expected Record, found {}", other.type_name()),
                )
                .with_span(span)),
            })
            .collect(),
        other => Err(RuntimeError::new(
            "type-error",
            format!("table.print expected List, found {}", other.type_name()),
        )
        .with_span(span)),
    }
}

fn lowered_table_print_value(value: &LoweredValue) -> String {
    match value {
        LoweredValue::Null => String::new(),
        LoweredValue::Unit => String::new(),
        LoweredValue::Bool(b) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        LoweredValue::Int(i) => i.to_string(),
        LoweredValue::Float(f) => f.format(),
        LoweredValue::Str(s) => s.to_string(),
        LoweredValue::StrView(v) => v.as_str().to_string(),
        LoweredValue::Path(p) => p.display(),
        LoweredValue::Duration(d) => format!("{}ms", d.millis),
        other => format!("<{}>", other.type_name()),
    }
}

fn lowered_value_argv_len(value: &LoweredValue) -> usize {
    match value {
        LoweredValue::Str(s) => s.len(),
        LoweredValue::StrView(v) => v.as_str().len(),
        LoweredValue::Path(p) => p.display().len(),
        LoweredValue::Int(i) => i.to_string().len(),
        LoweredValue::Float(f) => f.format().len(),
        other => other.type_name().to_string().len(),
    }
}

fn lowered_bytes_or_str_owned(
    value: LoweredValue,
    operation: &str,
    span: Span,
) -> Result<Vec<u8>, RuntimeError> {
    if let Some(bytes) = lowered_bytes_value(&value) {
        return Ok(bytes.to_vec());
    }
    if let Some(text) = lowered_str_value(&value) {
        return Ok(text.as_bytes().to_vec());
    }
    Err(RuntimeError::new(
        "type-error",
        format!(
            "{operation} expected Bytes or Str, found {}",
            value.type_name()
        ),
    )
    .with_span(span))
}

fn lowered_path_list_arg(
    value: LoweredValue,
    operation: &str,
    span: Span,
) -> Result<Vec<PathValue>, RuntimeError> {
    let items = match value {
        LoweredValue::List(items) => items,
        LoweredValue::SharedList(items) => items.iter().cloned().collect(),
        LoweredValue::DenseList(items) => items.to_values(),
        _ => {
            return Err(RuntimeError::new(
                "type-error",
                format!("{operation} expected List[Path]"),
            )
            .with_span(span));
        }
    };
    let mut paths = Vec::with_capacity(items.len());
    for item in items {
        let LoweredValue::Path(path) = item else {
            return Err(RuntimeError::new(
                "type-error",
                format!("{operation} expected List[Path]"),
            )
            .with_span(span));
        };
        paths.push(path);
    }
    Ok(paths)
}

fn lowered_env_key_arg(
    value: Option<LoweredValue>,
    span: Span,
) -> Result<Result<String, LoweredValue>, RuntimeError> {
    let key = lowered_str_arg_owned(value, "", "env", span)?;
    if key.is_empty() || key.contains('\0') || key.contains('=') {
        Ok(Err(lowered_result_err_value(
            RuntimeError::new(
                "env-name",
                "environment names cannot be empty or contain NUL or `=`",
            )
            .with_span(span),
        )))
    } else {
        Ok(Ok(key))
    }
}

fn lowered_root_id(root: &LoweredValue, owner: &Arc<()>, span: Span) -> Result<i64, RuntimeError> {
    match root {
        LoweredValue::FsRoot(handle) if Arc::ptr_eq(&handle.owner, owner) => Ok(handle.id),
        LoweredValue::FsRoot(_) => {
            Err(RuntimeError::new("fs-root", "root handle is not active").with_span(span))
        }
        _ => Err(RuntimeError::new("type-error", "expected FsRoot capability").with_span(span)),
    }
}

fn lowered_fs_root_children_result(
    result: fs_module::RootChildrenResult,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let children = result
        .children
        .into_iter()
        .map(|path| {
            path_value_from_pathbuf(path)
                .map(LoweredValue::Path)
                .map_err(|error| error.with_span(span))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(LoweredValue::Record(Arc::new(BTreeMap::from([
        (Arc::from("state"), LoweredValue::Str(result.state.into())),
        (
            Arc::from("enumeration_succeeded"),
            LoweredValue::Bool(result.enumeration_succeeded),
        ),
        (Arc::from("children"), LoweredValue::List(children)),
        (
            Arc::from("errno"),
            result.errno.map_or(LoweredValue::Null, LoweredValue::Int),
        ),
        (
            Arc::from("error_kind"),
            result
                .error_kind
                .map_or(LoweredValue::Null, |kind| LoweredValue::Str(kind.into())),
        ),
    ]))))
}

fn lowered_fs_root_read_result(result: fs_module::RootReadResult) -> LoweredValue {
    LoweredValue::Record(Arc::new(BTreeMap::from([
        (Arc::from("state"), LoweredValue::Str(result.state.into())),
        (
            Arc::from("data"),
            result
                .data
                .map_or(LoweredValue::Null, |data| LoweredValue::Bytes(data.into())),
        ),
        (
            Arc::from("errno"),
            result.errno.map_or(LoweredValue::Null, LoweredValue::Int),
        ),
        (
            Arc::from("error_kind"),
            result
                .error_kind
                .map_or(LoweredValue::Null, |kind| LoweredValue::Str(kind.into())),
        ),
        (Arc::from("truncated"), LoweredValue::Bool(result.truncated)),
    ])))
}

fn lowered_fs_root_readlink_result(
    result: fs_module::RootReadlinkResult,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let target = match result.target {
        Some(path) => LoweredValue::Path(
            path_value_from_pathbuf(path).map_err(|error| error.with_span(span))?,
        ),
        None => LoweredValue::Null,
    };
    Ok(LoweredValue::Record(Arc::new(BTreeMap::from([
        (Arc::from("state"), LoweredValue::Str(result.state.into())),
        (Arc::from("target"), target),
        (
            Arc::from("errno"),
            result.errno.map_or(LoweredValue::Null, LoweredValue::Int),
        ),
        (
            Arc::from("error_kind"),
            result
                .error_kind
                .map_or(LoweredValue::Null, |kind| LoweredValue::Str(kind.into())),
        ),
    ]))))
}

fn lowered_fs_root_filesystem_stats(result: fs_module::RootFilesystemStats) -> LoweredValue {
    LoweredValue::Record(Arc::new(BTreeMap::from([
        (Arc::from("state"), LoweredValue::Str(result.state.into())),
        (
            Arc::from("total_bytes"),
            result
                .total_bytes
                .map_or(LoweredValue::Null, LoweredValue::Int),
        ),
        (
            Arc::from("used_bytes"),
            result
                .used_bytes
                .map_or(LoweredValue::Null, LoweredValue::Int),
        ),
        (
            Arc::from("available_bytes"),
            result
                .available_bytes
                .map_or(LoweredValue::Null, LoweredValue::Int),
        ),
        (
            Arc::from("block_size_bytes"),
            result
                .block_size_bytes
                .map_or(LoweredValue::Null, LoweredValue::Int),
        ),
        (
            Arc::from("errno"),
            result.errno.map_or(LoweredValue::Null, LoweredValue::Int),
        ),
        (
            Arc::from("error_kind"),
            result
                .error_kind
                .map_or(LoweredValue::Null, |kind| LoweredValue::Str(kind.into())),
        ),
    ])))
}

fn lowered_filesystem_stats_record(stats: fs_module::FilesystemStats) -> LoweredValue {
    LoweredValue::Record(Arc::new(BTreeMap::from([
        (
            Arc::from("blocks_1k"),
            LoweredValue::Int(stats.blocks_1k as i64),
        ),
        (
            Arc::from("used_1k"),
            LoweredValue::Int(stats.used_1k as i64),
        ),
        (
            Arc::from("available_1k"),
            LoweredValue::Int(stats.available_1k as i64),
        ),
        (
            Arc::from("capacity_percent"),
            LoweredValue::Int(stats.capacity_percent as i64),
        ),
    ])))
}

fn lowered_fs_mount_record(mount: fs_module::FsMount) -> Result<LoweredValue, RuntimeError> {
    let mounted_on = path_value_from_pathbuf(mount.mounted_on)?;
    Ok(LoweredValue::Record(Arc::new(BTreeMap::from([
        (
            Arc::from("filesystem"),
            LoweredValue::Str(mount.filesystem.into()),
        ),
        (Arc::from("mounted_on"), LoweredValue::Path(mounted_on)),
        (Arc::from("fstype"), LoweredValue::Str(mount.fstype.into())),
        (Arc::from("device"), LoweredValue::Int(mount.device as i64)),
        (
            Arc::from("blocks_1k"),
            LoweredValue::Int(mount.blocks_1k as i64),
        ),
        (
            Arc::from("used_1k"),
            LoweredValue::Int(mount.used_1k as i64),
        ),
        (
            Arc::from("available_1k"),
            LoweredValue::Int(mount.available_1k as i64),
        ),
        (
            Arc::from("capacity_percent"),
            LoweredValue::Int(mount.capacity_percent as i64),
        ),
        (Arc::from("files"), LoweredValue::Int(mount.files as i64)),
        (
            Arc::from("files_used"),
            LoweredValue::Int(mount.files_used as i64),
        ),
        (
            Arc::from("files_free"),
            LoweredValue::Int(mount.files_free as i64),
        ),
        (
            Arc::from("files_capacity_percent"),
            LoweredValue::Int(mount.files_capacity_percent as i64),
        ),
        (Arc::from("readonly"), LoweredValue::Bool(mount.readonly)),
    ]))))
}

fn lowered_status_segment_record(segment: &ProcessSegmentStatus) -> LoweredValue {
    LoweredValue::Record(Arc::new(BTreeMap::from([
        (Arc::from("index"), LoweredValue::Int(segment.index as i64)),
        (
            Arc::from("target"),
            LoweredValue::Str(String::from_utf8_lossy(&segment.target).as_ref().into()),
        ),
        (Arc::from("success"), LoweredValue::Bool(segment.success)),
        (Arc::from("ok"), LoweredValue::Bool(segment.success)),
        (
            Arc::from("kind"),
            LoweredValue::Str(format!("{:?}", segment.kind).to_lowercase().into()),
        ),
        (
            Arc::from("code"),
            segment
                .code
                .map_or(LoweredValue::Null, |code| LoweredValue::Int(code as i64)),
        ),
        (
            Arc::from("error_kind"),
            segment
                .error_kind
                .as_ref()
                .map_or(LoweredValue::Null, |kind| {
                    LoweredValue::Str(kind.as_str().into())
                }),
        ),
        (
            Arc::from("error_message"),
            segment
                .error_message
                .as_ref()
                .map_or(LoweredValue::Null, |message| {
                    LoweredValue::Str(message.as_str().into())
                }),
        ),
    ])))
}

fn lowered_fs_root_dir<'a>(
    roots: &'a std::collections::BTreeMap<usize, super::OwnedHostCapability>,
    owner: &Arc<()>,
    root: &LoweredValue,
    span: Span,
) -> Result<&'a Root, RuntimeError> {
    let id = lowered_root_id(root, owner, span)?;
    let Some(slot) = id
        .checked_sub(1)
        .and_then(|index| usize::try_from(index).ok())
        .and_then(|index| roots.get(&index))
    else {
        return Err(RuntimeError::new("fs-root", "root handle is not active").with_span(span));
    };
    match &slot.value {
        super::HostCapability::Root(root) => Ok(root.root()),
        super::HostCapability::File(_) | super::HostCapability::Map(_) | super::HostCapability::Lock(_) | super::HostCapability::Sqlite(_) | super::HostCapability::Socket(_) => {
            Err(RuntimeError::new("fs-root", "root handle is not active").with_span(span))
        }
    }
}

fn read_link_path(path: &Path) -> std::io::Result<PathBuf> {
    rustix::fs::readlink(path, Vec::new())
        .map(|target| PathBuf::from(std::ffi::OsString::from_vec(target.as_bytes().to_vec())))
        .map_err(std::io::Error::from)
}

fn directory_error(operation: &str, path: &Path, error: std::io::Error, span: Span) -> RuntimeError {
    RuntimeError::new("fs-dir", format!("{operation} {}: {error}", path.display()))
        .with_host_facet(&error)
        .with_span(span)
}

fn root_path_from_dir(dir: &Root, span: Span) -> Result<PathValue, RuntimeError> {
    let fd = dir.as_fd().as_raw_fd();
    #[cfg(target_os = "macos")]
    {
        let mut buffer = [0 as libc::c_char; libc::PATH_MAX as usize];
        // SAFETY: structure(none): reads no prepared IR; F_GETPATH writes at most PATH_MAX bytes into the buffer.
        let result = unsafe { libc::fcntl(fd, libc::F_GETPATH, buffer.as_mut_ptr()) };
        if result == 0 {
            // SAFETY: structure(none): reads no prepared IR; a successful F_GETPATH wrote a NUL-terminated path into the buffer.
            let path = unsafe { CStr::from_ptr(buffer.as_ptr()) };
            let path = PathBuf::from(std::ffi::OsStr::from_bytes(path.to_bytes()));
            if path.is_dir() {
                return path_value_from_pathbuf(path).map_err(|error| error.with_span(span));
            }
        }
    }
    let candidates = [
        PathBuf::from(format!("/proc/self/fd/{fd}")),
        PathBuf::from(format!("/dev/fd/{fd}")),
    ];
    let mut last_error = None;
    for candidate in candidates {
        match read_link_path(&candidate) {
            Ok(path) if path.is_dir() => {
                return path_value_from_pathbuf(path).map_err(|error| error.with_span(span));
            }
            Ok(_) => {
                last_error = Some(format!("{} is not a directory", candidate.display()));
            }
            Err(error) => {
                last_error = Some(error.to_string());
            }
        }
    }
    Err(RuntimeError::new(
        "fs-root-path",
        last_error.unwrap_or_else(|| "root path is unavailable on this platform".to_string()),
    )
    .with_span(span))
}

pub(super) fn new_temp_fs_root(
    operation: &'static str,
    span: Span,
) -> Result<FsRootHandle, RuntimeError> {
    temp_fs_root_in(&std::env::temp_dir(), operation, span)
}

/// Create scratch storage that stays owner-only even under a permissive umask.
pub(super) fn new_temp_fs_root_in(
    directory: PathValue,
    operation: &'static str,
    span: Span,
) -> Result<FsRootHandle, RuntimeError> {
    temp_fs_root_in(&PathBuf::from(OsString::from_vec(directory.bytes)), operation, span)
}

fn temp_fs_root_in(
    directory: &Path,
    operation: &'static str,
    span: Span,
) -> Result<FsRootHandle, RuntimeError> {
    let mut builder = tempfile::Builder::new();
    // The root removes the directory itself.
    builder.disable_cleanup(true);
    xsh_root::staging::create_temp(&builder, directory, |candidate| {
        std::fs::DirBuilder::new().mode(0o700).create(candidate)
    })
    .and_then(|temp| crate::modules::fs::TempRoot::adopt(temp.path().to_path_buf()))
    .map(FsRootHandle::TempDir)
    .map_err(|error| RuntimeError::host(operation, &error).with_span(span))
}

fn lowered_count_key(value: &LoweredValue, span: Span) -> Result<String, RuntimeError> {
    if let Some(text) = lowered_str_value(value) {
        return Ok(text.to_string());
    }
    match value {
        LoweredValue::Int(value) => Ok(value.to_string()),
        LoweredValue::Bool(value) => Ok(value.to_string()),
        other => Err(RuntimeError::new(
            "type-error",
            format!(
                "count key must be Str, Int, or Bool, found {}",
                other.type_name()
            ),
        )
        .with_span(span)),
    }
}

fn lowered_rest_index(lowered: &FunctionHeader) -> Option<usize> {
    lowered.param_rest.iter().position(|rest| *rest)
}

fn lowered_required_arg_count(lowered: &FunctionHeader) -> usize {
    let limit = lowered_rest_index(lowered).unwrap_or(lowered.params.len());
    lowered
        .param_defaults
        .iter()
        .take(limit)
        .filter(|default| default.is_none())
        .count()
}

fn lowered_call_arity_message(lowered: &FunctionHeader, actual: usize) -> String {
    let required = lowered_required_arg_count(lowered);
    if let Some(rest_index) = lowered_rest_index(lowered) {
        format!(
            "expected at least {required} and up to rest parameter {rest_index} arguments, found {actual}"
        )
    } else if required == lowered.params.len() {
        format!(
            "expected {} arguments, found {actual}",
            lowered.params.len()
        )
    } else {
        format!(
            "expected {required} to {} arguments, found {actual}",
            lowered.params.len()
        )
    }
}

fn lowered_splice_arg_items(
    value: LoweredValue,
    span: Span,
) -> Result<Vec<LoweredValue>, RuntimeError> {
    match value {
        LoweredValue::List(items) => Ok(items),
        LoweredValue::SharedList(items) => match Arc::try_unwrap(items) {
            Ok(items) => Ok(items),
            Err(items) => Ok(items.as_ref().clone()),
        },
        LoweredValue::DenseList(items) => Ok(items.to_values()),
        other => Err(RuntimeError::new(
            "type-error",
            format!("`@` expected List, found {}", other.type_name()),
        )
        .with_span(span)),
    }
}

pub(super) enum LoweredListItems {
    Owned(std::vec::IntoIter<LoweredValue>),
    Shared { items: Arc<Vec<LoweredValue>>, position: usize },
    Dense { items: super::DenseList, position: usize },
}

impl LoweredListItems {
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Owned(items) => items.len(),
            Self::Shared { items, position } => items.len().saturating_sub(*position),
            Self::Dense { items, position } => items.len().saturating_sub(*position),
        }
    }

    pub(super) fn get_owned(&self, index: usize) -> Option<LoweredValue> {
        match self {
            Self::Owned(items) => items.as_slice().get(index).cloned(),
            Self::Shared { items, position } => items.get(position.saturating_add(index)).cloned(),
            Self::Dense { items, position } => items.get(position.saturating_add(index)),
        }
    }

    pub(super) fn next(&mut self) -> Option<LoweredValue> {
        match self {
            Self::Owned(items) => items.next(),
            Self::Shared { items, position } => {
                let item = items.get(*position).cloned();
                *position += 1;
                item
            }
            Self::Dense { items, position } => {
                let item = items.get(*position);
                *position += 1;
                item
            }
        }
    }

    pub(super) fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'retained> FnMut(crate::runtime::eval::RetainedValueRef<'retained>),
    ) {
        match self {
            Self::Owned(items) => crate::runtime::eval::visit_retained_lowered_values(items.as_slice(), visitor),
            Self::Shared { items, .. } => crate::runtime::eval::visit_retained_lowered_values(items.iter(), visitor),
            Self::Dense { .. } => {}
        }
    }
}

// Direct scalar iteration retains its evaluated source, including view bounds.
// Advancing produces one scalar view or byte value without an intermediate List.
enum LoweredScalarCursor {
    Str {
        text: Arc<str>,
        position: usize,
        end: usize,
    },
    Bytes {
        bytes: super::SharedBytes,
        position: usize,
        end: usize,
    },
}

impl LoweredScalarCursor {
    fn try_new(value: LoweredValue) -> Result<Self, LoweredValue> {
        Ok(match value {
            LoweredValue::Str(text) => {
                let end = text.len();
                Self::Str {
                    text,
                    position: 0,
                    end,
                }
            }
            LoweredValue::StrView(view) => Self::Str {
                position: view.start(),
                end: view.end(),
                text: view.text,
            },
            LoweredValue::Bytes(bytes) => {
                let end = bytes.len();
                Self::Bytes {
                    bytes,
                    position: 0,
                    end,
                }
            }
            LoweredValue::BytesView(view) => Self::Bytes {
                position: view.start(),
                end: view.end(),
                bytes: view.bytes,
            },
            other => return Err(other),
        })
    }

    fn next(&mut self) -> Option<LoweredValue> {
        match self {
            Self::Str {
                text,
                position,
                end,
            } => {
                let scalar = text[*position..*end].chars().next()?;
                let start = *position;
                *position += scalar.len_utf8();
                Some(lowered_str_view_value(text.clone(), start, *position))
            }
            Self::Bytes {
                bytes,
                position,
                end,
            } => {
                if *position == *end {
                    return None;
                }
                let value = bytes[*position];
                *position += 1;
                Some(LoweredValue::Int(i64::from(value)))
            }
        }
    }
}

/// One item of a comprehension iterator: an ordinary value, or a map entry
/// that a record target destructures without building its `{key, value}` record.
pub(super) enum LoweredCompItem {
    Value(LoweredValue),
    MapEntry(LoweredCompMapEntry),
}

pub(super) struct LoweredCompMapEntry {
    key: MapKey,
    value: LoweredValue,
}

impl From<LoweredValue> for LoweredCompItem {
    fn from(value: LoweredValue) -> Self {
        Self::Value(value)
    }
}

impl From<LoweredCompMapEntry> for LoweredCompItem {
    fn from(entry: LoweredCompMapEntry) -> Self {
        Self::MapEntry(entry)
    }
}

impl LoweredCompMapEntry {
    fn field(&self, name: Name) -> Option<LoweredValue> {
        if Name::with_lookup("key", |key| key == name).unwrap_or(false) {
            return Some(lowered_map_key_value(&self.key));
        }
        if Name::with_lookup("value", |value| value == name).unwrap_or(false) {
            return Some(self.value.clone());
        }
        None
    }

    fn into_record(self) -> LoweredValue {
        LoweredValue::RecordVec(record_fields_from_iter([
            (Name::intern("key"), lowered_map_key_value(&self.key)),
            (Name::intern("value"), self.value),
        ]))
    }
}

// Retaining the source storage keeps keys and values stable across body updates.
// A range cursor holds only the last key and reports each entry directly.
struct LoweredMapCursor {
    entries: Arc<BTreeMap<MapKey, LoweredValue>>,
    previous: Option<MapKey>,
}

impl LoweredMapCursor {
    fn new(entries: Arc<BTreeMap<MapKey, LoweredValue>>) -> Self {
        Self {
            entries,
            previous: None,
        }
    }

    fn next(&mut self) -> Option<LoweredCompMapEntry> {
        use std::ops::Bound::{Excluded, Unbounded};
        let selected = match self.previous.as_ref() {
            Some(previous) => self
                .entries
                .range::<MapKey, _>((Excluded(previous), Unbounded))
                .next(),
            None => self.entries.iter().next(),
        };
        let (key, value) = selected?;
        self.previous = Some(key.clone());
        Some(LoweredCompMapEntry {
            key: key.clone(),
            value: value.clone(),
        })
    }

    fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        crate::runtime::eval::visit_retained_lowered_values(self.entries.values(), visitor);
    }
}

enum CompTargetNode<'a> {
    Lowered(&'a LoweredCompTarget),
    Indexed(CompTargetView<'a>),
}

enum CompTargetKind<'a> {
    Discard,
    Slot(usize),
    Record(CompTargetFields<'a>),
}

enum CompTargetFields<'a> {
    Lowered(std::slice::Iter<'a, (Name, Box<LoweredCompTarget>, Span)>),
    Indexed(InlineList<'a, (Name, Box<LoweredCompTarget>, Span)>),
}

impl<'a> CompTargetNode<'a> {
    fn kind(self) -> CompTargetKind<'a> {
        match self {
            Self::Lowered(LoweredCompTarget::Discard) | Self::Indexed(CompTargetView::Discard) => {
                CompTargetKind::Discard
            }
            Self::Lowered(LoweredCompTarget::Slot(slot)) => CompTargetKind::Slot(*slot),
            Self::Indexed(CompTargetView::Slot(slot)) => CompTargetKind::Slot(slot),
            Self::Lowered(LoweredCompTarget::Record { fields }) => {
                CompTargetKind::Record(CompTargetFields::Lowered(fields.iter()))
            }
            Self::Indexed(CompTargetView::Record { fields }) => {
                CompTargetKind::Record(CompTargetFields::Indexed(fields))
            }
        }
    }
}

impl<'a> CompTargetFields<'a> {
    fn next(
        &mut self,
        span: Span,
        indexed_error: Option<fn(IrVerifyError, Span) -> RuntimeError>,
    ) -> Result<Option<(Name, CompTargetNode<'a>, Span)>, RuntimeError> {
        match self {
            Self::Lowered(fields) => Ok(fields.next().map(|(name, target, field_span)| {
                (
                    *name,
                    CompTargetNode::Lowered(target.as_ref()),
                    *field_span,
                )
            })),
            Self::Indexed(fields) => fields
                .next()
                .transpose()
                .map(|field| {
                    field.map(|(name, target, field_span)| {
                        (name, CompTargetNode::Indexed(target), field_span)
                    })
                })
                .map_err(|error| {
                    indexed_error.expect("indexed target fields retain their error mapper")(
                        error, span,
                    )
                }),
        }
    }
}

fn bind_comp_target(
    target: CompTargetNode<'_>,
    item: LoweredCompItem,
    slots: &mut [LoweredValue],
    span: Span,
    indexed_error: Option<fn(IrVerifyError, Span) -> RuntimeError>,
) -> Result<(), RuntimeError> {
    fn collect(
        target: CompTargetKind<'_>,
        item: LoweredCompItem,
        span: Span,
        pending: &mut smallvec::SmallVec<[(usize, LoweredValue); 4]>,
        indexed_error: Option<fn(IrVerifyError, Span) -> RuntimeError>,
    ) -> Result<(), RuntimeError> {
        match target {
            CompTargetKind::Discard => Ok(()),
            CompTargetKind::Slot(slot) => {
                let value = match item {
                    LoweredCompItem::Value(value) => value,
                    LoweredCompItem::MapEntry(entry) => entry.into_record(),
                };
                pending.push((slot, value));
                Ok(())
            }
            CompTargetKind::Record(mut fields) => match item {
                LoweredCompItem::MapEntry(entry) => {
                    while let Some((name, target, field_span)) = fields.next(span, indexed_error)? {
                        let selected = entry.field(name).ok_or_else(|| {
                            RuntimeError::new(
                                "missing-field",
                                format!("missing destructured field `{name}`"),
                            )
                            .with_span(field_span)
                        })?;
                        collect(target.kind(), LoweredCompItem::Value(selected), field_span, pending, indexed_error)?;
                    }
                    Ok(())
                }
                LoweredCompItem::Value(value) => {
                    if !matches!(
                        value,
                        LoweredValue::Record(_)
                            | LoweredValue::RecordVec(_)
                            | LoweredValue::Stats { .. }
                            | LoweredValue::StatsBlob(_)
                    ) {
                        return Err(RuntimeError::new(
                            "type-error",
                            "record destructuring requires a record value",
                        )
                        .with_span(span));
                    }
                    while let Some((name, target, field_span)) = fields.next(span, indexed_error)? {
                        let selected = lowered_record_field_value(&value, name).ok_or_else(|| {
                            RuntimeError::new(
                                "missing-field",
                                format!("missing destructured field `{name}`"),
                            )
                            .with_span(field_span)
                        })?;
                        collect(target.kind(), LoweredCompItem::Value(selected), field_span, pending, indexed_error)?;
                    }
                    Ok(())
                }
            },
        }
    }

    let kind = target.kind();
    match &kind {
        CompTargetKind::Discard => return Ok(()),
        CompTargetKind::Slot(slot) => {
            let value = match item {
                LoweredCompItem::Value(value) => value,
                LoweredCompItem::MapEntry(entry) => entry.into_record(),
            };
            slots[*slot] = value;
            return Ok(());
        }
        CompTargetKind::Record(_) => {}
    }
    let mut pending = smallvec::SmallVec::<[(usize, LoweredValue); 4]>::new();
    collect(kind, item, span, &mut pending, indexed_error)?;
    for (slot, value) in pending {
        slots[slot] = value;
    }
    Ok(())
}

fn bind_lowered_comp_target(
    target: &LoweredCompTarget,
    item: impl Into<LoweredCompItem>,
    slots: &mut [LoweredValue],
    span: Span,
) -> Result<(), RuntimeError> {
    bind_comp_target(
        CompTargetNode::Lowered(target),
        item.into(),
        slots,
        span,
        None,
    )
}

pub(in crate::runtime::eval) fn bind_indexed_comp_target(
    target: CompTargetView<'_>,
    item: LoweredCompItem,
    slots: &mut [LoweredValue],
    span: Span,
    indexed_error: fn(IrVerifyError, Span) -> RuntimeError,
) -> Result<(), RuntimeError> {
    bind_comp_target(
        CompTargetNode::Indexed(target),
        item,
        slots,
        span,
        Some(indexed_error),
    )
}

fn checked_storage_value(
    evaluator: &Evaluator,
    value: &LoweredValue,
    ty: &Type,
    name: &str,
    span: Span,
) -> Result<(), RuntimeError> {
    if let Some(checked) = super::require::require_module_contract(evaluator, value, ty, "$", span) {
        return checked;
    }
    if !evaluator.checked_storage_record.accepts(value, ty) {
        return Err(RuntimeError::new(
            "type-error",
            if ty.has_unsigned_constraint() {
                format!("value violates UInt constraint in {name}")
            } else {
                format!("value violates {ty} constraint in {name}")
            },
        )
        .with_span(span));
    }
    Ok(())
}

fn checked_lowered_return_value(
    header: &FunctionHeader,
    value: LoweredValue,
    span: Span,
    pending_traceback: &mut Option<Traceback>,
    normalize_error_payload: bool,
) -> Result<LoweredValue, RuntimeError> {
    let value = if normalize_error_payload {
        normalize_inferred_result_error(value, span, pending_traceback)
    } else {
        value
    };
    let value = match header.return_kind {
        LoweredReturnKind::Erased => value,
        kind => lowered_return_value(kind, value, span)?,
    };
    if let Some(check) = &header.return_check
        && !lowered_value_fits(&value, &check.ty)
    {
        return Err(RuntimeError::new(
            "type-error",
            format!("return violates UInt constraint in {}", check.name),
        )
        .with_span(span));
    }
    Ok(value)
}

pub(in crate::runtime::eval) fn normalize_inferred_result_error(
    value: LoweredValue,
    span: Span,
    pending_traceback: &mut Option<Traceback>,
) -> LoweredValue {
    let LoweredValue::ResultErr(error) = value else { return value; };
    let trace_error = if matches!(error.as_ref(), Value::Error(_) | Value::RunError(_)) {
        None
    } else {
        Some((
            TraceError::from_value(error.as_ref()),
            TraceError::from_propagated_value(error.as_ref()),
        ))
    };
    let error = inferred_proc_error_value(*error, span);
    if let Some((raw_value_trace, propagated_trace)) = trace_error
        && let Some(traceback) = pending_traceback
        && (traceback.error == raw_value_trace || traceback.error == propagated_trace)
    {
        traceback.error = TraceError::from_propagated_value(&error);
    }
    LoweredValue::ResultErr(Box::new(error))
}

fn inferred_proc_error_value(value: Value, span: Span) -> Value {
    match value {
        Value::Error(error) => Value::Error(error),
        Value::RunError(error) => Value::RunError(error),
        value => {
            let message = match &value {
                Value::Str(message) => message.to_string(),
                Value::Int(_) | Value::Float(_) | Value::Duration(_) | Value::Bool(_) | Value::Path(_) => {
                    let mut message = String::new();
                    super::ValueView::Runtime(&value)
                        .push_display(&mut message, span)
                        .expect("scalar Result error payloads have display text");
                    message
                }
                value => format!("non-Error {} error payload", value.type_name()),
            };
            Value::Error(Box::new(
                RuntimeError::new("propagated", message).with_span(span),
            ))
        }
    }
}

fn lowered_param_check(lowered: &FunctionHeader, index: usize) -> Option<&super::LoweredTypeCheck> {
    lowered.param_checks.get(index).and_then(Option::as_ref)
}

fn validate_unsigned_runtime_args(
    header: &FunctionHeader,
    args: &[Value],
    omitted: &[usize],
    span: Span,
) -> Result<(), RuntimeError> {
    for (index, check) in header.param_checks.iter().enumerate() {
        let Some(check) = check
            .as_ref()
            .filter(|_| header.param_unsigned.get(index).copied().unwrap_or(false))
        else {
            continue;
        };
        let valid = if header.param_rest[index] {
            let Type::List(item) = check.ty.as_ref() else {
                continue;
            };
            args.get(index..)
                .unwrap_or(&[])
                .iter()
                .all(|value| value_matches_static_type(ValueView::Runtime(value), item))
        } else if let Some(value) = args.get(index).filter(|_| !omitted.contains(&index)) {
            value_matches_static_type(ValueView::Runtime(value), &check.ty)
        } else {
            header
                .param_defaults
                .get(index)
                .and_then(Option::as_ref)
                .is_none_or(|value| matches!(value, LoweredValue::OmittedArgument) || value_matches_static_type(ValueView::Lowered(value), &check.ty))
        };
        if !valid {
            return Err(RuntimeError::new(
                "type-error",
                format!("call violates UInt constraint in {}", check.name),
            )
            .with_span(span));
        }
    }
    Ok(())
}

fn lowered_runtime_arg_matches_param(
    lowered: &FunctionHeader,
    index: usize,
    value: &Value,
) -> bool {
    lowered_param_check(lowered, index)
        .is_none_or(|check| value_matches_static_type(ValueView::Runtime(value), &check.ty))
}

fn validate_parameter_default(
    value: &LoweredValue,
    kind: LoweredType,
    check: Option<&LoweredTypeCheck>,
    span: Span,
) -> Result<(), RuntimeError> {
    if lowered_value_matches(kind, value)
        && check.is_none_or(|check| value_matches_static_type(ValueView::Lowered(value), &check.ty))
    {
        Ok(())
    } else {
        Err(RuntimeError::new(
            "type-error",
            format!(
                "parameter default expected {}, found {}",
                check.map_or_else(|| lowered_type_name(kind), |check| check.name.as_ref()),
                value.type_name()
            ),
        )
        .with_span(span))
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct CheckedRecordArguments {
    slots: std::sync::OnceLock<Arc<[std::sync::Mutex<Option<CheckedRecord>>]>>,
}

#[derive(Debug)]
pub(super) enum CheckedRecord {
    Named(std::sync::Weak<BTreeMap<Arc<str>, LoweredValue>>),
    Indexed(std::sync::Weak<[(Name, LoweredValue)]>),
    List(std::sync::Weak<Vec<LoweredValue>>),
    Map(std::sync::Weak<BTreeMap<MapKey, LoweredValue>>),
}

impl CheckedRecord {
    pub(super) fn address(&self) -> usize {
        match self {
            Self::Named(fields) => fields.as_ptr() as usize,
            Self::Indexed(fields) => fields.as_ptr() as *const (Name, LoweredValue) as usize,
            Self::List(items) => items.as_ptr() as usize,
            Self::Map(entries) => entries.as_ptr() as usize,
        }
    }
}

#[derive(Default)]
pub(super) struct CheckedStorageRecord(std::sync::Mutex<Option<(Type, Option<CheckedRecord>)>>);

impl CheckedStorageRecord {
    fn accepts(&self, value: &LoweredValue, expected: &Type) -> bool {
        let shared = match value {
            LoweredValue::Record(fields) => Arc::strong_count(fields) > 1,
            LoweredValue::RecordVec(fields) => Arc::strong_count(fields) > 1,
            _ => false,
        };
        let check = || lowered_value_fits(value, expected);
        if !shared || !matches!(expected, Type::Record(_)) { return check(); }
        let Ok(mut slot) = self.0.try_lock() else { return check(); };
        if slot.as_ref().is_none_or(|(ty, _)| ty != expected) {
            *slot = Some((expected.clone(), None));
        }
        let (_, previous) = slot.as_mut().expect("initialized record slot");
        CheckedRecord::accepts_shared(previous, value, expected, check)
    }
}

impl CheckedRecordArguments {
    #[cfg(test)]
    fn accepts(&self, slot: usize, arity: usize, value: &LoweredValue, expected: &Type) -> bool {
        self.accepts_verified(slot, arity, value, expected, || lowered_value_fits(value, expected))
    }

    /// A parameter check against a materialized type, answered from `verify`
    /// unless the same shared container was already accepted for this slot.
    fn accepts_check(
        &self,
        slot: usize,
        arity: usize,
        value: &LoweredValue,
        check: &LoweredTypeCheck,
        type_id: Option<super::indexed::TypeId>,
        program: Option<&super::indexed::full::FullProgram>,
    ) -> bool {
        self.accepts_verified(slot, arity, value, &check.ty, || {
            lowered_value_fits_check(value, check, type_id, program)
        })
    }

    fn accepts_verified(
        &self,
        slot: usize,
        arity: usize,
        value: &LoweredValue,
        expected: &Type,
        verify: impl FnOnce() -> bool,
    ) -> bool {
        let shared = match (value, expected) {
            (LoweredValue::Record(fields), Type::Record(_)) => Arc::strong_count(fields) > 1,
            (LoweredValue::RecordVec(fields), Type::Record(_)) => Arc::strong_count(fields) > 1,
            (LoweredValue::SharedList(items), Type::List(_)) => Arc::strong_count(items) > 1,
            (LoweredValue::Map(entries), Type::Map(_, _)) => Arc::strong_count(entries) > 1,
            _ => false,
        };
        if !shared { return verify(); }
        let slots = self.slots.get_or_init(|| (0..arity).map(|_| std::sync::Mutex::default()).collect());
        let Ok(mut previous) = slots[slot].try_lock() else { return verify(); };
        CheckedRecord::accepts_shared(&mut previous, value, expected, verify)
    }
}

impl CheckedRecord {
    fn accepts_shared(
        previous: &mut Option<Self>,
        value: &LoweredValue,
        expected: &Type,
        verify: impl FnOnce() -> bool,
    ) -> bool {
        match (previous.as_ref(), value) {
            (Some(CheckedRecord::Named(prior)), LoweredValue::Record(fields))
                if std::ptr::eq(prior.as_ptr(), Arc::as_ptr(fields)) => return true,
            (Some(CheckedRecord::Indexed(prior)), LoweredValue::RecordVec(fields))
                if std::ptr::eq(prior.as_ptr(), Arc::as_ptr(fields)) => return true,
            (Some(CheckedRecord::List(prior)), LoweredValue::SharedList(items))
                if std::ptr::eq(prior.as_ptr(), Arc::as_ptr(items)) => return true,
            (Some(CheckedRecord::Map(prior)), LoweredValue::Map(entries))
                if std::ptr::eq(prior.as_ptr(), Arc::as_ptr(entries)) => return true,
            _ => {}
        }
        let extension = match (previous.as_ref(), value, expected) {
            (Some(CheckedRecord::List(prior)), LoweredValue::SharedList(items), Type::List(item)) =>
                super::shared_list_extension(prior, items).map(|prefix| (&items[prefix..], item.as_ref())),
            _ => None,
        };
        let accepted = match extension {
            Some((suffix, item)) => suffix.iter().all(|value| lowered_value_fits(value, item)),
            None => verify(),
        };
        if !accepted { return false; }
        *previous = match value {
            LoweredValue::Record(fields) => Some(CheckedRecord::Named(Arc::downgrade(fields))),
            LoweredValue::RecordVec(fields) => Some(CheckedRecord::Indexed(Arc::downgrade(fields))),
            LoweredValue::SharedList(items) => Some(CheckedRecord::List(Arc::downgrade(items))),
            LoweredValue::Map(entries) => Some(CheckedRecord::Map(Arc::downgrade(entries))),
            _ => unreachable!(),
        };
        true
    }
}

/// Containers shorter than this are cheaper to check again than to remember.
const ACCEPTED_CONTAINER_MIN_LEN: usize = 8;
const ACCEPTED_CONTAINERS: usize = 256;
const ACCEPTED_SETS: usize = 64;
/// The accepted table is set-associative: two live containers whose addresses
/// share a set both stay remembered, so a loop that alternates between large
/// lists does not re-validate each one on every call. A full set replaces
/// its entries round-robin.
const ACCEPTED_WAYS: usize = ACCEPTED_CONTAINERS / ACCEPTED_SETS;

/// A shared list or map that matched a type. The weak reference pins its
/// address and makes every write move it, so the address names the contents
/// that were checked, wherever in another value they now sit.
struct AcceptedContainer {
    container: CheckedRecord,
    ty: Type,
}

impl AcceptedContainer {
    fn address(&self) -> usize {
        self.container.address()
    }
}

struct AcceptedTable {
    entries: [Option<AcceptedContainer>; ACCEPTED_CONTAINERS],
    next: [u8; ACCEPTED_SETS],
}

thread_local! {
    static ACCEPTED: std::cell::RefCell<AcceptedTable> =
        const { std::cell::RefCell::new(AcceptedTable {
            entries: [const { None }; ACCEPTED_CONTAINERS],
            next: [0; ACCEPTED_SETS],
        }) };
}

fn accepted_set(address: usize) -> usize {
    super::allocation_slot(address, ACCEPTED_SETS) * ACCEPTED_WAYS
}

fn container_was_accepted(address: usize, ty: &Type) -> bool {
    let base = accepted_set(address);
    ACCEPTED.with_borrow(|table| table.entries[base..base + ACCEPTED_WAYS].iter().flatten()
        .any(|entry| entry.address() == address && entry.ty == *ty))
}

pub(super) fn remember_accepted(container: CheckedRecord, ty: &Type) {
    let mut entry = AcceptedContainer { container, ty: Type::Null };
    let base = accepted_set(entry.address());
    ACCEPTED.with_borrow_mut(|table| {
        let AcceptedTable { entries, next } = table;
        let set = &mut entries[base..base + ACCEPTED_WAYS];
        let way = if let Some(way) = set.iter().position(|slot| slot.as_ref().is_some_and(|known| known.address() == entry.address())) {
            way
        } else if let Some(free) = set.iter().position(Option::is_none) {
            free
        } else {
            let way = usize::from(next[base / ACCEPTED_WAYS]) % ACCEPTED_WAYS;
            next[base / ACCEPTED_WAYS] = ((way + 1) % ACCEPTED_WAYS) as u8;
            way
        };
        entry.ty = match set[way].take() {
            Some(previous) if previous.ty == *ty => previous.ty,
            _ => ty.clone(),
        };
        set[way] = Some(entry);
    });
}

/// Gives up what the container at `address` was accepted as, so that a write
/// can change it where it stands.
pub(super) fn release_accepted(address: usize) -> Option<Type> {
    let base = accepted_set(address);
    ACCEPTED.with_borrow_mut(|table| {
        let set = &mut table.entries[base..base + ACCEPTED_WAYS];
        let way = set.iter().position(|slot| slot.as_ref().is_some_and(|entry| entry.address() == address))?;
        set[way].take().map(|entry| entry.ty)
    })
}

/// Stores one entry. A map that matched its type before still does when the
/// entry fits, so a loop that stores into a checked map does not have the
/// whole map read again each time.
pub(super) fn store_map_entry(map: &mut Arc<BTreeMap<MapKey, LoweredValue>>, key: crate::map_key::MapKeyRef<'_>, value: LoweredValue) {
    let value = lowered_held_value(value);
    let sole = Arc::strong_count(map) == 1;
    let accepted = sole.then(|| release_accepted(Arc::as_ptr(map) as usize)).flatten().filter(|ty| {
        matches!(ty, Type::Map(expected, item)
            if value_matches_static_type(ValueView::Key(key), expected) && lowered_value_fits(&value, item))
    });
    let semantic = if sole { super::indexed::take_accepted_container(Arc::as_ptr(map) as usize) } else { Vec::new() };
    let pending_key = (!semantic.is_empty()).then(|| key.to_owned());
    let entries = Arc::make_mut(map);
    match key.get_mut(entries) {
        Some(entry) => *entry = value,
        None => { entries.insert(key.to_owned(), value); }
    }
    if let Some(ty) = accepted {
        remember_accepted(CheckedRecord::Map(Arc::downgrade(map)), &ty);
    }
    let address = Arc::as_ptr(map) as usize;
    for (store, id, pending) in semantic {
        let pending = match &pending_key {
            Some(key) => pending.merge(super::indexed::PendingCheck::Key(key.clone())),
            None => pending,
        };
        super::indexed::restore_accepted_container(
            store, id, address, CheckedRecord::Map(Arc::downgrade(map)), pending,
        );
    }
}

/// The mutable item of a shared list and the evidence caches it had, copying the list
/// once when another holder shares it. The caller restores the evidence with
/// [`restore_shared_list_item_evidence`] after the item changes.
#[cfg(feature = "native-lex")]
pub(super) fn shared_list_item_mut(items: &mut Arc<Vec<LoweredValue>>, index: usize) -> (&mut LoweredValue, super::SharedListEvidence) {
    let (list, evidence) = super::make_mut_shared_list(items);
    (&mut list[index], evidence)
}

/// Puts back the facts and accepted type of a shared list after one item changed in place.
#[cfg(feature = "native-lex")]
pub(super) fn restore_shared_list_item_evidence(items: &Arc<Vec<LoweredValue>>, evidence: super::SharedListEvidence, index: usize) {
    super::restore_shared_list_item_evidence(items, evidence, index);
}

/// `store_map_entry` for an item that `items` already has.
pub(super) fn store_list_item(items: &mut Arc<Vec<LoweredValue>>, index: usize, value: LoweredValue) {
    let value = lowered_held_value(value);
    super::replace_shared_list_item(items, index, value);
}

/// `value_matches_static_type`, except that a long list or map inside `value`
/// that already matched the same type is not read again. A record or container
/// built around an unchanged list costs its own size, not the list's.
pub(super) fn lowered_value_fits(value: &LoweredValue, ty: &Type) -> bool {
    match (value, ty) {
        (LoweredValue::Null, Type::Optional(_)) => true,
        (_, Type::Optional(inner)) => lowered_value_fits(value, inner),
        (LoweredValue::Int(_), Type::Int)
        | (LoweredValue::Bool(_), Type::Bool)
        | (LoweredValue::Float(_), Type::Float)
        | (LoweredValue::Str(_) | LoweredValue::StrView(_), Type::Str) => true,
        (LoweredValue::ResultOk(value), Type::Result(ok, _)) => lowered_value_fits(value, ok),
        // A record with the type's own fields holds them in the type's order.
        (LoweredValue::RecordVec(items), Type::Record(fields))
            if items.len() == fields.len() && items.iter().zip(fields.keys()).all(|((held, _), name)| held == name) =>
        {
            items.iter().zip(fields.values()).all(|((_, value), ty)| lowered_value_fits(value, ty))
        }
        (LoweredValue::RecordVec(items), Type::Record(fields)) => {
            let lookup = super::RecordFieldLookup::new(items);
            fields.iter().all(|(name, ty)| lookup.get(*name).is_some_and(|value| lowered_value_fits(value, ty)))
        }
        (LoweredValue::Record(_), Type::Record(fields)) => {
            let view = ValueView::Lowered(value);
            fields.iter().all(|(name, ty)| match view.field(*name) {
                Some(ValueView::Lowered(field)) => lowered_value_fits(field, ty),
                Some(field) => value_matches_static_type(field, ty),
                None => false,
            })
        }
        (LoweredValue::DenseList(dense), Type::List(item)) => {
            let int = LoweredValue::Int(0);
            let null = LoweredValue::Null;
            let flag = LoweredValue::Bool(true);
            (!dense.has_int() || lowered_value_fits(&int, item))
                && (!dense.has_null() || lowered_value_fits(&null, item))
                && (!dense.has_bool() || lowered_value_fits(&flag, item))
        }
        (LoweredValue::List(items), Type::List(item)) => items.iter().all(|value| lowered_value_fits(value, item)),
        (LoweredValue::SharedList(items), Type::List(item)) => {
            if items.len() < ACCEPTED_CONTAINER_MIN_LEN {
                return items.iter().all(|value| lowered_value_fits(value, item));
            }
            if container_was_accepted(Arc::as_ptr(items) as usize, ty) { return true; }
            let checked = super::shared_list_accepted_prefix(items, |list| container_was_accepted(list as usize, ty)).unwrap_or(0);
            let accepted = items[checked..].iter().all(|value| lowered_value_fits(value, item));
            if accepted { remember_accepted(CheckedRecord::List(Arc::downgrade(items)), ty); }
            accepted
        }
        (LoweredValue::Map(entries), Type::Map(key, item)) => {
            let long = entries.len() >= ACCEPTED_CONTAINER_MIN_LEN;
            if long && container_was_accepted(Arc::as_ptr(entries) as usize, ty) { return true; }
            let accepted = entries.iter().all(|(found, value)| {
                value_matches_static_type(ValueView::Key(found.as_ref()), key) && lowered_value_fits(value, item)
            });
            if accepted && long { remember_accepted(CheckedRecord::Map(Arc::downgrade(entries)), ty); }
            accepted
        }
        _ => value_matches_static_type(ValueView::Lowered(value), ty),
    }
}

/// Answers a parameter type check from the program's semantic pool when the
/// header carries the pool type id, so a wide record costs a contiguous field
/// walk instead of a materialized `Type` tree; types the pool walk does not
/// cover fall back to the materialized check. A check that accepts a long
/// shared list or map records it so a write can release and restore it.
fn lowered_value_fits_check(
    value: &LoweredValue,
    check: &LoweredTypeCheck,
    type_id: Option<super::indexed::TypeId>,
    program: Option<&super::indexed::full::FullProgram>,
) -> bool {
    if let (Some(program), Some(id)) = (program, type_id) {
        if let Ok(Some(fits)) = program.value_fits_semantic_type(
            crate::runtime::eval::type_view::ValueView::Lowered(value),
            id,
        ) {
            if fits {
                // The semantic walk records the container it accepted; record
                // the materialized acceptance too so the write path can drop
                // it before an in-place write and restore it afterwards.
                remember_checked_container(value, &check.ty);
            }
            return fits;
        }
        let fits = lowered_value_fits(value, &check.ty);
        if fits {
            // The semantic walk declines values past its work limit, such as a
            // long list, and cannot reach its remember then; keep the accepted
            // entry the materialized check proved so the next check answers
            // from the table instead of walking the value again.
            program.remember_semantic_acceptance(
                crate::runtime::eval::type_view::ValueView::Lowered(value),
                id,
            );
        }
        return fits;
    }
    lowered_value_fits(value, &check.ty)
}

/// Records a long shared list or map that a check proved fits `ty`, as
/// `lowered_value_fits` does when it walks the value.
fn remember_checked_container(value: &LoweredValue, ty: &Type) {
    match (value, ty) {
        (LoweredValue::SharedList(items), Type::List(_)) if items.len() >= ACCEPTED_CONTAINER_MIN_LEN => {
            remember_accepted(CheckedRecord::List(Arc::downgrade(items)), ty);
        }
        // A lone map stays uncached, like the semantic check keeps it: a weak
        // reference would make `Arc::make_mut` clone it on the next write.
        (LoweredValue::Map(entries), Type::Map(_, _))
            if entries.len() >= ACCEPTED_CONTAINER_MIN_LEN && Arc::strong_count(entries) > 1 =>
        {
            remember_accepted(CheckedRecord::Map(Arc::downgrade(entries)), ty);
        }
        _ => {}
    }
}

fn lowered_value_matches_param(
    lowered: &FunctionHeader,
    index: usize,
    kind: LoweredParamKind,
    value: &LoweredValue,
    program: Option<&super::indexed::full::FullProgram>,
) -> bool {
    if matches!(value, LoweredValue::OmittedArgument) {
        return lowered
            .param_defaults
            .get(index)
            .is_some_and(|default| matches!(default, Some(LoweredValue::OmittedArgument)));
    }
    let physical_type_matches = match kind {
        LoweredParamKind::Typed(kind) => lowered_value_matches(kind, value),
        LoweredParamKind::Erased => true,
    };
    physical_type_matches
        && lowered_param_check(lowered, index)
            .is_none_or(|check| {
                lowered.checked_records.accepts_check(
                    index,
                    lowered.params.len(),
                    value,
                    check,
                    lowered.param_type_ids.get(index).copied().flatten(),
                    program,
                )
            })
}

fn lowered_map_argument(kind: LoweredParamKind, value: &LoweredValue) -> std::borrow::Cow<'_, LoweredValue> {
    if kind == LoweredParamKind::Typed(LoweredType::Map) && is_string_keyed_record(value) {
        std::borrow::Cow::Owned(published_map(value.clone()))
    } else {
        std::borrow::Cow::Borrowed(value)
    }
}

fn lowered_param_type_name(
    lowered: &FunctionHeader,
    index: usize,
    kind: LoweredParamKind,
) -> &str {
    lowered_param_check(lowered, index).map_or_else(
        || match kind {
            LoweredParamKind::Typed(kind) => lowered_type_name(kind),
            LoweredParamKind::Erased => "generic value",
        },
        |check| &check.name,
    )
}

fn lowered_param_value_from_runtime(
    value: &Value,
    kind: LoweredParamKind,
) -> Option<LoweredValue> {
    match kind {
        LoweredParamKind::Typed(kind) => lowered_value_from_runtime(value, kind),
        LoweredParamKind::Erased => lowered_value_from_runtime_any(value),
    }
}

/// Native parameter slots retain omission independently of a supplied null.
/// Optional accessors see an omitted slot as absent; required accesses are
/// reached only after static signature binding has supplied those slots.
struct NativeArgumentValues(Vec<Option<LoweredValue>>);

impl NativeArgumentValues {
    fn new(values: Vec<Option<LoweredValue>>) -> Self {
        Self(values)
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    fn get(&self, index: usize) -> Option<&LoweredValue> {
        self.0.get(index).and_then(Option::as_ref)
    }
    fn first(&self) -> Option<&LoweredValue> {
        self.get(0)
    }
    fn pop(&mut self) -> Option<LoweredValue> {
        self.0.pop().flatten()
    }
    fn truncate(&mut self, len: usize) {
        self.0.truncate(len);
    }
    fn remove(&mut self, index: usize) -> LoweredValue {
        self.0
            .remove(index)
            .expect("required native argument was not supplied")
    }
}

impl std::ops::Index<usize> for NativeArgumentValues {
    type Output = LoweredValue;
    fn index(&self, index: usize) -> &Self::Output {
        self.0[index]
            .as_ref()
            .expect("required native argument was not supplied")
    }
}

impl NativeArgumentValues {
    /// The arguments as runtime values for the typed host primitives; a path
    /// is resolved against the script's working directory first, and an
    /// omitted parameter stays `None`.
    fn into_host_values(
        self,
        evaluator: &Evaluator,
        span: Span,
    ) -> Result<Vec<Option<Value>>, RuntimeError> {
        self.0
            .into_iter()
            .map(|value| match value {
                Some(LoweredValue::Path(path)) => {
                    path_value_from_pathbuf(evaluator.host_path(&path))
                        .map(|path| Some(Value::Path(path)))
                        .map_err(|error| error.with_span(span))
                }
                other => Ok(other.map(LoweredValue::into_value)),
            })
            .collect()
    }
}

impl Evaluator {
    // Reading the descriptor directly keeps every stdin operation on one cursor.
    // Polling gives the evaluator a checkpoint even when a signal is delivered
    // to another thread and therefore cannot interrupt this thread's read.
    fn service_stdin_signal(&mut self, span: Span) -> Result<(), RuntimeError> {
        self.service_pending_signal(span)?;
        self.blocking_wait_abort(span)
    }

    fn read_stdin_chunk(
        &mut self,
        data: &mut [u8],
        operation: &str,
        span: Span,
    ) -> Result<usize, RuntimeError> {
        crate::startup_stdio::check(0)
            .map_err(|error| RuntimeError::host(operation, &error).with_span(span))?;
        let stdin = rustix::stdio::stdin();
        let slice = crate::modules::unix::poll::fifo_poll_slice(stdin.as_fd()).unwrap_or(Duration::MAX);
        let since = Instant::now();
        loop {
            let timeout = revent::Timespec::try_from(self.idle_wait(since).min(slice)).expect("an idle wait fits Timespec");
            let mut pollfds = [revent::PollFd::from_borrowed_fd(
                stdin.as_fd(),
                revent::PollFlags::IN,
            )];
            match revent::poll(&mut pollfds, Some(&timeout)) {
                Ok(0) if crate::modules::unix::poll::fifo_readiness_missed_by_poll(stdin.as_fd()).is_some() => {}
                Ok(0) | Err(rustix::io::Errno::INTR) => {
                    self.service_stdin_signal(span)?;
                    continue;
                }
                Ok(_) => {}
                Err(error) => {
                    return Err(RuntimeError::host(operation, &std::io::Error::from(error))
                        .with_span(span));
                }
            }
            match rustix::io::read(rustix::stdio::stdin(), &mut *data) {
                Ok(count) => return Ok(count),
                Err(rustix::io::Errno::INTR) => {
                    self.service_stdin_signal(span)?;
                }
                Err(error) => {
                    return Err(RuntimeError::host(operation, &std::io::Error::from(error))
                        .with_span(span));
                }
            }
        }
    }

    fn read_stdin_all(
        &mut self,
        operation: &str,
        span: Span,
    ) -> Result<Vec<u8>, RuntimeError> {
        let mut data = Vec::new();
        let mut chunk = [0; 8192];
        loop {
            let count = self.read_stdin_chunk(&mut chunk, operation, span)?;
            if count == 0 {
                return Ok(data);
            }
            data.extend_from_slice(&chunk[..count]);
        }
    }

    fn read_stdin_line_bytes(
        &mut self,
        operation: &str,
        span: Span,
    ) -> Result<Vec<u8>, RuntimeError> {
        let mut data = Vec::new();
        let mut byte = [0];
        loop {
            if self.read_stdin_chunk(&mut byte, operation, span)? == 0 {
                return Ok(data);
            }
            if byte[0] == b'\n' {
                if data.last() == Some(&b'\r') {
                    data.pop();
                }
                return Ok(data);
            }
            data.push(byte[0]);
        }
    }

    /// Dispatches the typed process, terminal, session, and socket primitives
    /// of `modules::process::prims`, `modules::unix::tty`,
    /// `modules::unix::sessions`, and `modules::linux::net_prims`.
    fn eval_host_primitive(
        &mut self,
        op: RuntimeOp,
        values: NativeArgumentValues,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        if matches!(op, RuntimeOp::UnixRedirectFd | RuntimeOp::UnixDupFd) {
            let index = if op == RuntimeOp::UnixDupFd { 1 } else { 0 };
            let fd = lowered_int_arg(values.get(index).cloned(), "unix descriptor target", span)?;
            let flushed = match fd {
                1 => self.flush_stdout_checked(span),
                2 => self.flush_stderr_checked(span),
                _ => Ok(()),
            };
            if let Err(error) = flushed {
                return Ok(lowered_result_err_value(error));
            }
        }
        let values = values.into_host_values(self, span)?;
        if linux_module::storage::handles(op) {
            return lowered_module_result_value(self.linux_storage_call(op, &values, span), span);
        }
        if linux_module::net_prim_fakeable(op)
            && let Some(result) = self.linux_netlink_fake_call(op, &values, span)
        {
            return lowered_module_result_value(result, span);
        }
        let args = process_module::Args::new(op, &values, span);
        let result = if linux_module::is_net_prim(op) {
            linux_module::net_prim_call(op, &values, span)
        } else if process_module::is_prim(op) {
            process_module::prim_call(op, &args)
        } else if linux_module::is_prim(op) {
            linux_module::prim_call(op, &args)
        } else {
            unix_module::prim_call(op, &args)
        };
        lowered_module_result_value(result, span)
    }

    /// Writes the buffered stdout to the host descriptor and reports the first
    /// failure with its errno. Nothing is written when output is captured or
    /// owned by an embedding host.
    fn flush_stdout_checked(&mut self, span: Span) -> Result<(), RuntimeError> {
        if !self.shared_stdio || self.capture_process_output || self.stdout.is_empty() {
            return Ok(());
        }
        let bytes = std::mem::take(&mut self.stdout);
        crate::startup_stdio::check(1)
            .map_err(|error| RuntimeError::host("io-flush-stdout", &error).with_span(span))?;
        let mut offset = 0;
        while offset < bytes.len() {
            // A raw write, not `std::io::stdout`, which reports a closed
            // descriptor as success.
            match rustix::io::write(rustix::stdio::stdout(), &bytes[offset..]) {
                Ok(0) => {
                    return Err(RuntimeError::host(
                        "io-flush-stdout",
                        &std::io::Error::from(std::io::ErrorKind::WriteZero),
                    )
                    .with_span(span));
                }
                Ok(written) => offset += written,
                Err(rustix::io::Errno::INTR) => {}
                Err(rustix::io::Errno::AGAIN) => std::thread::sleep(Duration::from_millis(1)),
                Err(error) => {
                    return Err(RuntimeError::host("io-flush-stdout", &error).with_span(span));
                }
            }
        }
        Ok(())
    }

    /// Captured stderr belongs to its output sink; only shared host output is
    /// drained here, so a prompt can become visible before reading stdin.
    fn flush_stderr_checked(&mut self, span: Span) -> Result<(), RuntimeError> {
        if !self.shared_stdio || self.capture_process_output || self.stderr.is_empty() {
            return Ok(());
        }
        let bytes = std::mem::take(&mut self.stderr);
        crate::startup_stdio::check(2)
            .map_err(|error| RuntimeError::host("io-flush-stderr", &error).with_span(span))?;
        let mut offset = 0;
        while offset < bytes.len() {
            match rustix::io::write(rustix::stdio::stderr(), &bytes[offset..]) {
                Ok(0) => {
                    return Err(RuntimeError::host(
                        "io-flush-stderr",
                        &std::io::Error::from(std::io::ErrorKind::WriteZero),
                    ).with_span(span));
                }
                Ok(written) => offset += written,
                Err(rustix::io::Errno::INTR) => {}
                Err(rustix::io::Errno::AGAIN) => std::thread::sleep(Duration::from_millis(1)),
                Err(error) => {
                    return Err(RuntimeError::host("io-flush-stderr", &error).with_span(span));
                }
            }
        }
        Ok(())
    }

    fn lowered_materialized_stream_result(
        &mut self,
        result: Result<StreamValue, RuntimeError>,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let mut stream = match result {
            Ok(stream) => stream,
            Err(error) => return Ok(lowered_result_err_value(error)),
        };
        self.register_returned_stream(&mut stream, span)?;
        let values = self.collect_stream_values(stream, span)?;
        lowered_runtime_value(Value::ok(Value::stream(StreamValue::from_values(values))), span)
    }

    fn collect_lowered_stream_values(
        &mut self,
        mut stream: StreamValue,
        span: Span,
    ) -> Result<Vec<LoweredValue>, RuntimeError> {
        // Materialize pre-collected items first, then drain live items.
        // This avoids a separate intermediate Vec<Value> by converting each
        // item to LoweredValue as it arrives.
        let mut lowered: Vec<LoweredValue> = std::mem::take(&mut stream.items)
            .into_iter()
            .map(|item| item.value)
            .filter_map(|v| lowered_value_from_runtime_any(&v))
            .collect();
        if stream.source.is_some() || stream.script().is_some() {
            while let Some(value) = self.stream_next(&mut stream, span)? {
                let Some(item) = lowered_value_from_runtime_any(&value) else {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!("stream produced unsupported {}", value.type_name()),
                    )
                    .with_span(span));
                };
                lowered.push(item);
                if lowered.len() & 1023 == 0 {
                    self.stage_checkpoint(span)?;
                }
            }
        }
        Ok(lowered)
    }

    fn clone_shared_items(&mut self, items: &[LoweredValue], span: Span) -> Result<Vec<LoweredValue>, RuntimeError> {
        let mut cloned = Vec::with_capacity(items.len());
        for (index, chunk) in items.chunks(4096).enumerate() {
            if index != 0 {
                self.stage_checkpoint(span)?;
            }
            cloned.extend_from_slice(chunk);
        }
        Ok(cloned)
    }

    fn lowered_list_iteration_items(
        &mut self,
        value: LoweredValue,
        span: Span,
        message: &'static str,
    ) -> Result<LoweredListItems, RuntimeError> {
        match value.materialize_list() {
            LoweredValue::List(items) => Ok(LoweredListItems::Owned(items.into_iter())),
            LoweredValue::SharedList(items) => Ok(LoweredListItems::Shared { items, position: 0 }),
            LoweredValue::DenseList(items) => Ok(LoweredListItems::Dense { items, position: 0 }),
            LoweredValue::Stream(stream) => self
                .collect_lowered_stream_values(*stream, span)
                .map(|items| LoweredListItems::Owned(items.into_iter())),
            // A set is iterated as its elements in key order.
            LoweredValue::Set(elements) => Ok(LoweredListItems::Owned(super::set::lowered_set_items(&elements).into_iter())),
            LoweredValue::ResultOk(value) => self.lowered_list_iteration_items(*value, span, message),
            LoweredValue::ResultErr(value) => Err(runtime_error_from_value(*value, span)),
            _ => Err(RuntimeError::new("type-error", message).with_span(span)),
        }
    }

    fn lowered_list_items(
        &mut self,
        value: LoweredValue,
        span: Span,
        message: &'static str,
    ) -> Result<Vec<LoweredValue>, RuntimeError> {
        match self.lowered_list_iteration_items(value, span, message)? {
            LoweredListItems::Owned(items) => Ok(items.collect()),
            LoweredListItems::Shared { items, .. } => match Arc::try_unwrap(items) {
                Ok(items) => Ok(items),
                Err(items) => self.clone_shared_items(&items, span),
            },
            LoweredListItems::Dense { items, .. } => Ok(items.to_values()),
        }
    }

    fn lowered_pipeline_input_items(
        &mut self,
        value: LoweredValue,
        span: Span,
    ) -> Result<Vec<LoweredValue>, RuntimeError> {
        let value = lowered_pipeline_input(value, span)?;
        self.lowered_list_items(value, span, "pipeline input expected List")
    }

    fn push_lowered_fs_root(&mut self, root: FsRootHandle) -> LoweredValue {
        let id = self.push_host_capability(super::HostCapability::Root(Box::new(root)));
        LoweredValue::FsRoot(super::FsRootValue {
            id,
            owner: self.resource_owner.clone(),
        })
    }

    fn lowered_create_temp_file_root(&mut self, span: Span) -> Result<LoweredValue, RuntimeError> {
        let root = new_temp_fs_root("fs-temp-file", span)?;
        root.root()
            .create("file")
            .and_then(|mut file| file.flush())
            .map_err(|error| RuntimeError::host("fs-temp-file", &error).with_span(span))?;
        let root = self.push_lowered_fs_root(root);
        let path = PathValue::new(b"file".to_vec()).map_err(|error| error.with_span(span))?;
        Ok(LoweredValue::Record(Arc::new(BTreeMap::from([
            (Arc::from("root"), root),
            (Arc::from("path"), LoweredValue::Path(path)),
        ]))))
    }

    fn lowered_project_root(
        &mut self,
        kind: &str,
        qualifier: &str,
        organization: &str,
        application: &str,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let dirs = ProjectDirs::from(qualifier, organization, application).ok_or_else(|| {
            RuntimeError::new("fs-dir", "project directories are unavailable").with_span(span)
        })?;
        let path = match kind {
            "cache" => dirs.cache_dir(),
            "config" => dirs.config_dir(),
            "data" => dirs.data_dir(),
            "data_local" => dirs.data_local_dir(),
            "runtime" => dirs.runtime_dir().ok_or_else(|| {
                RuntimeError::new("fs-dir", "runtime directory is unavailable").with_span(span)
            })?,
            "state" => dirs.state_dir().ok_or_else(|| {
                RuntimeError::new("fs-dir", "state directory is unavailable").with_span(span)
            })?,
            _ => {
                return Err(RuntimeError::new(
                    "fs-dir",
                    format!("unknown project directory kind `{kind}`"),
                )
                .with_span(span));
            }
        };
        std::fs::create_dir_all(path)
            .map_err(|error| directory_error("create", path, error, span))?;
        let root = Root::open(path)
            .map_err(|error| directory_error("open", path, error, span))?;
        Ok(self.push_lowered_fs_root(FsRootHandle::Dir(root)))
    }

    fn lowered_user_root(&mut self, kind: &str, span: Span) -> Result<LoweredValue, RuntimeError> {
        let dirs = UserDirs::new().ok_or_else(|| {
            RuntimeError::new("fs-dir", "user directories are unavailable").with_span(span)
        })?;
        let path = match kind {
            "home" => Some(dirs.home_dir()),
            "audio" => dirs.audio_dir(),
            "desktop" => dirs.desktop_dir(),
            "documents" => dirs.document_dir(),
            "downloads" => dirs.download_dir(),
            "fonts" => dirs.font_dir(),
            "pictures" => dirs.picture_dir(),
            "public" => dirs.public_dir(),
            "templates" => dirs.template_dir(),
            "videos" => dirs.video_dir(),
            _ => {
                return Err(RuntimeError::new(
                    "fs-dir",
                    format!("unknown user directory kind `{kind}`"),
                )
                .with_span(span));
            }
        }
        .ok_or_else(|| {
            RuntimeError::new("fs-dir", "user directory is unavailable").with_span(span)
        })?;
        let root = Root::open(path)
            .map_err(|error| directory_error("open", path, error, span))?;
        Ok(self.push_lowered_fs_root(FsRootHandle::Dir(root)))
    }

    fn eval_lowered_process_kill_values(
        &mut self,
        mut values: NativeArgumentValues,
        span: Span,
    ) -> Result<(LoweredValue, bool), RuntimeError> {
        let signal = lowered_str_arg_owned(values.pop(), "TERM", "process.kill", span)?;
        let pid = lowered_int_arg(values.pop(), "process.kill", span)?;
        let mut queued_self_hook = false;
        let result = self.process_kill(pid, &signal, span, &mut queued_self_hook);
        Ok((lowered_module_result_value(result, span)?, queued_self_hook))
    }

    #[cfg(feature = "native-tests")]
    fn observe_impact_operation(&self, op: RuntimeOp) {
        use crate::modules::signature::{NativeEffectRule, native_static_operation_effect_rule};
        if self.coverage.as_ref().is_none_or(|coverage| coverage.shared.impact.is_none()) {
            return;
        }
        // A recorded file operand does not account for mount state, capacity or process-wide settings.
        if matches!(op, RuntimeOp::FsCwd | RuntimeOp::FsRead | RuntimeOp::FsReadText
            | RuntimeOp::FsReadLines | RuntimeOp::FsReadPrefix | RuntimeOp::FsStat
            | RuntimeOp::FsMetadata | RuntimeOp::FsExists | RuntimeOp::FsIsFile
            | RuntimeOp::FsIsDir | RuntimeOp::FsIsSymlink) {
            return;
        }
        if !matches!(native_static_operation_effect_rule(op), Some(NativeEffectRule::Uniform { effects: [], .. })) {
            self.invalidate_impact_paths();
        }
    }

    fn lowered_cli_schema(&self, value: LoweredValue, operation: &str, span: Span) -> Result<RecordMap, RuntimeError> {
        let schema = lowered_record_runtime_arg(value, operation, span)?;
        // GNU parsing consults POSIXLY_CORRECT and XSH_EXECUTION_PHRASE outside the evaluator.
        #[cfg(feature = "native-tests")]
        if schema.contains_key("gnu") {
            self.invalidate_impact_paths();
        }
        Ok(schema)
    }

    define_lowered_module_op_authority! {
        fn eval_lowered_module_call_values(
            &mut self,
            op: RuntimeOp,
            mut values: NativeArgumentValues,
            span: Span,
            cli_plan: Option<&crate::modules::cli::CliDescriptorPlan>,
        ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError>;
        prelude {
            #[cfg(feature = "native-tests")]
            self.observe_impact_operation(op);
            if process_module::is_prim(op)
                || unix_module::is_prim(op)
                || linux_module::is_prim(op)
                || linux_module::is_net_prim(op)
                || linux_module::storage::handles(op)
            {
                return Ok(ControlFlow::Continue(
                    self.eval_host_primitive(op, values, span)?,
                ));
            }
        }
        pre_unix_rows {
            callable; RuntimeOp::CpuCount if values.is_empty() => {
                LoweredValue::Int(crate::modules::cpu::count())
            }
            callable; RuntimeOp::AppletHashPassword if values.len() == 2 => {
                let algorithm =
                    lowered_str_arg_owned(values.pop(), "", "applet.hash_password", span)?;
                let password =
                    lowered_str_arg_owned(values.pop(), "", "applet.hash_password", span)?;
                match auth_module::hash_password(&password, &algorithm) {
                    Ok(hash) => lowered_result_ok(LoweredValue::Str(hash.into())),
                    Err(message) => lowered_result_err_value(
                        RuntimeError::new("applet-hash-password", message).with_span(span),
                    ),
                }
            }
            callable; RuntimeOp::AppletVerifyPassword if values.len() == 2 => {
                let hash = lowered_str_arg_owned(values.pop(), "", "applet.verify_password", span)?;
                let password =
                    lowered_str_arg_owned(values.pop(), "", "applet.verify_password", span)?;
                LoweredValue::Bool(auth_module::verify_password(&password, &hash))
            }
            callable; RuntimeOp::AppletCurrentEuid if values.is_empty() => {
                LoweredValue::Int(rustix::process::geteuid().as_raw() as i64)
            }
            callable; RuntimeOp::AppletTestHost if values.is_empty() => {
                LoweredValue::Bool(cfg!(feature = "native-tests"))
            }
            callable; RuntimeOp::AppletCurrentExe if values.is_empty() => match std::env::current_exe() {
                Ok(path) => match path_value_from_pathbuf(path) {
                    Ok(path) => lowered_result_ok(LoweredValue::Path(path)),
                    Err(error) => lowered_result_err_value(error.with_span(span)),
                },
                Err(error) => lowered_result_err_value(
                    RuntimeError::host("applet.current_exe", &error).with_span(span),
                ),
            },
            callable; RuntimeOp::AppletLoginSession if values.len() == 3 => {
                let host = lowered_str_arg_owned(values.pop(), "", "applet.login_session", span)?;
                let preserve_env =
                    lowered_bool_arg_or(values.pop(), false, "applet.login_session", span)?;
                let record = lowered_record_arg(values.pop(), "applet.login_session", span)?;
                let home = self.host_path(&record_path(&record, "home", span)?);
                let user = lowered_session_user_record(record, home, span)?;
                match auth_module::login_session(&user, preserve_env, &host) {
                    Ok(code) => lowered_result_ok(LoweredValue::Int(i64::from(code))),
                    Err(error) => lowered_result_err_value(
                        RuntimeError::host("applet.login_session", &error).with_span(span),
                    ),
                }
            }
            callable; RuntimeOp::AppletSuSession if values.len() == 6 => return self.eval_lowered_applet_su_session_values(values, span),
            callable; RuntimeOp::AppletSuloginSession if values.len() == 1 => {
                let record = lowered_record_arg(values.pop(), "applet.sulogin_session", span)?;
                let home = self.host_path(&record_path(&record, "home", span)?);
                let user = lowered_session_user_record(record, home, span)?;
                match auth_module::sulogin_session(&user) {
                    Ok(code) => lowered_result_ok(LoweredValue::Int(i64::from(code))),
                    Err(error) => lowered_result_err_value(
                        RuntimeError::host("applet.sulogin_session", &error).with_span(span),
                    ),
                }
            }
            callable; RuntimeOp::ArchiveList if (2..=7).contains(&values.len()) => self.eval_lowered_archive_list(values, span)?,
            callable; RuntimeOp::FsRootCommand if (3..=17).contains(&values.len()) => self.eval_lowered_fs_root_command(values, span)?,
            callable; RuntimeOp::FsRootExtract if (4..=15).contains(&values.len()) => self.eval_lowered_fs_root_extract(values, span)?,
            callable; RuntimeOp::ArchiveExtract if (3..=14).contains(&values.len()) => self.eval_lowered_archive_extract(values, span)?,
            callable; RuntimeOp::ArchiveCreate if (4..=7).contains(&values.len()) => self.eval_lowered_archive_create(values, span)?,
            callable; RuntimeOp::ArchiveCompress if (2..=5).contains(&values.len()) => self.eval_lowered_archive_compress(values, span)?,
            callable; RuntimeOp::ArchiveDecompress if (2..=4).contains(&values.len()) => self.eval_lowered_archive_decompress(values, span)?,
            callable; RuntimeOp::ArchiveDecompressBytes if (1..=3).contains(&values.len()) => self.eval_lowered_archive_decompress_bytes(values, span)?,
            callable; RuntimeOp::CliParse if values.len() == 2 || values.len() == 3 => {
                let command = lowered_str_arg_owned(
                    values.get(2).cloned(),
                    &self.command_name,
                    "cli.parse",
                    span,
                )?;
                let schema = self.lowered_cli_schema(values.remove(1), "cli.parse", span)?;
                let argv = lowered_str_list_runtime_arg(values.remove(0), "cli.parse", span)?;
                lowered_module_result_value(
                    cli_module::parse_cli(argv, schema, &command, span, cli_plan),
                    span,
                )?
            }
            callable; RuntimeOp::CliApplet if values.len() == 2 || values.len() == 3 => {
                let command = lowered_str_arg_owned(
                    values.get(2).cloned(),
                    &self.command_name,
                    "cli.applet",
                    span,
                )?;
                let schema = self.lowered_cli_schema(values.remove(1), "cli.applet", span)?;
                let argv = lowered_str_list_runtime_arg(values.remove(0), "cli.applet", span)?;
                lowered_module_result_value(
                    cli_module::parse_cli_applet(argv, schema, &command, span, cli_plan),
                    span,
                )?
            }
            callable; RuntimeOp::CliParseFull if (2..=4).contains(&values.len()) => {
                let command = lowered_str_arg_owned(
                    values.get(3).cloned(),
                    &self.command_name,
                    "cli.parse_full",
                    span,
                )?;
                let env = match values.get(2).cloned() {
                    Some(value) => lowered_record_runtime_arg(value, "cli.parse_full", span)?,
                    None => RecordMap::new(),
                };
                let schema = self.lowered_cli_schema(values.remove(1), "cli.parse_full", span)?;
                let argv = lowered_str_list_runtime_arg(values.remove(0), "cli.parse_full", span)?;
                lowered_module_result_value(
                    cli_module::parse_cli_full(argv, schema, env, &command, span, cli_plan),
                    span,
                )?
            }
            callable; RuntimeOp::CliCommands
                if values.len() == 2 || values.len() == 3 || values.len() == 4 =>
            return self.eval_lowered_cli_commands_values(values, span, cli_plan),
            callable; RuntimeOp::CliTokens if values.len() == 1 || values.len() == 2 => {
                let value_flags = match values.get(1).cloned() {
                    Some(value) => lowered_str_list_runtime_arg(value, "cli.tokens", span)?,
                    None => Vec::new(),
                };
                let argv = lowered_str_list_runtime_arg(values.remove(0), "cli.tokens", span)?;
                lowered_module_result_value(
                    cli_module::tokenize_flags(argv, value_flags, span),
                    span,
                )?
            }
            callable; RuntimeOp::CliUsage if values.len() == 1 || values.len() == 2 => {
                let command =
                    lowered_str_arg_owned(values.get(1).cloned(), "command", "cli.usage", span)?;
                let schema = lowered_record_runtime_arg(values.remove(0), "cli.usage", span)?;
                lowered_runtime_value(cli_module::render_usage(schema, command, span)?, span)?
            }
            callable; RuntimeOp::DiffUnified if values.len() == 2 || values.len() == 3 => {
                let context = match values.get(2).cloned() {
                    Some(value) => lowered_int_arg(Some(value), "diff.unified", span)?,
                    None => 3,
                };
                let modified = lowered_path_arg(values.remove(1), "diff.unified", span)?;
                let original = lowered_path_arg(values.remove(0), "diff.unified", span)?;
                match diff_module::unified(
                    self.host_path(&original),
                    self.host_path(&modified),
                    context,
                    span,
                ) {
                    Ok(value) => lowered_runtime_value(value, span)?,
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::ElfInspect if values.len() == 1 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "elf.inspect",
                    span,
                )?;
                match elf_module::inspect_path(&self.host_path(&path), span) {
                    Ok(info) => lowered_result_ok(lowered_elf_info_value(path, info)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::DnsLookup if (1..=4).contains(&values.len()) => return self.eval_lowered_dns_lookup_values(values, span),
            callable; RuntimeOp::DnsResolveHost if values.len() == 1 || values.len() == 2 => return self.eval_lowered_dns_resolve_host_values(values, span),
            callable; RuntimeOp::DnsReverse if values.len() == 1 => {
                let addr = lowered_str_arg_owned(values.pop(), "", "dns.reverse", span)?;
                let args = RecordMap::from([(Arc::from("addr"), Value::Str(addr.as_str().into()))]);
                if let Some(value) = intercept_test_host_call(self, "dns.reverse", args, span) {
                    lowered_runtime_value(value, span)?
                } else {
                    lowered_runtime_list_result(dns_module::reverse(&addr, span), span)?
                }
            }
            callable; RuntimeOp::DnsNameservers if values.is_empty() => {
                let args = RecordMap::default();
                if let Some(value) = intercept_test_host_call(self, "dns.nameservers", args, span) {
                    lowered_runtime_value(value, span)?
                } else {
                    lowered_runtime_list_result(dns_module::nameservers(span), span)?
                }
            }
            callable; RuntimeOp::FsCwd if values.is_empty() => {
                match path_value_from_pathbuf(self.cwd.clone()) {
                    Ok(path) => lowered_result_ok(LoweredValue::Path(path)),
                    Err(error) => lowered_result_err_value(error.with_span(span)),
                }
            }
            callable; RuntimeOp::FsGitroot if values.is_empty() => {
                match crate::modules::fs::gitroot(self.cwd.clone(), span).and_then(|path| {
                    path_value_from_pathbuf(path).map_err(|error| error.with_span(span))
                }) {
                    Ok(path) => lowered_result_ok(LoweredValue::Path(path)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsTempSibling if values.len() == 1 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.temp_sibling",
                    span,
                )?;
                // The name is found against the host path, and given back on
                // the path as the program spelled it.
                let host = self.host_path(&path);
                match crate::modules::fs::temp_sibling_name(&host, span)
                    .map(|name| {
                        PathBuf::from(OsString::from_vec(path.bytes.clone())).with_file_name(name)
                    })
                    .and_then(|sibling| {
                        path_value_from_pathbuf(sibling).map_err(|error| error.with_span(span))
                    }) {
                    Ok(sibling) => lowered_result_ok(LoweredValue::Path(sibling)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsDirs if (1..=4).contains(&values.len()) => {
                use xsh_registry::signature::{WALK_GITIGNORE_DEFAULT, WALK_HIDDEN_DEFAULT, WALK_STAT_DEFAULT};
                let hidden = lowered_bool_arg_or(values.get(3).cloned(), WALK_HIDDEN_DEFAULT, "fs.dirs", span)?;
                let stat = lowered_bool_arg_or(values.get(2).cloned(), WALK_STAT_DEFAULT, "fs.dirs", span)?;
                let gitignore = lowered_bool_arg_or(values.get(1).cloned(), WALK_GITIGNORE_DEFAULT, "fs.dirs", span)?;
                let path = lowered_path_arg(values.remove(0), "fs.dirs", span)?;
                self.lowered_materialized_stream_result(
                    fs_module::walk_filesystem(
                        self.host_path(&path),
                        gitignore,
                        stat,
                        hidden,
                        fs_module::WalkEmit::Dirs,
                        Vec::new(),
                        None,
                        span,
                    ),
                    span,
                )?
            }
            callable; RuntimeOp::FsChildren if (1..=3).contains(&values.len()) => {
                let operation = "fs.children";
                let ordered = lowered_bool_arg_or(values.get(2).cloned(), true, operation, span)?;
                let stat = lowered_bool_arg_or(values.get(1).cloned(), true, operation, span)?;
                let path = lowered_path_arg(values.remove(0), operation, span)?;
                lowered_runtime_stream_result(
                    fs_module::list_filesystem(self.host_path(&path), stat, ordered, span),
                    span,
                )?
            }
            callable; RuntimeOp::FsScan if (1..=2).contains(&values.len()) => {
                let operation = "fs.scan";
                let exclude = match values.get(1).cloned() {
                    Some(value) => lowered_path_list_arg(value, operation, span)?
                        .iter()
                        .map(pathbuf_from_path_value)
                        .collect(),
                    None => Vec::new(),
                };
                let path = lowered_path_arg(values.remove(0), operation, span)?;
                match fs_module::scan_filesystem(&self.host_path(&path), exclude, span) {
                    Ok(nodes) => lowered_result_ok(lowered_value_from_runtime_any(&nodes).ok_or_else(|| {
                        RuntimeError::new("type-error", "fs.scan produced an unsupported value").with_span(span)
                    })?),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsRemoveScanned if values.len() == 2 => {
                let operation = "fs.remove_scanned";
                let nodes = lowered_int_list_arg(values.get(1).cloned(), operation, span)?;
                let LoweredValue::FsTree(tree) = &values[0] else {
                    return Err(RuntimeError::new("type-error", "fs.remove_scanned expected FsTree").with_span(span));
                };
                match fs_module::remove_scanned(tree, &nodes, span) {
                    Ok(removed) => lowered_result_ok(lowered_value_from_runtime_any(&removed).ok_or_else(|| {
                        RuntimeError::new("type-error", "fs.remove_scanned produced an unsupported value").with_span(span)
                    })?),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsDiscover if (2..=10).contains(&values.len()) => {
                let operation = "fs.discover";
                let one_file_system =
                    lowered_bool_arg_or(values.get(4).cloned(), true, operation, span)?;
                let patterns = |index: usize| match values.get(index).cloned() {
                    Some(value) => lowered_str_list_runtime_arg(value, operation, span),
                    None => Ok(Vec::new()),
                };
                let (names, skip, keep) = (patterns(1)?, patterns(2)?, patterns(3)?);
                let ignore_files = lowered_bool_arg_or(values.get(5).cloned(), false, operation, span)?;
                let gitignore = lowered_bool_arg_or(values.get(6).cloned(), false, operation, span)?;
                let hidden = lowered_bool_arg_or(values.get(7).cloned(), true, operation, span)?;
                let exclude_dirs = patterns(8)?;
                let pattern = lowered_str_arg_owned(values.get(9).cloned(), "", operation, span)?;
                let path = lowered_path_arg(values.remove(0), operation, span)?;
                let search = fs_module::Search {
                    root: self.host_path(&path), names, skip, keep, one_file_system,
                    ignore_files, gitignore, hidden, exclude_dirs, pattern,
                };
                match fs_module::discover_filesystem(&search, span) {
                    Ok(found) => lowered_result_ok(lowered_value_from_runtime_any(&found).ok_or_else(|| {
                        RuntimeError::new("type-error", "fs.discover produced an unsupported value").with_span(span)
                    })?),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsTreeIsStale if (3..=4).contains(&values.len()) => {
                let operation = "fs.tree_is_stale";
                let before_ns = lowered_int_arg(values.get(1).cloned(), operation, span)?;
                let uid = lowered_int_arg(values.get(2).cloned(), operation, span)?;
                let without = match values.get(3).cloned() {
                    Some(value) => lowered_str_list_runtime_arg(value, operation, span)?,
                    None => Vec::new(),
                };
                let path = lowered_path_arg(values.remove(0), operation, span)?;
                match fs_module::tree_is_stale(&self.host_path(&path), before_ns, uid, &without, span) {
                    Ok(stale) => lowered_result_ok(LoweredValue::Bool(stale)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsMetadata if values.len() == 1 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.metadata",
                    span,
                )?;
                match fs_module::metadata(self.host_path(&path), span) {
                    Ok(record) => match lowered_value_from_runtime_any(&record) {
                        Some(value) => lowered_result_ok(value),
                        None => {
                            return Err(RuntimeError::new(
                                "type-error",
                                format!("fs.metadata produced unsupported {}", record.type_name()),
                            )
                            .with_span(span));
                        }
                    },
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsFilesystemStats if values.len() == 1 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.filesystem_stats",
                    span,
                )?;
                match fs_module::filesystem_stats(&self.host_path(&path), span) {
                    Ok(stats) => lowered_result_ok(lowered_filesystem_stats_record(stats)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsWatch if values.len() == 3 => {
                let timeout = lowered_duration_arg(values.pop(), "fs.watch", span)?;
                let paths = |value| {
                    lowered_path_list_arg(value, "fs.watch", span)
                        .map(|items| items.iter().map(|item| self.host_path(item)).collect())
                };
                lowered_runtime_stream_result(fs_module::watch::open(
                    paths(values.remove(0))?,
                    paths(values.remove(0))?,
                    std::time::Duration::from_millis(timeout.millis),
                    span,
                ), span)?
            }
            callable; RuntimeOp::FsMounts if values.is_empty() => {
                lowered_runtime_stream_result(fs_module::mounts(span), span)?
            }
            callable; RuntimeOp::FsMountFor if values.len() == 1 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.mount_for",
                    span,
                )?;
                match fs_module::mount_for(&self.host_path(&path), span) {
                    Ok(mount) => lowered_result_ok(lowered_fs_mount_record(mount)?),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsDu | RuntimeOp::PathResolve | RuntimeOp::PathResolveLenient | RuntimeOp::FsReadlink
                | RuntimeOp::FsReadLines | RuntimeOp::FsStreamLines | RuntimeOp::FsBytesLines
                | RuntimeOp::FsRemoveDir | RuntimeOp::FsUnlink if values.len() == 1 =>
            {
                self.eval_lowered_path_host_call(op, values, span)?
            }
            callable; RuntimeOp::FsGlob | RuntimeOp::FsRglob | RuntimeOp::FsWriteLines
                | RuntimeOp::FsTouchFrom | RuntimeOp::FsReadPrefix if values.len() == 2 =>
            {
                self.eval_lowered_path_host_call(op, values, span)?
            }
            callable; RuntimeOp::FsTouch if values.len() == 1 || values.len() == 2 => {
                self.eval_lowered_path_host_call(op, values, span)?
            }
            callable; RuntimeOp::FsRead if values.len() == 1 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.read_bytes",
                    span,
                )?;
                match read_host_path_bytes(&self.host_path(&path), span) {
                    Ok(bytes) => lowered_result_ok(LoweredValue::Bytes(bytes.into())),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsReadText if values.len() == 1 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.read_text",
                    span,
                )?;
                match read_host_path_text(&self.host_path(&path), span) {
                    Ok(text) => lowered_result_ok(LoweredValue::Str(text.into())),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsWrite if values.len() == 2 => {
                let data = lowered_bytes_or_str_owned(
                    values.pop().expect("checked value length"),
                    "fs.write",
                    span,
                )?;
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.write",
                    span,
                )?;
                lowered_unit_result(fs_module::write_path(self.host_path(&path), &data, span))
            }
            callable; RuntimeOp::FsWrite if values.len() == 3 => {
                let mode = lowered_int_arg(values.pop(), "fs.write", span)?;
                let data = lowered_bytes_or_str_owned(
                    values.pop().expect("checked value length"),
                    "fs.write",
                    span,
                )?;
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.write",
                    span,
                )?;
                lowered_unit_result(fs_module::write_path_with_mode(
                    self.host_path(&path),
                    &data,
                    mode,
                    span,
                ))
            }
            callable; RuntimeOp::FsWriteNew if values.len() == 2 => {
                let data = lowered_bytes_or_str_owned(
                    values.pop().expect("checked value length"),
                    "Path.write_new",
                    span,
                )?;
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "Path.write_new",
                    span,
                )?;
                lowered_unit_result(fs_module::create_path(self.host_path(&path), &data, span))
            }
            callable; RuntimeOp::FsWriteAtomic if (2..=3).contains(&values.len()) => {
                let durability = lowered_durability_arg(values.get(2), "fs.write_atomic", span)?;
                values.truncate(2);
                let data = lowered_bytes_or_str_owned(
                    values.pop().expect("checked value length"),
                    "fs.write_atomic",
                    span,
                )?;
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.write_atomic",
                    span,
                )?;
                lowered_unit_result(fs_module::write_atomic(
                    self.host_path(&path),
                    &data,
                    durability,
                    span,
                ))
            }
            callable; RuntimeOp::FsMkdir if values.len() == 1 || values.len() == 2 => {
                let parents = lowered_bool_arg_or(values.get(1).cloned(), true, "fs.mkdir", span)?;
                let path = lowered_path_arg(values.remove(0), "fs.mkdir", span)?;
                lowered_unit_result(fs_module::mkdir_path(
                    self.host_path(&path),
                    parents,
                    None,
                    span,
                ))
            }
            callable; RuntimeOp::FsRemove if values.len() == 1 || values.len() == 2 => {
                let missing_ok = lowered_bool_arg_or(
                    values.get(1).cloned(),
                    xsh_registry::signature::REMOVE_MISSING_OK_DEFAULT,
                    "fs.remove",
                    span,
                )?;
                let path = lowered_path_arg(values.remove(0), "fs.remove", span)?;
                lowered_unit_result(fs_module::remove_path(
                    self.host_path(&path),
                    missing_ok,
                    span,
                ))
            }
            callable; RuntimeOp::FsExists if values.len() == 1 || values.len() == 2 => {
                let follow_symlinks =
                    lowered_bool_arg_or(values.get(1).cloned(), true, "Path.exists", span)?;
                let path = lowered_path_arg(
                    values.first().cloned().expect("checked value length"),
                    "Path.exists",
                    span,
                )?;
                match fs_module::exists(self.host_path(&path), follow_symlinks, span) {
                    Ok(exists) => lowered_result_ok(LoweredValue::Bool(exists)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsPathKind if values.len() == 1 || values.len() == 2 => {
                let follow_symlinks =
                    lowered_bool_arg_or(values.get(1).cloned(), false, "Path.kind", span)?;
                let path = lowered_path_arg(values.remove(0), "Path.kind", span)?;
                match fs_module::path_kind(&self.host_path(&path), follow_symlinks, span) {
                    Ok(kind) => lowered_result_ok(
                        kind.map_or(LoweredValue::Null, |kind| LoweredValue::Str(kind.into())),
                    ),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsIsDir | RuntimeOp::FsIsFile | RuntimeOp::FsIsSymlink
                if values.len() == 1 =>
            {
                let (operation, kind) = match op {
                    RuntimeOp::FsIsDir => ("Path.is_dir", fs_module::PathKind::Dir),
                    RuntimeOp::FsIsFile => ("Path.is_file", fs_module::PathKind::File),
                    _ => ("Path.is_symlink", fs_module::PathKind::Symlink),
                };
                let path =
                    lowered_path_arg(values.pop().expect("checked value length"), operation, span)?;
                match fs_module::path_is_kind(self.host_path(&path), kind, span) {
                    Ok(found) => lowered_result_ok(LoweredValue::Bool(found)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsExecutable if values.len() == 1 => return self.eval_lowered_fs_executable_values(values, span),
            callable; RuntimeOp::FsWorldWritable if values.len() == 1 => {
                let mode = lowered_int_arg(values.pop(), "fs.world_writable", span)?;
                LoweredValue::Bool(fs_module::mode_world_writable(mode))
            }
            callable; RuntimeOp::FsSticky if values.len() == 1 => {
                let mode = lowered_int_arg(values.pop(), "fs.sticky", span)?;
                LoweredValue::Bool(fs_module::mode_sticky(mode))
            }
            callable; RuntimeOp::FsSetuid if values.len() == 1 => {
                let mode = lowered_int_arg(values.pop(), "fs.setuid", span)?;
                LoweredValue::Bool(fs_module::mode_setuid(mode))
            }
            callable; RuntimeOp::FsSetgid if values.len() == 1 => {
                let mode = lowered_int_arg(values.pop(), "fs.setgid", span)?;
                LoweredValue::Bool(fs_module::mode_setgid(mode))
            }
            callable; RuntimeOp::FsOwnerExecutable if values.len() == 1 => {
                let mode = lowered_int_arg(values.pop(), "fs.owner_executable", span)?;
                LoweredValue::Bool(fs_module::mode_owner_executable(mode))
            }
            callable; RuntimeOp::FsGroupExecutable if values.len() == 1 => {
                let mode = lowered_int_arg(values.pop(), "fs.group_executable", span)?;
                LoweredValue::Bool(fs_module::mode_group_executable(mode))
            }
            callable; RuntimeOp::FsOtherExecutable if values.len() == 1 => {
                let mode = lowered_int_arg(values.pop(), "fs.other_executable", span)?;
                LoweredValue::Bool(fs_module::mode_other_executable(mode))
            }
            callable; RuntimeOp::FsOpenRoot if values.len() == 1 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.open_root",
                    span,
                )?;
                match fs_module::open_root(self.host_path(&path), span) {
                    Ok(dir) => lowered_result_ok(self.push_lowered_fs_root(FsRootHandle::Dir(dir))),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            // The scope's release differs from the method only on a root that
            // is already closed, which it accepts: the body may have closed
            // it. A value that never was this evaluator's root still fails.
            callable; RuntimeOp::FsCloseRoot | RuntimeOp::FsCloseRootIfOpen if values.len() == 1 => return self.eval_lowered_fs_close_root_values(op, values, span),
            callable; RuntimeOp::FsRootPath if values.len() == 1 => {
                let root = values.pop().expect("checked value length");
                match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                    .and_then(|dir| root_path_from_dir(dir, span))
                {
                    Ok(path) => lowered_result_ok(LoweredValue::Path(path)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsRootOpenRoot if values.len() == 2 => {
                let path =
                    lowered_path_arg(values.pop().expect("checked value length"), "fs.root", span)?;
                let root = values.pop().expect("checked value length");
                let rel = pathbuf_from_path_value(&path);
                match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                    .and_then(|dir| fs_module::rooted_open_root(dir, &rel, span))
                {
                    Ok(dir) => lowered_result_ok(self.push_lowered_fs_root(FsRootHandle::Dir(dir))),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsRootChildren if (2..=4).contains(&values.len()) => {
                let max_entries =
                    lowered_int_arg_or(values.get(2).cloned(), 65_536, "fs.root_children", span)?;
                let ordered =
                    lowered_bool_arg_or(values.get(3).cloned(), true, "fs.root_children", span)?;
                let path = lowered_path_arg(
                    values.get(1).cloned().expect("checked value length"),
                    "fs.root_children",
                    span,
                )?;
                let root = values.first().cloned().expect("checked value length");
                let rel = pathbuf_from_path_value(&path);
                match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                    .and_then(|dir| fs_module::rooted_children(dir, &rel, max_entries, ordered, span))
                {
                    Ok(result) => lowered_result_ok(lowered_fs_root_children_result(result, span)?),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsRootRead if values.len() == 2 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.root_read",
                    span,
                )?;
                let root = values.pop().expect("checked value length");
                let rel = pathbuf_from_path_value(&path);
                match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                    .and_then(|dir| fs_module::rooted_read(dir, &rel, span))
                {
                    Ok(bytes) => lowered_result_ok(LoweredValue::Bytes(bytes.into())),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsRootReadResult if values.len() == 2 || values.len() == 3 => return self.eval_lowered_fs_root_read_result_values(values, span),
            callable; RuntimeOp::FsRootReadRegular if values.len() == 2 || values.len() == 3 => return self.eval_lowered_fs_root_read_regular_values(values, span),
            callable; RuntimeOp::FsRootReadChunks if values.len() == 2 => return self.eval_lowered_fs_root_read_chunks_values(values, span),
            callable; RuntimeOp::FsRootFilesystemStats if values.len() == 2 => {
                let path = lowered_path_arg(
                    values.get(1).cloned().expect("checked value length"),
                    "fs.root_filesystem_stats",
                    span,
                )?;
                let root = values.first().cloned().expect("checked value length");
                let rel = pathbuf_from_path_value(&path);
                match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                    .and_then(|dir| fs_module::rooted_filesystem_stats(dir, &rel, span))
                {
                    Ok(result) => lowered_result_ok(lowered_fs_root_filesystem_stats(result)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsRootReadText if values.len() == 2 => return self.eval_lowered_fs_root_read_text_values(values, span),
            callable; RuntimeOp::FsRootWrite if values.len() == 3 => return self.eval_lowered_fs_root_write_values(op, values, span),
            callable; RuntimeOp::FsRootWriteAtomic if (3..=6).contains(&values.len()) => return self.eval_lowered_fs_root_write_values(op, values, span),
            callable; RuntimeOp::FsRootMetadata if values.len() == 2 => return self.eval_lowered_fs_root_metadata_values(values, span),
            callable; RuntimeOp::FsRootStat if (2..=3).contains(&values.len()) => return self.eval_lowered_fs_root_stat_values(values, span),
            callable; RuntimeOp::FsRootExists if values.len() == 2 || values.len() == 3 => {
                let follow_symlinks =
                    lowered_bool_arg_or(values.get(2).cloned(), true, "fs.root_exists", span)?;
                let path = lowered_path_arg(
                    values.remove(1),
                    "fs.root_exists",
                    span,
                )?;
                let root = values.remove(0);
                let rel = pathbuf_from_path_value(&path);
                match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                    .and_then(|dir| fs_module::rooted_exists(dir, &rel, follow_symlinks, span))
                {
                    Ok(exists) => lowered_result_ok(LoweredValue::Bool(exists)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsRootMkdir if (2..=4).contains(&values.len()) => {
                let mode = values
                    .get(2)
                    .cloned()
                    .map(|mode| lowered_int_arg(Some(mode), "fs.root_mkdir", span))
                    .transpose()?;
                let parents =
                    lowered_bool_arg_or(values.get(3).cloned(), false, "fs.root_mkdir", span)?;
                let path = lowered_path_arg(
                    values.get(1).cloned().expect("checked value length"),
                    "fs.root_mkdir",
                    span,
                )?;
                let root = values.first().cloned().expect("checked value length");
                let rel = pathbuf_from_path_value(&path);
                lowered_unit_result(
                    lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                        .and_then(|dir| fs_module::rooted_mkdir(dir, &rel, mode, parents, span)),
                )
            }
            callable; RuntimeOp::FsRootRemove if values.len() == 2 || values.len() == 3 => {
                let dir =
                    lowered_bool_arg_or(values.get(2).cloned(), false, "fs.root_remove", span)?;
                let path = lowered_path_arg(
                    values.get(1).cloned().expect("checked value length"),
                    "fs.root_remove",
                    span,
                )?;
                let root = values.first().cloned().expect("checked value length");
                let rel = pathbuf_from_path_value(&path);
                lowered_unit_result(
                    lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                        .and_then(|root| fs_module::rooted_remove(root, &rel, dir, span)),
                )
            }
            callable; RuntimeOp::FsRootReadlink if values.len() == 2 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.root_readlink",
                    span,
                )?;
                let root = values.pop().expect("checked value length");
                let rel = pathbuf_from_path_value(&path);
                match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                    .and_then(|dir| fs_module::rooted_readlink(dir, &rel, span))
                    .and_then(|path| {
                        path_value_from_pathbuf(path).map_err(|error| error.with_span(span))
                    }) {
                    Ok(path) => lowered_result_ok(LoweredValue::Path(path)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsRootReadlinkResult if values.len() == 2 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.root_readlink_result",
                    span,
                )?;
                let root = values.pop().expect("checked value length");
                let rel = pathbuf_from_path_value(&path);
                match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                    .and_then(|dir| fs_module::rooted_readlink_result(dir, &rel, span))
                {
                    Ok(result) => lowered_result_ok(lowered_fs_root_readlink_result(result, span)?),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsRootSymlink if (3..=5).contains(&values.len()) => return self.eval_lowered_fs_root_symlink_values(values, span),
            callable; RuntimeOp::FsRootChmod if values.len() == 3 => {
                let mode = lowered_int_arg(values.pop(), "fs.root_chmod", span)?;
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.root_chmod",
                    span,
                )?;
                let root = values.pop().expect("checked value length");
                let rel = pathbuf_from_path_value(&path);
                lowered_unit_result(
                    lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                        .and_then(|dir| fs_module::rooted_chmod(dir, &rel, mode, span)),
                )
            }
            callable; RuntimeOp::FsRootRename if values.len() == 3 || values.len() == 4 => {
                let replace =
                    lowered_bool_arg_or(values.get(3).cloned(), false, "fs.root_rename", span)?;
                let to = lowered_path_arg(
                    values.get(2).cloned().expect("checked value length"),
                    "fs.root_rename",
                    span,
                )?;
                let from = lowered_path_arg(
                    values.get(1).cloned().expect("checked value length"),
                    "fs.root_rename",
                    span,
                )?;
                let root = values.first().cloned().expect("checked value length");
                let from = pathbuf_from_path_value(&from);
                let to = pathbuf_from_path_value(&to);
                lowered_unit_result(
                    lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                        .and_then(|dir| fs_module::rooted_rename(dir, &from, &to, replace, span)),
                )
            }
            callable; RuntimeOp::FsRootFsync if (2..=3).contains(&values.len()) => {
                let durability = lowered_durability_arg(values.get(2), "fs.root_fsync", span)?;
                values.truncate(2);
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.root_fsync",
                    span,
                )?;
                let root = values.pop().expect("checked value length");
                let rel = pathbuf_from_path_value(&path);
                lowered_unit_result(
                    lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                        .and_then(|dir| fs_module::rooted_fsync(dir, &rel, durability, span)),
                )
            }
            callable; RuntimeOp::FsRootSyncfs if values.len() == 1 => {
                let root = values.pop().expect("checked value length");
                lowered_unit_result(
                    lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                        .and_then(|dir| fs_module::rooted_syncfs(dir, span)),
                )
            }
            callable; RuntimeOp::FsRootTempdir if (1..=2).contains(&values.len()) => {
                let prefix =
                    lowered_str_arg_owned(values.get(1).cloned(), ".tmp-", "fs.root_tempdir", span)?;
                let root = values.first().cloned().expect("checked value length");
                match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                    .and_then(|dir| {
                        crate::modules::fs::TempRoot::create_in(dir, &prefix)
                            .map_err(|error| RuntimeError::host("fs-root-tempdir", &error).with_span(span))
                    }) {
                    Ok(temp) => lowered_result_ok(self.push_lowered_fs_root(FsRootHandle::TempDir(temp))),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsRootInstallFile | RuntimeOp::FsRootInstallFileSha256 if (5..=7).contains(&values.len()) => return self.eval_lowered_fs_root_install_file_values(op, values, span),
            callable; RuntimeOp::FsCopy if values.len() == 2 || values.len() == 3 => {
                let overwrite =
                    lowered_bool_arg_or(values.get(2).cloned(), false, "fs.copy", span)?;
                let dest = lowered_path_arg(
                    values.get(1).cloned().expect("checked value length"),
                    "fs.copy",
                    span,
                )?;
                let source = lowered_path_arg(
                    values.first().cloned().expect("checked value length"),
                    "fs.copy",
                    span,
                )?;
                lowered_unit_result(fs_module::copy_file(
                    self.host_path(&source),
                    self.host_path(&dest),
                    overwrite,
                    span,
                ))
            }
            callable; RuntimeOp::FsCopyTree if (2..=5).contains(&values.len()) => return self.eval_lowered_fs_copy_tree_values(values, span),
            callable; RuntimeOp::FsRename if values.len() == 2 || values.len() == 3 => {
                let overwrite =
                    lowered_bool_arg_or(values.get(2).cloned(), false, "fs.rename", span)?;
                let dest = lowered_path_arg(
                    values.get(1).cloned().expect("checked value length"),
                    "fs.rename",
                    span,
                )?;
                let source = lowered_path_arg(
                    values.first().cloned().expect("checked value length"),
                    "fs.rename",
                    span,
                )?;
                lowered_unit_result(fs_module::rename_path(
                    self.host_path(&source),
                    self.host_path(&dest),
                    overwrite,
                    span,
                ))
            }
            callable; RuntimeOp::FsRemoveManifest if (2..=4).contains(&values.len()) => return self.eval_lowered_fs_remove_manifest_values(values, span),
            callable; RuntimeOp::FsInstall if (3..=5).contains(&values.len()) => return self.eval_lowered_fs_install_values(values, span),
            callable; RuntimeOp::FsInstallAs if (5..=7).contains(&values.len()) => return self.eval_lowered_fs_install_as_values(values, span),
            callable; RuntimeOp::FsTruncate if values.len() == 2 => {
                let size = lowered_int_arg(values.pop(), "fs.truncate", span)?;
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.truncate",
                    span,
                )?;
                lowered_unit_result(fs_module::truncate_path(self.host_path(&path), size, span))
            }
            callable; RuntimeOp::FsChmod if values.len() == 2 || values.len() == 3 => {
                let follow_symlinks =
                    lowered_bool_arg_or(values.get(2).cloned(), true, "Path.chmod", span)?;
                let mode = lowered_int_arg(values.get(1).cloned(), "Path.chmod", span)?;
                let path = lowered_path_arg(
                    values.first().cloned().expect("checked value length"),
                    "Path.chmod",
                    span,
                )?;
                lowered_unit_result(fs_module::chmod_path(
                    self.host_path(&path),
                    mode,
                    follow_symlinks,
                    span,
                ))
            }
            callable; RuntimeOp::FsHardlink if values.len() == 2 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.hardlink",
                    span,
                )?;
                let source = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.hardlink",
                    span,
                )?;
                lowered_unit_result(fs_module::hardlink(
                    self.host_path(&source),
                    self.host_path(&path),
                    span,
                ))
            }
            callable; RuntimeOp::FsChown if values.len() == 2 || values.len() == 3 => {
                let follow_symlinks =
                    lowered_bool_arg_or(values.get(2).cloned(), false, "fs.chown", span)?;
                let owner = lowered_record_arg(values.get(1).cloned(), "fs.chown", span)?;
                let path = lowered_path_arg(
                    values.first().cloned().expect("checked value length"),
                    "fs.chown",
                    span,
                )?;
                let uid = record_int_field(&owner, "uid", "fs-chown", span)?;
                lowered_unit_result(fs_module::chown_path(
                    self.host_path(&path),
                    uid,
                    follow_symlinks,
                    span,
                ))
            }
            callable; RuntimeOp::FsChgrp if values.len() == 2 || values.len() == 3 => {
                let follow_symlinks =
                    lowered_bool_arg_or(values.get(2).cloned(), false, "fs.chgrp", span)?;
                let group = lowered_record_arg(values.get(1).cloned(), "fs.chgrp", span)?;
                let path = lowered_path_arg(
                    values.first().cloned().expect("checked value length"),
                    "fs.chgrp",
                    span,
                )?;
                let gid = record_int_field(&group, "gid", "fs-chgrp", span)?;
                lowered_unit_result(fs_module::chgrp_path(
                    self.host_path(&path),
                    gid,
                    follow_symlinks,
                    span,
                ))
            }
            callable; RuntimeOp::FsMkfifo if values.len() == 2 => {
                let mode = lowered_int_arg(values.pop(), "fs.mkfifo", span)?;
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.mkfifo",
                    span,
                )?;
                lowered_unit_result(fs_module::mkfifo_path(self.host_path(&path), mode, span))
            }
            callable; RuntimeOp::FsStat if (1..=2).contains(&values.len()) => {
                let follow = lowered_bool_arg_or(values.get(1).cloned(), false, "fs.stat", span)?;
                let path = lowered_path_arg(values.remove(0), "fs.stat", span)?;
                lowered_runtime_result(fs_module::stat(self.kernel_path(&path), follow, span), span)?
            }
            callable; RuntimeOp::FsSetOwner if (1..=4).contains(&values.len()) => {
                let follow =
                    lowered_bool_arg_or(values.get(3).cloned(), false, "fs.set_owner", span)?;
                let gid = lowered_optional_int_arg(values.get(2), "fs.set_owner", span)?;
                let uid = lowered_optional_int_arg(values.get(1), "fs.set_owner", span)?;
                let path = lowered_path_arg(values.remove(0), "fs.set_owner", span)?;
                lowered_unit_result(fs_module::set_owner(
                    self.host_path(&path),
                    uid,
                    gid,
                    follow,
                    span,
                ))
            }
            callable; RuntimeOp::FsSetTimes if (1..=10).contains(&values.len()) => return self.eval_lowered_fs_set_times_values(values, span),
            callable; RuntimeOp::FsMknod if (3..=5).contains(&values.len()) => {
                let operation = "fs.mknod";
                let minor = lowered_int_arg_or(values.get(4).cloned(), 0, operation, span)?;
                let major = lowered_int_arg_or(values.get(3).cloned(), 0, operation, span)?;
                let mode = lowered_int_arg(values.get(2).cloned(), operation, span)?;
                let kind = lowered_str_arg_owned(values.get(1).cloned(), "", operation, span)?;
                let path = lowered_path_arg(values.remove(0), operation, span)?;
                lowered_unit_result(fs_module::mknod(
                    self.host_path(&path),
                    &kind,
                    mode,
                    major,
                    minor,
                    span,
                ))
            }
            callable; RuntimeOp::FsMakedev if values.len() == 2 => {
                let minor = lowered_int_arg(values.pop(), "fs.makedev", span)?;
                let major = lowered_int_arg(values.pop(), "fs.makedev", span)?;
                LoweredValue::Int(fs_module::makedev(major, minor))
            }
            callable; RuntimeOp::FsDevMajor if values.len() == 1 => {
                let dev = lowered_int_arg(values.pop(), "fs.dev_major", span)?;
                LoweredValue::Int(fs_module::dev_major(dev))
            }
            callable; RuntimeOp::FsDevMinor if values.len() == 1 => {
                let dev = lowered_int_arg(values.pop(), "fs.dev_minor", span)?;
                LoweredValue::Int(fs_module::dev_minor(dev))
            }
            callable; RuntimeOp::FsLink if (2..=3).contains(&values.len()) => {
                let follow = lowered_bool_arg_or(values.get(2).cloned(), false, "fs.link", span)?;
                let dest = lowered_path_arg(values.remove(1), "fs.link", span)?;
                let source = lowered_path_arg(values.remove(0), "fs.link", span)?;
                lowered_unit_result(fs_module::link(
                    self.host_path(&source),
                    self.host_path(&dest),
                    follow,
                    span,
                ))
            }
            callable; RuntimeOp::FsUmask if values.is_empty() => {
                lowered_result_ok(LoweredValue::Int(fs_module::umask()))
            }
            callable; RuntimeOp::FsStatvfs if values.len() == 1 => {
                let path = lowered_path_arg(values.remove(0), "fs.statvfs", span)?;
                lowered_runtime_result(
                    fs_module::statvfs_record(self.host_path(&path), span),
                    span,
                )?
            }
            callable; RuntimeOp::FsRenameNoreplace if values.len() == 2 => {
                let dest = lowered_path_arg(values.remove(1), "fs.rename_noreplace", span)?;
                let source = lowered_path_arg(values.remove(0), "fs.rename_noreplace", span)?;
                lowered_unit_result(fs_module::rename_noreplace(
                    self.host_path(&source),
                    self.host_path(&dest),
                    span,
                ))
            }
            callable; RuntimeOp::FsDataRanges if values.len() == 1 => {
                let path = lowered_path_arg(values.remove(0), "fs.data_ranges", span)?;
                lowered_runtime_result(fs_module::data_ranges(self.host_path(&path), span), span)?
            }
            callable; RuntimeOp::FsCopyFile if (2..=7).contains(&values.len()) => return self.eval_lowered_fs_copy_file_values(values, span),
            callable; RuntimeOp::FsFsync if (1..=2).contains(&values.len()) => {
                let durability = lowered_durability_arg(values.get(1), "fs.fsync", span)?;
                values.truncate(1);
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.fsync",
                    span,
                )?;
                lowered_unit_result(fs_module::fsync_path(self.host_path(&path), durability, span))
            }
            callable; RuntimeOp::FsAccess if (1..=5).contains(&values.len()) => {
                let operation = "fs.access";
                let read = lowered_bool_arg_or(values.get(1).cloned(), false, operation, span)?;
                let write = lowered_bool_arg_or(values.get(2).cloned(), false, operation, span)?;
                let execute = lowered_bool_arg_or(values.get(3).cloned(), false, operation, span)?;
                let follow = lowered_bool_arg_or(values.get(4).cloned(), true, operation, span)?;
                let path = lowered_path_arg(values.remove(0), operation, span)?;
                lowered_runtime_result(fs_module::access(self.host_path(&path), read, write, execute, follow, span).map(Value::Bool), span)?
            }
            callable; RuntimeOp::FsXattrList if (1..=2).contains(&values.len()) => {
                let follow = lowered_bool_arg_or(values.get(1).cloned(), true, "fs.xattr_list", span)?;
                let path = lowered_path_arg(values.remove(0), "fs.xattr_list", span)?;
                lowered_runtime_result(fs_module::xattr_list(self.host_path(&path), follow, span), span)?
            }
            callable; RuntimeOp::FsXattrGet if (2..=3).contains(&values.len()) => {
                let follow = lowered_bool_arg_or(values.get(2).cloned(), true, "fs.xattr_get", span)?;
                let name = lowered_str_arg_owned(values.get(1).cloned(), "", "fs.xattr_get", span)?;
                let path = lowered_path_arg(values.remove(0), "fs.xattr_get", span)?;
                lowered_runtime_result(fs_module::xattr_get(self.host_path(&path), &name, follow, span), span)?
            }
            callable; RuntimeOp::FsXattrSet if (3..=5).contains(&values.len()) => {
                let operation = "fs.xattr_set";
                let follow = lowered_bool_arg_or(values.get(4).cloned(), true, operation, span)?;
                let mode = lowered_str_arg_owned(values.get(3).cloned(), "upsert", operation, span)?;
                let name = lowered_str_arg_owned(values.get(1).cloned(), "", operation, span)?;
                let data_value = values.remove(2);
                let data = lowered_bytes_arg(&data_value, operation, span)?;
                let path = lowered_path_arg(values.remove(0), operation, span)?;
                lowered_unit_result(fs_module::xattr_set(self.host_path(&path), &name, data, &mode, follow, span))
            }
            callable; RuntimeOp::FsXattrRemove if (2..=3).contains(&values.len()) => {
                let follow = lowered_bool_arg_or(values.get(2).cloned(), true, "fs.xattr_remove", span)?;
                let name = lowered_str_arg_owned(values.get(1).cloned(), "", "fs.xattr_remove", span)?;
                let path = lowered_path_arg(values.remove(0), "fs.xattr_remove", span)?;
                lowered_unit_result(fs_module::xattr_remove(self.host_path(&path), &name, follow, span))
            }
            callable; RuntimeOp::FsSyncPath if (1..=2).contains(&values.len()) => {
                let mode = lowered_str_arg_owned(values.get(1).cloned(), "all", "fs.sync_path", span)?;
                let path = lowered_path_arg(values.remove(0), "fs.sync_path", span)?;
                lowered_unit_result(fs_module::sync_path(self.host_path(&path), &mode, span))
            }
            callable; RuntimeOp::FsRenameExchange if values.len() == 2 => {
                let dest = lowered_path_arg(values.remove(1), "fs.rename_exchange", span)?;
                let source = lowered_path_arg(values.remove(0), "fs.rename_exchange", span)?;
                lowered_unit_result(fs_module::rename_exchange(self.host_path(&source), self.host_path(&dest), span))
            }
            callable; RuntimeOp::FsPathLimits if values.len() == 1 => {
                let path = lowered_path_arg(values.remove(0), "fs.path_limits", span)?;
                lowered_runtime_result(fs_module::path_limits(self.host_path(&path), span), span)?
            }
            callable; RuntimeOp::FsSync if values.is_empty() => {
                fs_module::sync_filesystems();
                lowered_result_ok(LoweredValue::Unit)
            }
            // The method's receiver is the link, so its operands arrive in
            // the reverse of `fs.symlink(target, path)`.
            callable; RuntimeOp::FsSymlinkAt if values.len() == 2 => {
                let target = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "Path.symlink",
                    span,
                )?;
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "Path.symlink",
                    span,
                )?;
                lowered_unit_result(fs_module::symlink_path(
                    pathbuf_from_path_value(&target),
                    self.host_path(&path),
                    span,
                ))
            }
            callable; RuntimeOp::FsSymlink if values.len() == 2 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.symlink",
                    span,
                )?;
                let target = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "fs.symlink",
                    span,
                )?;
                lowered_unit_result(fs_module::symlink_path(
                    pathbuf_from_path_value(&target),
                    self.host_path(&path),
                    span,
                ))
            }
            callable; RuntimeOp::FsTempFile if values.is_empty() => {
                match self.lowered_create_temp_file_root(span) {
                    Ok(record) => lowered_result_ok(record),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            internal; RuntimeOp::FsTempDir if values.is_empty() => {
                match new_temp_fs_root("fs-temp-dir", span) {
                    Ok(root) => lowered_result_ok(self.push_lowered_fs_root(root)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsTempDirIn if values.len() == 1 => {
                let directory = lowered_path_arg(
                    values.remove(0),
                    "fs.tempdir_in",
                    span,
                )?;
                match new_temp_fs_root_in(directory, "fs-temp-dir", span) {
                    Ok(root) => lowered_result_ok(self.push_lowered_fs_root(root)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsProjectRoot if values.len() == 4 => {
                let application =
                    lowered_str_arg_owned(values.get(3).cloned(), "", "fs.project_root", span)?;
                let organization =
                    lowered_str_arg_owned(values.get(2).cloned(), "", "fs.project_root", span)?;
                let qualifier =
                    lowered_str_arg_owned(values.get(1).cloned(), "", "fs.project_root", span)?;
                let kind =
                    lowered_str_arg_owned(values.first().cloned(), "", "fs.project_root", span)?;
                match self.lowered_project_root(
                    &kind,
                    &qualifier,
                    &organization,
                    &application,
                    span,
                ) {
                    Ok(root) => lowered_result_ok(root),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsUserRoot if values.len() == 1 => {
                let kind = lowered_str_arg_owned(values.pop(), "", "fs.user_root", span)?;
                match self.lowered_user_root(&kind, span) {
                    Ok(root) => lowered_result_ok(root),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsLock if (1..=4).contains(&values.len()) => {
                let mode = lowered_int_arg_or(values.get(3).cloned(), 0o666, "fs.lock", span)?;
                let nonblocking =
                    lowered_bool_arg_or(values.get(2).cloned(), false, "fs.lock", span)?;
                let shared = lowered_bool_arg_or(values.get(1).cloned(), false, "fs.lock", span)?;
                let path = lowered_path_arg(values.remove(0), "fs.lock", span)?;
                let locked = match fs_module::open_lock_file(self.host_path(&path), mode, span) {
                    Ok(file) => self.lock_file(file, shared, nonblocking, span)?,
                    Err(error) => Err(error),
                };
                match locked {
                    Ok(file) => {
                        let id = self.push_host_capability(super::HostCapability::Lock(file));
                        lowered_result_ok(LoweredValue::FsLock(Box::new(super::FsLockValue {
                            id,
                            owner: self.resource_owner.clone(),
                            path,
                            shared,
                        })))
                    }
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::FsOpenFile if (1..=4).contains(&values.len()) => {
                let exclusive =
                    lowered_bool_arg_or(values.get(3).cloned(), false, "fs.open_file", span)?;
                let create =
                    lowered_bool_arg_or(values.get(2).cloned(), false, "fs.open_file", span)?;
                let writable =
                    lowered_bool_arg_or(values.get(1).cloned(), true, "fs.open_file", span)?;
                let path = lowered_path_arg(values.remove(0), "fs.open_file", span)?;
                match fs_module::open_file(self.host_path(&path), writable, create, exclusive, span) {
                    Ok(file) => {
                        let id = self.push_host_capability(super::HostCapability::File(file));
                        lowered_result_ok(LoweredValue::FsFile(super::FsFileValue {
                            id,
                            owner: self.resource_owner.clone(),
                        }))
                    }
                    Err(error) => lowered_result_err_value(error),
                }
            }
            // As for a root: the scope's release accepts a lock the body
            // already released, and still rejects a foreign evaluator's lock.
            callable; RuntimeOp::FsRewriteLocked if values.len() == 2 => return self.eval_lowered_fs_lock_handle_values(op, values, span),
            callable; RuntimeOp::FsLockIdentity | RuntimeOp::FsUnlock | RuntimeOp::FsUnlockIfHeld if values.len() == 1 => return self.eval_lowered_fs_lock_handle_values(op, values, span),
            callable; RuntimeOp::FsSetRange | RuntimeOp::FsRangeBlocked if values.len() == 4 => return self.eval_lowered_fs_file_values(op, values, span),
            callable; RuntimeOp::FsMapShared if values.len() == 2 => return self.eval_lowered_fs_map_shared_values(values, span),
            #[cfg(target_os = "linux")]
            callable; RuntimeOp::LinuxKvmSetMemory if (6..=8).contains(&values.len()) => self.eval_lowered_kvm_set_memory(values, span)?,
            #[cfg(target_os = "linux")]
            callable; RuntimeOp::LinuxKvmMapVcpu if values.len() == 2 => self.eval_lowered_kvm_map_vcpu(values, span)?,
            #[cfg(target_os = "linux")]
            callable; RuntimeOp::LinuxKvmExitDescriptor | RuntimeOp::LinuxKvmRun | RuntimeOp::LinuxKvmTakeExit | RuntimeOp::LinuxKvmStop if values.len() == 1 => self.eval_lowered_kvm_vcpu(op, values, span)?,
            #[cfg(not(target_os = "linux"))]
            callable; RuntimeOp::LinuxKvmSetMemory | RuntimeOp::LinuxKvmMapVcpu | RuntimeOp::LinuxKvmExitDescriptor | RuntimeOp::LinuxKvmRun | RuntimeOp::LinuxKvmTakeExit | RuntimeOp::LinuxKvmStop => lowered_result_err_value(RuntimeError::new("unsupported", "KVM requires Linux").with_span(span)),
            callable; RuntimeOp::FsMapClose | RuntimeOp::FsMapCloseIfOpen | RuntimeOp::FsMapLen if values.len() == 1 => return self.eval_lowered_fs_map_values(op, values, span),
            callable; RuntimeOp::FsMapFence if values.len() == 2 => return self.eval_lowered_fs_map_values(op, values, span),
            callable; RuntimeOp::FsMapLoadU16 | RuntimeOp::FsMapLoadU32 if values.len() == 3 => return self.eval_lowered_fs_map_values(op, values, span),
            callable; RuntimeOp::FsMapReadAt | RuntimeOp::FsMapWriteAt if values.len() == 3 => return self.eval_lowered_fs_map_values(op, values, span),
            callable; RuntimeOp::FsMapStoreU16 | RuntimeOp::FsMapStoreU32 if values.len() == 4 => return self.eval_lowered_fs_map_values(op, values, span),
            callable; RuntimeOp::FsFileClose | RuntimeOp::FsFileCloseIfOpen if values.len() == 1 => return self.eval_lowered_fs_file_values(op, values, span),
            callable; RuntimeOp::FsFileReadAt | RuntimeOp::FsFileWriteAt if values.len() == 3 => return self.eval_lowered_fs_file_values(op, values, span),
            callable; RuntimeOp::FsFileSize | RuntimeOp::FsFileIdentity | RuntimeOp::FsFileSyncData if values.len() == 1 => return self.eval_lowered_fs_file_values(op, values, span),
            callable; RuntimeOp::FsFileResize if values.len() == 2 => return self.eval_lowered_fs_file_values(op, values, span),
            callable; RuntimeOp::FsFileSync if (1..=2).contains(&values.len()) => return self.eval_lowered_fs_file_values(op, values, span),
            callable; RuntimeOp::GroupCurrent if values.is_empty() => {
                lowered_runtime_result(group_module::current(span), span)?
            }
            callable; RuntimeOp::GroupLookup if values.len() == 1 => {
                let name = lowered_str_arg_owned(values.pop(), "", "group.lookup", span)?;
                lowered_runtime_result(group_module::lookup(&name, span), span)?
            }
            callable; RuntimeOp::GroupByGid if values.len() == 1 => {
                let gid = lowered_int_arg(values.pop(), "group.by_gid", span)?;
                lowered_runtime_result(
                    group_module::gid_from_i64(gid, span)
                        .and_then(|gid| group_module::by_gid(gid, span)),
                    span,
                )?
            }
            callable; RuntimeOp::GroupAdd if values.len() == 1 || values.len() == 2 => {
                let gid = match values.get(1).cloned() {
                    Some(value) => Some(lowered_int_arg(Some(value), "group.add", span)?),
                    None => None,
                };
                let name = lowered_str_arg_owned(values.first().cloned(), "", "group.add", span)?;
                lowered_runtime_result(group_module::add(&name, gid, span), span)?
            }
            callable; RuntimeOp::GroupRemove if values.len() == 1 => {
                let name = lowered_str_arg_owned(values.pop(), "", "group.remove", span)?;
                lowered_runtime_result(group_module::remove(&name, span), span)?
            }
            callable; RuntimeOp::CryptoEd25519Verify if values.len() == 3 => {
                let message = lowered_bytes_arg(&values[0], "crypto.ed25519_verify", span)?;
                let public_key = lowered_bytes_arg(&values[1], "crypto.ed25519_verify", span)?;
                let signature = lowered_bytes_arg(&values[2], "crypto.ed25519_verify", span)?;
                lowered_runtime_result(
                    crypto_module::ed25519_verify(message, public_key, signature, span)
                        .map(Value::Bool),
                    span,
                )?
            }
            callable; RuntimeOp::CryptoEd25519Public if values.len() == 1 => {
                let secret = lowered_bytes_arg(&values[0], "crypto.ed25519_public", span)?;
                lowered_runtime_result(crypto_module::ed25519_public(&secret, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoEd25519Sign if values.len() == 2 => {
                let secret = lowered_bytes_arg(&values[0], "crypto.ed25519_sign", span)?;
                let message = lowered_bytes_arg(&values[1], "crypto.ed25519_sign", span)?;
                lowered_runtime_result(crypto_module::ed25519_sign(&secret, &message, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoSaeP256Start if values.len() == 5 => {
                let password = lowered_bytes_arg(&values[0], "crypto.sae_p256_start", span)?;
                let ssid = lowered_bytes_arg(&values[1], "crypto.sae_p256_start", span)?;
                let local = lowered_bytes_arg(&values[2], "crypto.sae_p256_start", span)?;
                let peer = lowered_bytes_arg(&values[3], "crypto.sae_p256_start", span)?;
                let h2e = lowered_bool_arg_or(values.get(4).cloned(), false, "crypto.sae_p256_start", span)?;
                match crypto_module::sae::start(password, ssid, local, peer, h2e, span) {
                    Ok(output) => lowered_result_ok(LoweredValue::Record(Arc::new(BTreeMap::from([
                        (Arc::from("commit"), LoweredValue::Bytes(output.commit.into())),
                        (Arc::from("state"), LoweredValue::Bytes(output.state.into())),
                    ])))),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::CryptoSaeP256Confirm if values.len() == 3 => {
                let state = lowered_bytes_arg(&values[0], "crypto.sae_p256_confirm", span)?;
                let peer_commit = lowered_bytes_arg(&values[1], "crypto.sae_p256_confirm", span)?;
                let counter = lowered_int_arg(values.get(2).cloned(), "crypto.sae_p256_confirm", span)?;
                lowered_runtime_result(crypto_module::sae::confirm(state, peer_commit, counter, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoSaeP256Finish if values.len() == 4 => {
                let state = lowered_bytes_arg(&values[0], "crypto.sae_p256_finish", span)?;
                let peer_commit = lowered_bytes_arg(&values[1], "crypto.sae_p256_finish", span)?;
                let counter = lowered_int_arg(values.get(2).cloned(), "crypto.sae_p256_finish", span)?;
                let tag = lowered_bytes_arg(&values[3], "crypto.sae_p256_finish", span)?;
                match crypto_module::sae::finish(state, peer_commit, counter, tag, span) {
                    Ok(output) => lowered_result_ok(LoweredValue::Record(Arc::new(BTreeMap::from([
                        (Arc::from("pmk"), LoweredValue::Bytes(output.pmk.into())),
                        (Arc::from("pmkid"), LoweredValue::Bytes(output.pmkid.into())),
                    ])))),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::CryptoAes128Cmac if values.len() == 2 => {
                let key = lowered_bytes_arg(&values[0], "crypto.aes128_cmac", span)?;
                let message = lowered_bytes_arg(&values[1], "crypto.aes128_cmac", span)?;
                lowered_runtime_result(crypto_module::aes128_cmac(key, message, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoConstantTimeEqual if values.len() == 2 => {
                let a = lowered_bytes_arg(&values[0], "crypto.constant_time_equal", span)?;
                let b = lowered_bytes_arg(&values[1], "crypto.constant_time_equal", span)?;
                LoweredValue::Bool(crypto_module::constant_time_equal(a, b))
            }
            callable; RuntimeOp::CryptoHmacSha1 if values.len() == 2 => {
                let key = lowered_bytes_arg(&values[0], "crypto.hmac_sha1", span)?;
                let message = lowered_bytes_arg(&values[1], "crypto.hmac_sha1", span)?;
                lowered_runtime_result(crypto_module::hmac_sha1(key, message, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoHmacSha1_128Verify if values.len() == 3 => {
                let key = lowered_bytes_arg(&values[0], "crypto.hmac_sha1_128_verify", span)?;
                let message = lowered_bytes_arg(&values[1], "crypto.hmac_sha1_128_verify", span)?;
                let tag = lowered_bytes_arg(&values[2], "crypto.hmac_sha1_128_verify", span)?;
                lowered_runtime_result(crypto_module::hmac_sha1_128_verify(key, message, tag, span).map(Value::Bool), span)?
            }
            callable; RuntimeOp::CryptoPbkdf2HmacSha1 if values.len() == 4 => {
                let password = lowered_bytes_arg(&values[0], "crypto.pbkdf2_hmac_sha1", span)?;
                let salt = lowered_bytes_arg(&values[1], "crypto.pbkdf2_hmac_sha1", span)?;
                let iterations = lowered_int_arg(values.get(2).cloned(), "crypto.pbkdf2_hmac_sha1", span)?;
                let length = lowered_int_arg(values.get(3).cloned(), "crypto.pbkdf2_hmac_sha1", span)?;
                lowered_runtime_result(crypto_module::pbkdf2_hmac_sha1(password, salt, iterations, length, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoAes128KeyUnwrap if values.len() == 2 => {
                let key = lowered_bytes_arg(&values[0], "crypto.aes128_key_unwrap", span)?;
                let wrapped = lowered_bytes_arg(&values[1], "crypto.aes128_key_unwrap", span)?;
                lowered_runtime_result(crypto_module::aes128_key_unwrap(key, wrapped, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoHmacSha256 if values.len() == 2 => {
                let key = lowered_bytes_arg(&values[0], "crypto.hmac_sha256", span)?;
                let message = lowered_bytes_arg(&values[1], "crypto.hmac_sha256", span)?;
                lowered_runtime_result(
                    crypto_module::hmac_sha256(key, message, span)
                        .map(|tag| Value::digest(hash_module::digest_value(hash_module::HashAlgorithm::Sha256, tag.as_ref()))),
                    span,
                )?
            }
            callable; RuntimeOp::CryptoHmacSha256Verify if values.len() == 3 => {
                let key = lowered_bytes_arg(&values[0], "crypto.hmac_sha256_verify", span)?;
                let message = lowered_bytes_arg(&values[1], "crypto.hmac_sha256_verify", span)?;
                let tag = lowered_bytes_arg(&values[2], "crypto.hmac_sha256_verify", span)?;
                lowered_runtime_result(crypto_module::hmac_sha256_verify(key, message, tag, span).map(Value::Bool), span)?
            }
            callable; RuntimeOp::CryptoPbkdf2HmacSha256 if values.len() == 4 => {
                let password = lowered_bytes_arg(&values[0], "crypto.pbkdf2_hmac_sha256", span)?;
                let salt = lowered_bytes_arg(&values[1], "crypto.pbkdf2_hmac_sha256", span)?;
                let iterations = lowered_int_arg(values.get(2).cloned(), "crypto.pbkdf2_hmac_sha256", span)?;
                let length = lowered_int_arg(values.get(3).cloned(), "crypto.pbkdf2_hmac_sha256", span)?;
                lowered_runtime_result(
                    crypto_module::pbkdf2_hmac_sha256(password, salt, iterations, length, span).map(Value::Bytes),
                    span,
                )?
            }
            callable; RuntimeOp::CryptoP256Public if values.len() == 1 => {
                let secret = lowered_bytes_arg(&values[0], "crypto.p256_public", span)?;
                lowered_runtime_result(crypto_module::p256_public(&secret, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoP256EcdsaSign if values.len() == 2 => {
                let secret = lowered_bytes_arg(&values[0], "crypto.p256_ecdsa_sign", span)?;
                let message = lowered_bytes_arg(&values[1], "crypto.p256_ecdsa_sign", span)?;
                lowered_runtime_result(crypto_module::p256_ecdsa_sign(&secret, &message, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoP256EcdsaVerify if values.len() == 3 => {
                let public_key = lowered_bytes_arg(&values[0], "crypto.p256_ecdsa_verify", span)?;
                let message = lowered_bytes_arg(&values[1], "crypto.p256_ecdsa_verify", span)?;
                let signature = lowered_bytes_arg(&values[2], "crypto.p256_ecdsa_verify", span)?;
                lowered_runtime_result(crypto_module::p256_ecdsa_verify(&public_key, &message, &signature, span).map(Value::Bool), span)?
            }
            callable; RuntimeOp::CryptoP256Ecdh if values.len() == 2 => {
                let secret = lowered_bytes_arg(&values[0], "crypto.p256_ecdh", span)?;
                let peer_public = lowered_bytes_arg(&values[1], "crypto.p256_ecdh", span)?;
                lowered_runtime_result(crypto_module::p256_ecdh(&secret, &peer_public, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoAes128GcmSeal if values.len() == 4 => {
                let key = lowered_bytes_arg(&values[0], "crypto.aes128_gcm_seal", span)?;
                let nonce = lowered_bytes_arg(&values[1], "crypto.aes128_gcm_seal", span)?;
                let aad = lowered_bytes_arg(&values[2], "crypto.aes128_gcm_seal", span)?;
                let plaintext = lowered_bytes_arg(&values[3], "crypto.aes128_gcm_seal", span)?;
                lowered_runtime_result(crypto_module::aes128_gcm_seal(&key, &nonce, &aad, &plaintext, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoAes128GcmOpen if values.len() == 4 => {
                let key = lowered_bytes_arg(&values[0], "crypto.aes128_gcm_open", span)?;
                let nonce = lowered_bytes_arg(&values[1], "crypto.aes128_gcm_open", span)?;
                let aad = lowered_bytes_arg(&values[2], "crypto.aes128_gcm_open", span)?;
                let sealed = lowered_bytes_arg(&values[3], "crypto.aes128_gcm_open", span)?;
                lowered_runtime_result(
                    crypto_module::aes128_gcm_open(&key, &nonce, &aad, &sealed, span)
                        .map(|plaintext| plaintext.map_or(Value::Null, Value::Bytes)),
                    span,
                )?
            }
            callable; RuntimeOp::CryptoX25519Public if values.len() == 1 => {
                let secret = lowered_bytes_arg(&values[0], "crypto.x25519_public", span)?;
                lowered_runtime_result(crypto_module::x25519_public(&secret, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoX25519Shared if values.len() == 2 => {
                let secret = lowered_bytes_arg(&values[0], "crypto.x25519_shared", span)?;
                let peer_public = lowered_bytes_arg(&values[1], "crypto.x25519_shared", span)?;
                lowered_runtime_result(crypto_module::x25519_shared(&secret, &peer_public, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoChaCha20Poly1305Seal if values.len() == 4 => {
                let key = lowered_bytes_arg(&values[0], "crypto.chacha20poly1305_seal", span)?;
                let nonce = lowered_bytes_arg(&values[1], "crypto.chacha20poly1305_seal", span)?;
                let aad = lowered_bytes_arg(&values[2], "crypto.chacha20poly1305_seal", span)?;
                let plaintext = lowered_bytes_arg(&values[3], "crypto.chacha20poly1305_seal", span)?;
                lowered_runtime_result(crypto_module::chacha20poly1305_seal(&key, &nonce, &aad, &plaintext, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoChaCha20Poly1305Open if values.len() == 4 => {
                let key = lowered_bytes_arg(&values[0], "crypto.chacha20poly1305_open", span)?;
                let nonce = lowered_bytes_arg(&values[1], "crypto.chacha20poly1305_open", span)?;
                let aad = lowered_bytes_arg(&values[2], "crypto.chacha20poly1305_open", span)?;
                let sealed = lowered_bytes_arg(&values[3], "crypto.chacha20poly1305_open", span)?;
                lowered_runtime_result(
                    crypto_module::chacha20poly1305_open(&key, &nonce, &aad, &sealed, span)
                        .map(|plaintext| plaintext.map_or(Value::Null, Value::Bytes)),
                    span,
                )?
            }
            callable; RuntimeOp::CryptoXChaCha20Poly1305Seal if values.len() == 4 => {
                let key = lowered_bytes_arg(&values[0], "crypto.xchacha20poly1305_seal", span)?;
                let nonce = lowered_bytes_arg(&values[1], "crypto.xchacha20poly1305_seal", span)?;
                let aad = lowered_bytes_arg(&values[2], "crypto.xchacha20poly1305_seal", span)?;
                let plaintext = lowered_bytes_arg(&values[3], "crypto.xchacha20poly1305_seal", span)?;
                lowered_runtime_result(crypto_module::xchacha20poly1305_seal(&key, &nonce, &aad, &plaintext, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoXChaCha20Poly1305Open if values.len() == 4 => {
                let key = lowered_bytes_arg(&values[0], "crypto.xchacha20poly1305_open", span)?;
                let nonce = lowered_bytes_arg(&values[1], "crypto.xchacha20poly1305_open", span)?;
                let aad = lowered_bytes_arg(&values[2], "crypto.xchacha20poly1305_open", span)?;
                let sealed = lowered_bytes_arg(&values[3], "crypto.xchacha20poly1305_open", span)?;
                lowered_runtime_result(
                    crypto_module::xchacha20poly1305_open(&key, &nonce, &aad, &sealed, span)
                        .map(|plaintext| plaintext.map_or(Value::Null, Value::Bytes)),
                    span,
                )?
            }
            callable; RuntimeOp::CryptoHkdfSha256Extract if values.len() == 2 => {
                let salt = lowered_bytes_arg(&values[0], "crypto.hkdf_sha256_extract", span)?;
                let ikm = lowered_bytes_arg(&values[1], "crypto.hkdf_sha256_extract", span)?;
                lowered_runtime_result(crypto_module::hkdf_sha256_extract(&salt, &ikm, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoHkdfSha256Expand if values.len() == 3 => {
                let prk = lowered_bytes_arg(&values[0], "crypto.hkdf_sha256_expand", span)?;
                let info = lowered_bytes_arg(&values[1], "crypto.hkdf_sha256_expand", span)?;
                let length = lowered_int_arg(values.get(2).cloned(), "crypto.hkdf_sha256_expand", span)?;
                lowered_runtime_result(crypto_module::hkdf_sha256_expand(&prk, &info, length, span).map(Value::Bytes), span)?
            }
            callable; RuntimeOp::CryptoRsaVerifyPkcs1Sha256 if values.len() == 3 => {
                let public_key = lowered_bytes_arg(&values[0], "crypto.rsa_verify_pkcs1_sha256", span)?;
                let message = lowered_bytes_arg(&values[1], "crypto.rsa_verify_pkcs1_sha256", span)?;
                let signature = lowered_bytes_arg(&values[2], "crypto.rsa_verify_pkcs1_sha256", span)?;
                lowered_runtime_result(crypto_module::rsa_verify_pkcs1_sha256(&public_key, &message, &signature, span).map(Value::Bool), span)?
            }
            callable; RuntimeOp::HashDigestFile if (2..=3).contains(&values.len()) => {
                let algorithm = lowered_str_arg_owned(values.get(1).cloned(), "", "hash.digest_file", span)?;
                let length = lowered_int_arg_or(values.get(2).cloned(), 0, "hash.digest_file", span)?;
                let path = lowered_path_arg(values.remove(0), "hash.digest_file", span)?;
                lowered_runtime_result(hash_module::named_digest_file(&algorithm, length, &self.host_path(&path), span).map(Value::digest), span)?
            }
            callable; RuntimeOp::HashDigestStdin if (1..=2).contains(&values.len()) => {
                if let Err(error) = crate::startup_stdio::check(0) {
                    return Ok(ControlFlow::Continue(lowered_result_err_value(RuntimeError::host("hash-digest-stdin", &error).with_span(span))));
                }
                let algorithm = lowered_str_arg_owned(values.get(0).cloned(), "", "hash.digest_stdin", span)?;
                let length = lowered_int_arg_or(values.get(1).cloned(), 0, "hash.digest_stdin", span)?;
                lowered_runtime_result(hash_module::named_digest_reader(&algorithm, length, &mut std::io::stdin().lock(), span).map(Value::digest), span)?
            }
            callable; RuntimeOp::HashDigestStream if (2..=3).contains(&values.len()) => return self.eval_lowered_hash_digest_stream_values(values, span),
            callable; RuntimeOp::HashChecksum if values.len() == 2 => {
                let algorithm = lowered_str_arg_owned(values.get(1).cloned(), "", "hash.checksum", span)?;
                let path = lowered_path_arg(values.remove(0), "hash.checksum", span)?;
                lowered_runtime_result(hash_module::checksum_file(&algorithm, &self.host_path(&path), span), span)?
            }
            callable; RuntimeOp::HashChecksumStdin if values.len() == 1 => {
                if let Err(error) = crate::startup_stdio::check(0) {
                    return Ok(ControlFlow::Continue(lowered_result_err_value(RuntimeError::host("hash-checksum-stdin", &error).with_span(span))));
                }
                let algorithm = lowered_str_arg_owned(values.get(0).cloned(), "", "hash.checksum_stdin", span)?;
                lowered_runtime_result(hash_module::checksum_reader(&algorithm, &mut std::io::stdin().lock(), span), span)?
            }
            callable; RuntimeOp::HashMd5
            | RuntimeOp::HashSha1
            | RuntimeOp::HashSha256
            | RuntimeOp::HashSha512
                if values.len() == 1 =>
            return self.eval_lowered_hash_md5_values(op, values, span),
            callable; RuntimeOp::HashCrc32 if values.len() == 1 => {
                let value = values.pop().expect("checked value length");
                let bytes = lowered_bytes_arg(&value, "hash.crc32", span)?;
                LoweredValue::Int(hash_module::crc32(bytes))
            }
            callable; RuntimeOp::HashCrc32c if values.len() == 1 => {
                let value = values.pop().expect("checked value length");
                let bytes = lowered_bytes_arg(&value, "hash.crc32c", span)?;
                LoweredValue::Int(hash_module::crc32c(bytes))
            }
            // Private bridges are reachable only from their declaring module.
            internal; RuntimeOp::BridgeTypeName if values.len() == 1 => {
                let name = values[0].type_name().to_string();
                LoweredValue::Str(name.into())
            }
            internal; RuntimeOp::BridgeUnixReplayInstalled if values.is_empty() => {
                LoweredValue::Bool(self.unix_fake_replay_active())
            }
            callable; RuntimeOp::HashParseCheckLine if values.len() == 1 => {
                let line = lowered_str_arg_owned(values.pop(), "", "hash.parse_check_line", span)?;
                match hash_module::parse_check_line(&line, span) {
                    Ok(line) => {
                        lowered_result_ok(LoweredValue::Record(Arc::new(BTreeMap::from([
                            (Arc::from("hex"), LoweredValue::Str(line.hex.into())),
                            (Arc::from("path"), LoweredValue::Str(line.path.into())),
                            (Arc::from("binary"), LoweredValue::Bool(line.binary)),
                        ]))))
                    }
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::IoStdinRead if values.len() == 1 => {
                let count = lowered_int_arg(values.pop(), "io.stdin_read", span)?;
                let result: Result<LoweredValue, RuntimeError> = (|| {
                    let count = usize::try_from(count).ok().filter(|count| *count > 0)
                        .ok_or_else(|| RuntimeError::new("io-stdin-read", "max_bytes must be positive").with_span(span))?;
                    let mut data = Vec::new();
                    data.try_reserve_exact(count).map_err(|error| {
                        RuntimeError::new("io-stdin-read", error.to_string()).with_span(span)
                    })?;
                    data.resize(count, 0);
                    let read = self.read_stdin_chunk(&mut data, "io.stdin_read", span)?;
                    data.truncate(read);
                    Ok(LoweredValue::Bytes(data.into()))
                })();
                match result {
                    Ok(data) => lowered_result_ok(data),
                    Err(error) if error.abort.is_some() => return Err(error),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::IoStdinBytes if values.is_empty() => {
                match self.read_stdin_all("io.stdin_bytes", span) {
                    Ok(data) => lowered_result_ok(LoweredValue::Bytes(data.into())),
                    Err(error) if error.abort.is_some() => return Err(error),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::IoStdinText if values.is_empty() => {
                let result = self.read_stdin_all("io.stdin_text", span).and_then(|data| {
                    String::from_utf8(data).map_err(|error| {
                        RuntimeError::host(
                            "io.stdin_text",
                            &std::io::Error::new(std::io::ErrorKind::InvalidData, error),
                        )
                        .with_span(span)
                    })
                });
                match result {
                    Ok(data) => lowered_result_ok(LoweredValue::Str(data.into())),
                    Err(error) if error.abort.is_some() => return Err(error),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::IoStdinLine if values.is_empty() => {
                let result = self.read_stdin_line_bytes("io.stdin_line", span).and_then(|data| {
                    String::from_utf8(data).map_err(|error| {
                        RuntimeError::host(
                            "io.stdin_line",
                            &std::io::Error::new(std::io::ErrorKind::InvalidData, error),
                        )
                        .with_span(span)
                    })
                });
                match result {
                    Ok(line) => lowered_result_ok(LoweredValue::Str(line.into())),
                    Err(error) if error.abort.is_some() => return Err(error),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::IoWriteStderr if values.len() == 1 => {
                let text = lowered_str_arg_owned(values.pop(), "", "io.write_stderr", span)?;
                self.stderr.extend_from_slice(text.as_bytes());
                lowered_result_ok(LoweredValue::Unit)
            }
            callable; RuntimeOp::IoWriteStderrBytes if values.len() == 1 => {
                let value = values.pop().expect("checked value length");
                let data = lowered_bytes_arg(&value, "io.write_stderr_bytes", span)?;
                self.stderr.extend_from_slice(data);
                lowered_result_ok(LoweredValue::Unit)
            }
            callable; RuntimeOp::IoFlushStderr if values.is_empty() => {
                lowered_unit_result(self.flush_stderr_checked(span))
            }
            callable; RuntimeOp::IoWriteStdout if values.len() == 1 => {
                let text = lowered_str_arg_owned(values.pop(), "", "io.write_stdout", span)?;
                self.stdout.extend_from_slice(text.as_bytes());
                lowered_result_ok(LoweredValue::Unit)
            }
            callable; RuntimeOp::IoFlushStdout if values.is_empty() => {
                lowered_unit_result(self.flush_stdout_checked(span))
            }
            callable; RuntimeOp::IoWriteStdoutBytes if values.len() == 1 => {
                let value = values.pop().expect("checked value length");
                let data = lowered_bytes_arg(&value, "io.write_stdout_bytes", span)?;
                self.stdout.extend_from_slice(data);
                lowered_result_ok(LoweredValue::Unit)
            }
            callable; RuntimeOp::MapEmpty if values.is_empty() => {
                LoweredValue::Map(Arc::new(BTreeMap::new()))
            }
            callable; RuntimeOp::TimeToCalendar | RuntimeOp::TimeToCalendarMs => {
                let milliseconds = matches!(op, RuntimeOp::TimeToCalendarMs);
                let operation = if milliseconds { "time.to_calendar_ms" } else { "time.to_calendar" };
                let epoch = lowered_int_arg(values.first().cloned(), operation, span)?;
                let utc = lowered_bool_arg_or(values.get(1).cloned(), false, operation, span)?;
                let fields = if milliseconds {
                    crate::modules::time::to_calendar_ms(epoch, utc)
                } else {
                    crate::modules::time::to_calendar(epoch, utc)
                };
                match fields {
                    Ok(calendar) => lowered_result_ok(LoweredValue::Record(Arc::new(BTreeMap::from([
                        (Arc::from("year"), LoweredValue::Int(calendar.year)),
                        (Arc::from("month"), LoweredValue::Int(calendar.month)),
                        (Arc::from("day"), LoweredValue::Int(calendar.day)),
                        (Arc::from("hour"), LoweredValue::Int(calendar.hour)),
                        (Arc::from("minute"), LoweredValue::Int(calendar.minute)),
                        (Arc::from("second"), LoweredValue::Int(calendar.second)),
                        (Arc::from("weekday"), LoweredValue::Int(calendar.weekday)),
                        (Arc::from("offset_seconds"), LoweredValue::Int(calendar.offset_seconds)),
                        (Arc::from("nanosecond"), LoweredValue::Int(calendar.nanosecond)),
                    ])))),
                    Err(message) => lowered_result_err_value(RuntimeError::new("time-calendar", message).with_span(span)),
                }
            }
            callable; RuntimeOp::TimeFormat | RuntimeOp::TimeFormatMs if (2..=3).contains(&values.len()) => {
                let milliseconds = matches!(op, RuntimeOp::TimeFormatMs);
                let operation = if milliseconds { "time.format_ms" } else { "time.format" };
                let epoch = lowered_int_arg(values.get(0).cloned(), operation, span)?;
                let format = lowered_str_arg_owned(values.get(1).cloned(), "", operation, span)?;
                let utc = lowered_bool_arg_or(values.get(2).cloned(), false, operation, span)?;
                let formatted = if milliseconds {
                    crate::modules::time::format_ms(epoch, &format, utc)
                } else {
                    crate::modules::time::format(epoch, &format, utc)
                };
                lowered_runtime_result(formatted.map(|text| Value::Str(text.into())).map_err(|message| RuntimeError::new("time-format", message).with_span(span)), span)?
            }
            callable; RuntimeOp::TimeFromCalendar if (3..=8).contains(&values.len()) => {
                let operation = "time.from_calendar";
                let year = lowered_int_arg(values.get(0).cloned(), operation, span)?;
                let month = lowered_int_arg(values.get(1).cloned(), operation, span)?;
                let day = lowered_int_arg(values.get(2).cloned(), operation, span)?;
                let hour = lowered_int_arg_or(values.get(3).cloned(), 0, operation, span)?;
                let minute = lowered_int_arg_or(values.get(4).cloned(), 0, operation, span)?;
                let second = lowered_int_arg_or(values.get(5).cloned(), 0, operation, span)?;
                let utc = lowered_bool_arg_or(values.get(6).cloned(), false, operation, span)?;
                let normalize = lowered_bool_arg_or(values.get(7).cloned(), false, operation, span)?;
                lowered_runtime_result(crate::modules::time::from_calendar(year, month, day, hour, minute, second, utc, normalize).map(Value::Int).map_err(|message| RuntimeError::new("time-calendar", message).with_span(span)), span)?
            }
            callable; RuntimeOp::TimeClockResolution if values.is_empty() => {
                lowered_runtime_result(crate::modules::time::clock_resolution().map(Value::Int).map_err(|message| RuntimeError::new("time-resolution", message).with_span(span)), span)?
            }
            callable; RuntimeOp::TimeMonotonic if values.is_empty() => {
                lowered_runtime_result(crate::modules::time::monotonic_ns().map(Value::Int).map_err(|message| RuntimeError::new("time-monotonic", message).with_span(span)), span)?
            }
            callable; RuntimeOp::TimeBoottime if values.is_empty() => {
                lowered_runtime_result(crate::modules::time::boottime_ns().map(Value::Int).map_err(|message| RuntimeError::new("time-boottime", message).with_span(span)), span)?
            }
            callable; RuntimeOp::TimeNow if values.is_empty() => {
                LoweredValue::Int(crate::modules::time::now_epoch_ms())
            }
            callable; RuntimeOp::TimeSleep if values.len() == 1 => {
                let duration = lowered_duration_arg(values.pop(), "time.sleep", span)?;
                let since = std::time::Instant::now();
                let deadline = since + Duration::from_millis(duration.millis);
                #[cfg(all(target_os = "linux", feature = "crabc-idle", not(feature = "allocator-bun")))]
                let mut sweeps = [100, 300].into_iter().peekable();
                while std::time::Instant::now() < deadline {
                    self.service_pending_signal(span)?;
                    self.blocking_wait_abort(span)?;
                    #[cfg(all(target_os = "linux", feature = "crabc-idle", not(feature = "allocator-bun")))]
                    if sweeps.next_if(|&at| since.elapsed() >= Duration::from_millis(at)).is_some() {
                        crate::runtime::process::release_crabc_memory();
                    }
                    let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                    let profile_wait = self.profile.as_ref().map(|_| Instant::now());
                    std::thread::sleep(std::cmp::min(self.idle_wait(since), remaining));
                    self.profile_opaque("sleep", span, profile_wait, false);
                }
                lowered_result_ok(LoweredValue::Unit)
            }
            callable; RuntimeOp::TimeMillis if values.len() == 1 => {
                let ms = lowered_int_arg(values.pop(), "time.millis", span)?;
                let millis = if ms < 0 { 0 } else { ms as u64 };
                LoweredValue::Duration(DurationValue { millis })
            }
            callable; RuntimeOp::TimeSeconds if values.len() == 1 => {
                let seconds = lowered_int_arg(values.pop(), "time.seconds", span)?;
                let millis = if seconds < 0 {
                    0
                } else {
                    (seconds as u64).saturating_mul(1000)
                };
                LoweredValue::Duration(DurationValue { millis })
            }
            callable; RuntimeOp::TimeMeasure if values.len() == 1 || values.len() == 2 => return self.eval_lowered_time_measure_values(values, span),
            callable; RuntimeOp::TimeDurationCompact if values.len() == 1 => {
                let seconds = lowered_int_arg(values.pop(), "time.duration_compact", span)?;
                LoweredValue::Str(crate::modules::time::duration_compact(seconds).into())
            }
            callable; RuntimeOp::RandomBytes if values.len() == 1 => {
                let count = lowered_int_arg(values.pop(), "random.bytes", span)?;
                match crate::modules::random::bytes(count, span) {
                    Ok(bytes) => lowered_result_ok(LoweredValue::Bytes(bytes.into())),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::RandomSecureBytes if values.len() == 1 => {
                let count = lowered_int_arg(values.pop(), "random.secure_bytes", span)?;
                match crate::modules::random::secure_bytes(count, span) {
                    Ok(bytes) => lowered_result_ok(LoweredValue::Bytes(bytes.into())),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::BytesHuman if values.len() == 1 => {
                let size = lowered_int_arg(values.pop(), "bytes.human", span)?;
                LoweredValue::Str(bytes_module::human(size).into())
            }
            callable; RuntimeOp::BytesCopy if (2..=7).contains(&values.len()) => return self.eval_lowered_bytes_copy_values(values, span),
            callable; RuntimeOp::BytesCopyFile if (2..=7).contains(&values.len()) => return self.eval_lowered_bytes_copy_file_values(values, span),
            callable; RuntimeOp::BytesZero if values.len() == 1 => {
                let length = lowered_int_arg(values.pop(), "bytes.zero", span)?;
                match bytes_module::zero_arc(length, span) {
                    Ok(bytes) => lowered_result_ok(LoweredValue::Bytes(bytes)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::BytesFromText | RuntimeOp::BytesFromInts | RuntimeOp::BytesConcat
                | RuntimeOp::BytesPackLe | RuntimeOp::BytesPackBe | RuntimeOp::BytesPackSigned | RuntimeOp::BytesPackFloat
                | RuntimeOp::BytesMixSigned
                | RuntimeOp::BytesUnpackLe | RuntimeOp::BytesUnpackBe | RuntimeOp::BytesUnpackSigned | RuntimeOp::BytesUnpackFloat
                | RuntimeOp::BytesReadLe | RuntimeOp::BytesReadBe | RuntimeOp::BytesReadSigned
                | RuntimeOp::BytesWithLe | RuntimeOp::BytesWithBe | RuntimeOp::BytesWithBytes
                | RuntimeOp::ErrorFailure => convert_values(op, &mut values.0, span)?.into_value(),
            callable; RuntimeOp::BytesSqueeze if values.len() == 2 => {
                let byte = lowered_int_arg(values.get(1).cloned(), "bytes.squeeze", span)?;
                let data = lowered_bytes_arg(
                    values.first().expect("checked value length"),
                    "bytes.squeeze",
                    span,
                )?;
                match bytes_module::squeeze(data, byte, span) {
                    Ok(bytes) => lowered_result_ok(LoweredValue::Bytes(bytes.into())),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::BytesRepeatPrefixCount if values.len() == 2 => {
                let pattern = lowered_bytes_arg(
                    values.get(1).expect("checked value length"),
                    "bytes.repeat_prefix_count",
                    span,
                )?;
                let data = lowered_bytes_arg(
                    values.first().expect("checked value length"),
                    "bytes.repeat_prefix_count",
                    span,
                )?;
                match bytes_module::repeat_prefix_count(data, pattern, span) {
                    Ok(count) => lowered_result_ok(LoweredValue::Int(count)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::BytesResize => {
                let path = lowered_path_arg(unix_require_arg(values.first().cloned(), "bytes.resize", span)?, "bytes.resize", span)?;
                let size = lowered_int_arg(values.get(1).cloned(), "bytes.resize", span)?;
                let create = lowered_bool_arg_or(values.get(2).cloned(), false, "bytes.resize", span)?;
                let exclusive = lowered_bool_arg_or(values.get(3).cloned(), false, "bytes.resize", span)?;
                let regular = lowered_bool_arg_or(values.get(4).cloned(), false, "bytes.resize", span)?;
                match bytes_module::resize(self.host_path(&path), size, create, exclusive, regular, span) {
                    Ok(()) => lowered_result_ok(LoweredValue::Unit), Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::BytesReadAt if (3..=4).contains(&values.len()) => {
                let regular = if values.len() == 4 { lowered_bool_arg_or(values.pop(), false, "bytes.read_at", span)? } else { false };
                let length = lowered_int_arg(values.pop(), "bytes.read_at", span)?;
                let offset = lowered_int_arg(values.pop(), "bytes.read_at", span)?;
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "bytes.read_at",
                    span,
                )?;
                match bytes_module::read_at(self.host_path(&path), offset, length, regular, span) {
                    Ok(bytes) => lowered_result_ok(LoweredValue::Bytes(bytes)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::BytesWriteAt if (3..=5).contains(&values.len()) => {
                let regular = lowered_bool_arg_or(values.get(4).cloned(), false, "bytes.write_at", span)?;
                let create =
                    lowered_bool_arg_or(values.get(3).cloned(), false, "bytes.write_at", span)?;
                let data_value = values.remove(2);
                let data = lowered_bytes_arg(&data_value, "bytes.write_at", span)?;
                let offset = lowered_int_arg(Some(values.remove(1)), "bytes.write_at", span)?;
                let path = lowered_path_arg(values.remove(0), "bytes.write_at", span)?;
                match bytes_module::write_at(self.host_path(&path), offset, data, create, regular, span) {
                    Ok(written) => lowered_result_ok(LoweredValue::Int(written)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::BytesZeroAt if (3..=5).contains(&values.len()) => {
                let regular = lowered_bool_arg_or(values.get(4).cloned(), false, "bytes.zero_at", span)?;
                let create =
                    lowered_bool_arg_or(values.get(3).cloned(), false, "bytes.zero_at", span)?;
                let length = lowered_int_arg(Some(values.remove(2)), "bytes.zero_at", span)?;
                let offset = lowered_int_arg(Some(values.remove(1)), "bytes.zero_at", span)?;
                let path = lowered_path_arg(values.remove(0), "bytes.zero_at", span)?;
                match bytes_module::zero_at(self.host_path(&path), offset, length, create, regular, span) {
                    Ok(written) => lowered_result_ok(LoweredValue::Int(written)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::EnvGet if values.len() == 1 => return self.eval_lowered_env_get_values(values, span),
            // `e"NAME" = value`: the parser admits only identifier names, and
            // the value converts like an `env (...)` overlay value. The change
            // lives in the evaluator environment, so the innermost enclosing
            // context scope undoes it and child processes inherit it.
            callable; RuntimeOp::EnvSet if values.len() == 2 => {
                let value = values.pop().expect("checked value length");
                let name = lowered_str_arg_owned(values.pop(), "", "env", span)?;
                let value = value_to_env_bytes(value.into_value(), span)?;
                self.check_env_write(span)?;
                self.env.insert(name.into_bytes(), value);
                LoweredValue::Unit
            }
            // Read the scoped environment overlay at invocation time. Only an
            // unset name selects a fallback; invalid names and bytes keep
            // their original error kinds.
            callable; RuntimeOp::EnvGetOr if values.len() == 1 || values.len() == 2 => {
                let fallback =
                    lowered_str_arg_owned(values.get(1).cloned(), "", "env.get_or", span)?;
                let key = match lowered_env_key_arg(values.first().cloned(), span)? {
                    Ok(key) => key,
                    Err(error) => return Ok(ControlFlow::Continue(error)),
                };
                let Some(value) = self.env.get_owned(key.as_bytes()) else {
                    return Ok(ControlFlow::Continue(lowered_result_ok(LoweredValue::Str(
                        fallback.into(),
                    ))));
                };
                match String::from_utf8(value) {
                    Ok(text) => lowered_result_ok(LoweredValue::Str(text.into())),
                    Err(_) => lowered_result_err_value(
                        RuntimeError::new("invalid-utf8", "environment value is not valid UTF-8")
                            .with_span(span),
                    ),
                }
            }
            callable; RuntimeOp::EnvBool if values.len() == 1 || values.len() == 2 => return self.eval_lowered_env_bool_values(values, span),
            callable; RuntimeOp::EnvPath if values.len() == 1 || values.len() == 2 => return self.eval_lowered_env_path_values(values, span),
            callable; RuntimeOp::EnvInt if values.len() == 1 || values.len() == 2 => return self.eval_lowered_env_int_values(values, span),
            callable; RuntimeOp::EnvEntries if values.is_empty() => {
                let items = self
                    .env
                    .snapshot()
                    .iter()
                    .map(|(name, value)| {
                        LoweredValue::Record(Arc::new(BTreeMap::from([
                            (Arc::from("name"), LoweredValue::Bytes(name.clone().into())),
                            (Arc::from("value"), LoweredValue::Bytes(value.clone().into())),
                        ])))
                    })
                    .collect();
                lowered_result_ok(LoweredValue::List(items))
            }
            callable; RuntimeOp::EnvList if values.is_empty() => return self.eval_lowered_env_list_values(values, span),
            callable; RuntimeOp::EnvPathList if values.is_empty() => {
                let paths = self.lowered_env_path_entries(span)?;
                LoweredValue::EnvPathList(super::EnvPathListSnapshot::from_environment(paths))
            }
            callable; RuntimeOp::EnvPathList if values.len() == 1 => return self.eval_lowered_env_path_list_values(values, span),
            internal; RuntimeOp::EnvPathPrepend if values.len() == 1 => {
                let path = lowered_path_arg(values.remove(0), "env.PATH.prepend", span)?;
                let mut entries = self.lowered_env_path_entries(span)?;
                entries.insert(0, path);
                self.lowered_set_env_path_entries(&entries, span)?;
                lowered_result_ok(LoweredValue::Unit)
            }
            internal; RuntimeOp::EnvPathAppend if values.len() == 1 => {
                let path = lowered_path_arg(values.remove(0), "env.PATH.append", span)?;
                let mut entries = self.lowered_env_path_entries(span)?;
                entries.push(path);
                self.lowered_set_env_path_entries(&entries, span)?;
                lowered_result_ok(LoweredValue::Unit)
            }
            internal; RuntimeOp::EnvPathPop if values.is_empty() => {
                let mut entries = self.lowered_env_path_entries(span)?;
                let Some(path) = entries.pop() else {
                    return Ok(ControlFlow::Continue(lowered_result_err_value(
                        RuntimeError::new("env-path-empty", "PATH is empty").with_span(span),
                    )));
                };
                self.lowered_set_env_path_entries(&entries, span)?;
                lowered_result_ok(LoweredValue::Path(path))
            }
            callable; RuntimeOp::EnvPathEntries if values.len() == 1 => return self.eval_lowered_env_path_entries_values(values, span),
            callable; RuntimeOp::YamlCompose | RuntimeOp::YamlSource if values.len() == 1 => {
                let text = lowered_str_value(&values[0]).ok_or_else(|| RuntimeError::new("type-error", "YAML source expected Str").with_span(span))?;
                lowered_runtime_result(crate::modules::codec::yaml_compose(text, op == RuntimeOp::YamlSource, span), span)?
            }
            callable; RuntimeOp::JsonDeclaredKeys | RuntimeOp::TomlDeclaredKeys if values.len() == 1 || values.len() == 2 => return self.eval_lowered_declared_keys_values(op, values, span),
            callable; RuntimeOp::CsvDecode | RuntimeOp::CsvEncode | RuntimeOp::CsvRead | RuntimeOp::CsvWrite => return self.eval_lowered_csv_values(op, values, span),
            callable; RuntimeOp::CodecDecodeAll | RuntimeOp::CodecDecodeAllBytes | RuntimeOp::CodecReadAll | RuntimeOp::CodecEncodeAll | RuntimeOp::CodecEncodeAllBytes => return self.eval_lowered_codec_sequence(op, values, span),
            callable; RuntimeOp::IniDecode | RuntimeOp::IniEncode | RuntimeOp::IniRead | RuntimeOp::IniWrite | RuntimeOp::CodecDecode | RuntimeOp::CodecDecodeBytes | RuntimeOp::CodecEncode | RuntimeOp::CodecEncodeBytes | RuntimeOp::CodecRead | RuntimeOp::CodecWrite | RuntimeOp::CodecFormats | RuntimeOp::YamlDecode | RuntimeOp::YamlEncode | RuntimeOp::YamlRead | RuntimeOp::YamlWrite | RuntimeOp::TomlDecode | RuntimeOp::TomlEncode | RuntimeOp::TomlRead | RuntimeOp::TomlWrite => return self.eval_lowered_codec_values(op, values, span),
            #[cfg(feature = "tools")]
            callable; RuntimeOp::SyntaxInspect if values.len() == 2 => {
                let groups = lowered_bool_arg_or(values.pop(), false, "syntax.inspect", span)?;
                let source = lowered_str_arg_owned(values.pop(), "", "syntax.inspect", span)?;
                let text = |value: String| LoweredValue::Str(value.into());
                let offset = |value: usize| LoweredValue::Int(i64::try_from(value).expect("parser offsets fit i64"));
                let string = |value: Option<String>| value.map_or(LoweredValue::Null, text);
                let (findings, diagnostics) = match crate::syntax::inspection::inspect(&source, crate::source::SourceId::new(0), groups) {
                    Ok(findings) => (findings.into_iter().map(|finding| {
                        LoweredValue::Record(Arc::new(BTreeMap::from([
                            (Arc::from("kind"), text(finding.kind.to_owned())),
                            (Arc::from("name"), string(finding.name)),
                            (Arc::from("import_binding"), string(finding.import_binding)),
                            (Arc::from("start"), offset(finding.start)),
                            (Arc::from("end"), offset(finding.end)),
                        ])))
                    }).collect(), Vec::new()),
                    Err(diagnostics) => (Vec::new(), diagnostics.into_iter().map(|diagnostic| {
                        let diagnostic = crate::syntax::inspection::SyntaxDiagnostic::from(diagnostic);
                        LoweredValue::Record(Arc::new(BTreeMap::from([
                            (Arc::from("severity"), text(diagnostic.severity.to_owned())),
                            (Arc::from("code"), string(diagnostic.code.map(str::to_owned))),
                            (Arc::from("message"), text(diagnostic.message)),
                            (Arc::from("start"), diagnostic.start.map_or(LoweredValue::Null, offset)),
                            (Arc::from("end"), diagnostic.end.map_or(LoweredValue::Null, offset)),
                        ])))
                    }).collect()),
                };
                LoweredValue::Record(Arc::new(BTreeMap::from([
                    (Arc::from("findings"), LoweredValue::List(findings)),
                    (Arc::from("diagnostics"), LoweredValue::List(diagnostics)),
                ])))
            }
            callable; RuntimeOp::JsonProject if values.len() == 2 => {
                let fields = lowered_str_list_runtime_arg(values.remove(1), "json.project", span)?;
                let Some(data) = lowered_bytes_value(&values[0]) else {
                    return Err(RuntimeError::new("type-error", "json.project expected Bytes").with_span(span));
                };
                match crate::modules::codec::project_json(data, fields, span) {
                    Ok(value) => lowered_result_ok(value),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::JsonDecode if values.len() == 1 => {
                let Some(text) = lowered_str_value(&values[0]) else {
                    return Err(
                        RuntimeError::new("type-error", "json.decode expected Str").with_span(span)
                    );
                };
                match crate::modules::codec::decode_json_into(text, span) {
                    Ok(value) => lowered_result_ok(value),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::JsonEncode if (1..=5).contains(&values.len()) => {
                let options = json_encoding(&values, 1, false, "json.encode", span)?;
                match super::json::encode_lowered(&values[0], &options, span) {
                    Ok(text) => lowered_result_ok(LoweredValue::Str(text.into())),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::JsonWrite if (2..=6).contains(&values.len()) => {
                let options = json_encoding(&values, 2, false, "json.write", span)?;
                let path = lowered_path_arg(values.remove(0), "json.write", span)?;
                match super::json::encode_lowered(&values[0], &options, span) {
                    Ok(text) => lowered_unit_result(fs_module::write_path(
                        self.host_path(&path),
                        text.as_bytes(),
                        span,
                    )),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::JsonWriteLines if (2..=4).contains(&values.len()) => {
                let options = json_encoding(&values, 2, true, "json.write_lines", span)?;
                let path = lowered_path_arg(values.remove(0), "json.write_lines", span)?;
                match super::json::encode_lowered_lines_for_write(&values[0], &options, span) {
                    Ok(text) => lowered_unit_result(fs_module::write_path(
                        self.host_path(&path),
                        text.as_bytes(),
                        span,
                    )),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::JsonGet if values.len() == 2 || values.len() == 3 => {
                let value = values[0].clone().into_value();
                let path = lowered_json_path_arg(&values[1], "json.get", span)?;
                match values.get(2) {
                    Some(fallback) => match json_module::json_path_get(&value, &path, span) {
                        Ok(found) => lowered_runtime_value(found, span)?,
                        Err(error) if error.kind == "json-path" => fallback.clone(),
                        Err(error) => return Err(error),
                    },
                    None => match json_module::json_path_get(&value, &path, span) {
                        Ok(found) => lowered_runtime_value(Value::ok(found), span)?,
                        Err(error) => lowered_result_err_value(error),
                    },
                }
            }
            callable; RuntimeOp::JsonRead if values.len() == 1 => {
                let LoweredValue::Path(path) = &values[0] else {
                    return Err(
                        RuntimeError::new("type-error", "json.read expected Path").with_span(span)
                    );
                };
                match json_module::read_json(&self.host_path(path), path, span) {
                    Ok(value) => lowered_result_ok(value),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::JsonRemove if values.len() == 2 => {
                let value = values[0].clone().into_value();
                let path = lowered_json_path_arg(&values[1], "json.remove", span)?;
                lowered_runtime_result(json_module::json_path_remove(&value, &path, span), span)?
            }
            callable; RuntimeOp::JsonSet if values.len() == 3 => {
                let value = values[0].clone().into_value();
                let path = lowered_json_path_arg(&values[1], "json.set", span)?;
                let replacement = values[2].clone().into_value();
                if let Err(error) = json_module::encode_json(&value, false, span) {
                    lowered_result_err_value(error)
                } else if let Err(error) = json_module::encode_json(&replacement, false, span) {
                    lowered_result_err_value(error)
                } else {
                    lowered_runtime_result(
                        json_module::json_path_set(&value, &path, replacement, span),
                        span,
                    )?
                }
            }
            callable; RuntimeOp::LinuxNetworkDump if values.is_empty() => return self.eval_lowered_linux_network_dump_values(values, span),
            callable; RuntimeOp::LinuxLinkUp if values.len() == 1 => {
                let interface = lowered_str_arg_owned(values.pop(), "", "linux.link_up", span)?;
                if !self.linux_fake_active() {
                    lowered_runtime_result(linux_module::link_up(&interface, span), span)?
                } else {
                    self.linux_fake_log("link_up", &[("interface", interface)], span)?;
                    lowered_result_ok(LoweredValue::Unit)
                }
            }
            callable; RuntimeOp::LinuxLinkDown if values.len() == 1 => {
                let interface = lowered_str_arg_owned(values.pop(), "", "linux.link_down", span)?;
                if !self.linux_fake_active() {
                    lowered_runtime_result(linux_module::link_down(&interface, span), span)?
                } else {
                    self.linux_fake_log("link_down", &[("iface", interface)], span)?;
                    lowered_result_ok(LoweredValue::Unit)
                }
            }
            callable; RuntimeOp::LinuxSetIpv4Address if values.len() == 3 => return self.eval_lowered_linux_set_ipv4_address_values(values, span),
            callable; RuntimeOp::LinuxFlushIpv4Addresses if values.len() == 1 => {
                let interface =
                    lowered_str_arg_owned(values.pop(), "", "linux.flush_ipv4_addresses", span)?;
                if !self.linux_fake_active() {
                    lowered_runtime_result(
                        linux_module::flush_ipv4_addresses(&interface, span),
                        span,
                    )?
                } else {
                    self.linux_fake_log("flush_ipv4_addresses", &[("iface", interface)], span)?;
                    lowered_result_ok(LoweredValue::Unit)
                }
            }
            callable; RuntimeOp::LinuxAddDefaultIpv4Route if values.len() == 1 || values.len() == 2 => return self.eval_lowered_linux_add_default_ipv4_route_values(values, span),
            callable; RuntimeOp::LinuxDelDefaultIpv4Route if values.len() == 2 => return self.eval_lowered_linux_del_default_ipv4_route_values(values, span),
            callable; RuntimeOp::MimeParse if values.len() == 1 => {
                let value = lowered_str_arg_owned(values.pop(), "", "mime.parse", span)?;
                match mime_module::parse(&value, span) {
                    Ok(value) => lowered_runtime_value(Value::ok(value), span)?,
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::MimeLookupExt if values.len() == 1 => {
                let ext = lowered_str_arg_owned(values.pop(), "", "mime.lookup_ext", span)?;
                lowered_runtime_value(mime_module::lookup_ext(&ext).unwrap_or(Value::Null), span)?
            }
            callable; RuntimeOp::MimeLookupPath if values.len() == 1 => {
                let path = lowered_path_arg(
                    values.pop().expect("checked value length"),
                    "mime.lookup_path",
                    span,
                )?;
                lowered_runtime_value(
                    mime_module::lookup_path(&path.display()).unwrap_or(Value::Null),
                    span,
                )?
            }
            callable; RuntimeOp::ModuleLoad if values.len() == 1 => return self.eval_lowered_module_load_values(values, span),
            callable; RuntimeOp::ModulePath if values.is_empty() => {
                self.sources.get(span.source_id).and_then(SourceFile::origin).map_or(
                    LoweredValue::Null,
                    |path| LoweredValue::Path(PathValue { bytes: path.as_os_str().as_bytes().to_vec() }),
                )
            }
            callable; RuntimeOp::NetValidateRootBundle if values.len() == 1 => {
                let pem = lowered_bytes_arg(&values[0], "net.validate_root_bundle", span)?;
                lowered_runtime_result(net_module::validate_root_bundle(pem, span).map(|()| Value::Unit), span)?
            }
            callable; RuntimeOp::NetParseRequestHead if values.len() == 1 => {
                let bytes = lowered_bytes_arg(&values[0], "net.parse_request_head", span)?;
                lowered_runtime_result(net_module::parse_request_head(bytes, span), span)?
            }
            callable; RuntimeOp::NetParseUrl if (1..=2).contains(&values.len()) => {
                let text = lowered_str_arg(&values[0], "net.parse_url", span)?;
                let base = match values.get(1) {
                    None | Some(LoweredValue::Null) => None,
                    Some(value) => Some(lowered_str_arg(value, "net.parse_url", span)?),
                };
                lowered_runtime_result(net_module::parse_url(text, base, span), span)?
            }
            callable; RuntimeOp::NetPool if values.len() <= 3 => return self.eval_lowered_net_pool_values(values, span),
            callable; RuntimeOp::NetClosePool if values.len() <= 1 => {
                let name = lowered_str_arg_owned(values.pop(), "default", "net.close_pool", span)?;
                self.net_agents.retain(|key, _| key.pool != name);
                lowered_result_ok(LoweredValue::Unit)
            }
            callable; RuntimeOp::NetCloseAllPools if values.is_empty() => {
                self.net_agents.clear();
                lowered_result_ok(LoweredValue::Unit)
            }
            callable; RuntimeOp::NetStart if values.len() == 1 => return self.eval_lowered_net_start_values(values, span),
            callable; RuntimeOp::NetListen | RuntimeOp::NetConnect | RuntimeOp::NetOpen | RuntimeOp::NetHttpRead | RuntimeOp::NetTcpAccept | RuntimeOp::NetTcpRecv | RuntimeOp::NetTcpSend | RuntimeOp::NetTcpSendSome | RuntimeOp::NetWaitReady | RuntimeOp::NetWaitAny | RuntimeOp::NetTcpShutdown | RuntimeOp::NetTcpTlsAccept | RuntimeOp::NetTcpTlsConnect | RuntimeOp::NetTcpAlpn | RuntimeOp::NetHttp2Client | RuntimeOp::NetHttp2Server | RuntimeOp::NetHttp2NextEvent | RuntimeOp::NetHttp2Request | RuntimeOp::NetHttp2Respond | RuntimeOp::NetHttp2Send | RuntimeOp::NetHttp2SendSome | RuntimeOp::NetHttp2SendTrailers | RuntimeOp::NetHttp2Reset | RuntimeOp::NetHttp2Pause | RuntimeOp::NetHttp2Finish | RuntimeOp::NetUdpBind | RuntimeOp::NetUdpSendTo | RuntimeOp::NetUdpRecvFrom | RuntimeOp::NetSocketClose | RuntimeOp::NetSocketCloseIfOpen => return self.eval_lowered_net_socket(op, values, span),
            callable; RuntimeOp::SshConnect if values.len() == 1 => return self.eval_lowered_ssh_connect_values(values, span),
            callable; RuntimeOp::SshConnectAll if values.len() == 1 => return self.eval_lowered_ssh_connect_all_values(values, span),
            callable; RuntimeOp::SshExec if values.len() == 3 => return self.eval_lowered_ssh_exec_values(values, span),
            callable; RuntimeOp::SshInfo if values.len() == 1 => return self.eval_lowered_ssh_info_values(values, span),
            callable; RuntimeOp::SshCertainty if values.len() == 1 => return self.eval_lowered_ssh_certainty_values(values, span),
            callable; RuntimeOp::SshClose | RuntimeOp::SshCloseIfOpen if values.len() == 1 => return self.eval_lowered_ssh_close_values(op, values, span),
            callable; RuntimeOp::DarwinHvVmCreate
                | RuntimeOp::DarwinHvVmDestroy
                | RuntimeOp::DarwinHvMaxVcpuCount
                | RuntimeOp::DarwinHvPageSize
                | RuntimeOp::DarwinHvVmMap
                | RuntimeOp::DarwinHvVmUnmap
                | RuntimeOp::DarwinHvVcpuCreate
                | RuntimeOp::DarwinHvVcpuDestroy
                | RuntimeOp::DarwinHvResume
                | RuntimeOp::DarwinHvExited
                | RuntimeOp::DarwinHvTakeExit
                | RuntimeOp::DarwinHvStop
                | RuntimeOp::DarwinHvGetReg
                | RuntimeOp::DarwinHvSetReg
                | RuntimeOp::DarwinHvGetSysReg
                | RuntimeOp::DarwinHvSetSysReg
                | RuntimeOp::DarwinHvGetSimdReg
                | RuntimeOp::DarwinHvSetSimdReg
                | RuntimeOp::DarwinHvRegisters
                | RuntimeOp::DarwinHvSysRegisters
                | RuntimeOp::DarwinHvSimdRegisters
                | RuntimeOp::DarwinHvSetPendingInterrupt
                | RuntimeOp::DarwinHvGetVtimerMask
                | RuntimeOp::DarwinHvSetVtimerMask
                | RuntimeOp::DarwinHvGetVtimerOffset
                | RuntimeOp::DarwinHvSetVtimerOffset
                | RuntimeOp::DarwinHvGetExecTime
                | RuntimeOp::DarwinHvGicConfig
                | RuntimeOp::DarwinHvGicCreate
                | RuntimeOp::DarwinHvGicDestroy
                | RuntimeOp::DarwinHvSetSpi
                | RuntimeOp::DarwinHvSetIrq
                | RuntimeOp::DarwinHvGicGetDistributorReg
                | RuntimeOp::DarwinHvGicSetDistributorReg
                | RuntimeOp::DarwinHvGicGetRedistributorReg
                | RuntimeOp::DarwinHvGicSetRedistributorReg
                | RuntimeOp::DarwinHvGicGetIccReg
                | RuntimeOp::DarwinHvGicSetIccReg => return self.eval_lowered_darwin_hv(op, values, span),
            callable; RuntimeOp::SqliteOpen | RuntimeOp::SqliteMemory => return self.eval_lowered_sqlite_open(op, values, span),
            callable; RuntimeOp::SqliteExecute | RuntimeOp::SqliteQuery | RuntimeOp::SqliteBegin | RuntimeOp::SqliteCommit | RuntimeOp::SqliteRollback | RuntimeOp::SqliteInTransaction | RuntimeOp::SqliteClose | RuntimeOp::SqliteCloseIfOpen => return self.eval_lowered_sqlite_call(op, values, span),
            callable; RuntimeOp::NetRequest if values.len() == 1 => return self.eval_lowered_net_request_values(values, span),
            callable; RuntimeOp::NetRequestMany if values.len() == 1 => return self.eval_lowered_net_request_many_values(values, span),
            callable; RuntimeOp::NetDownloadMany if values.len() == 1 => return self.eval_lowered_net_download_many_values(values, span),
            callable; RuntimeOp::NetDownload if values.len() == 1 => return self.eval_lowered_net_download_values(values, false, span),
            callable; RuntimeOp::NetDownloadAt if values.len() == 3 => return self.eval_lowered_net_download_values(values, true, span),
            callable; RuntimeOp::NetUpload if values.len() == 1 => return self.eval_lowered_net_upload_values(values, span),
            callable; RuntimeOp::PathAbsolute if values.len() == 1 => {
                let LoweredValue::Path(path) = values.pop().expect("checked value length") else {
                    return Err(
                        RuntimeError::new("type-error", "Path.absolute expected Path")
                            .with_span(span),
                    );
                };
                match path_absolute_value(&self.cwd, &path) {
                    Ok(path) => lowered_result_ok(LoweredValue::Path(path)),
                    Err(error) => lowered_result_err_value(error.with_span(span)),
                }
            }
            callable; RuntimeOp::PathParseBytes if values.len() == 1 => {
                let value = values.pop().expect("checked value length");
                let bytes = lowered_bytes_arg(&value, "Path.parse_bytes", span)?;
                match PathValue::new(bytes.to_vec()) {
                    Ok(path) => lowered_result_ok(LoweredValue::Path(path)),
                    Err(error) => lowered_result_err_value(error.with_span(span)),
                }
            }
            callable; RuntimeOp::PathParseSource if values.len() == 1 => {
                let bytes = match values.pop().expect("checked value length") {
                    LoweredValue::Str(text) => text.as_bytes().to_vec(),
                    LoweredValue::StrView(text) => text.as_str().as_bytes().to_vec(),
                    value => lowered_bytes_arg(&value, "Path conversion", span)?.to_vec(),
                };
                match PathValue::new(bytes) {
                    Ok(path) => lowered_result_ok(LoweredValue::Path(path)),
                    Err(error) => lowered_result_err_value(error.with_span(span)),
                }
            }
            callable; RuntimeOp::PatchApply
                if values.len() == 2 || values.len() == 3 || values.len() == 4 =>
            {
                let overwrite =
                    lowered_bool_arg_or(values.get(3).cloned(), false, "patch.apply", span)?;
                let strip_components = match values.get(2).cloned() {
                    Some(value) => lowered_int_arg(Some(value), "patch.apply", span)?,
                    None => 0,
                };
                let text = lowered_str_arg_owned(values.get(1).cloned(), "", "patch.apply", span)?;
                let root = lowered_path_arg(values.remove(0), "patch.apply", span)?;
                match patch_module::apply(
                    self.host_path(&root),
                    &text,
                    strip_components,
                    overwrite,
                    span,
                ) {
                    Ok(value) => lowered_runtime_value(value, span)?,
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::ProcessList if values.is_empty() => {
                lowered_runtime_stream_result(process_module::list_processes(span), span)?
            }
            callable; RuntimeOp::ProcessThreads if values.is_empty() || values.len() == 1 => {
                let pid = match values.pop() {
                    Some(value) => Some(lowered_int_arg(Some(value), "process.threads", span)?),
                    None => None,
                };
                lowered_runtime_stream_result(process_module::list_threads(pid, span), span)?
            }
            callable; RuntimeOp::ProcessCurrentPid if values.is_empty() => {
                lowered_result_ok(LoweredValue::Int(std::process::id() as i64))
            }
            callable; RuntimeOp::ProcessScriptPath if values.is_empty() => {
                match process_module::script_path(self.script_operand.as_deref(), span) {
                    Ok(path) => lowered_result_ok(LoweredValue::Path(path)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::ProcessStats if values.len() == 1 => {
                let pid = lowered_int_arg(values.pop(), "process.stats", span)?;
                lowered_runtime_result(process_module::process_stats(pid, span), span)?
            }
            callable; RuntimeOp::ProcessWhich if values.len() == 1 => return self.eval_lowered_process_which_values(values, span),
            callable; RuntimeOp::ProcessPort if values.len() == 1 => {
                let port = lowered_int_arg(values.pop(), "process.port", span)?;
                lowered_runtime_stream_result(process_module::port_processes(port, span), span)?
            }
            callable; RuntimeOp::ProcessPorts if values.is_empty() => {
                lowered_runtime_stream_result(process_module::listening_port_processes(span), span)?
            }
            callable; RuntimeOp::ProcessPortsForPid if values.len() == 1 => {
                let pid = lowered_int_arg(values.pop(), "process.ports", span)?;
                lowered_runtime_stream_result(process_module::pid_port_processes(pid, span), span)?
            }
            callable; RuntimeOp::ProcessSignal if values.len() == 1 => {
                let signal = lowered_str_arg_owned(values.pop(), "", "process.signal", span)?;
                lowered_runtime_result(
                    process_module::signal_info(&signal, span).map(process_module::signal_record),
                    span,
                )?
            }
            callable; RuntimeOp::ProcessKill if values.len() == 1 || values.len() == 2 => {
                self.eval_lowered_process_kill_values(values, span)?.0
            }
            callable; RuntimeOp::ProcessRun if matches!(values.len(), 1 | 2) => {
                let mask = lowered_optional_int_arg(values.get(1), "process.run", span)?;
                let mask = match module_process::parse_child_umask(mask) {
                    Ok(mask) => mask,
                    Err(error) => return Ok(ControlFlow::Continue(lowered_process_run_error(error.with_span(span)))),
                };
                let plan = lowered_command_arg(values.remove(0), "process.run", span)?;
                let mut invocation = self.invocation_from_command_plan(&plan, span)?;
                invocation.child_umask = mask;
                self.run_process_invocation(invocation, span)?
            }
            callable; RuntimeOp::ProcessWithCgroup if values.len() == 2 => module_process::with_cgroup(values, span)?,
            callable; RuntimeOp::ProcessWithConfinement if values.len() == 4 => module_process::with_confinement(values, span)?,
            callable; RuntimeOp::ProcessWithCredentials if values.len() == 4 => module_process::with_credentials(values, span)?,
            callable; RuntimeOp::ProcessCapture if matches!(values.len(), 1..=3) => self.eval_process_capture(values, span)?,
            callable; RuntimeOp::LinuxRunInNamespaces | RuntimeOp::LinuxNamespaces | RuntimeOp::LinuxRunConfined
                if self.linux_fake_active() =>
            {
                lowered_result_err_value(
                    RuntimeError::new(
                        "linux-fake-unsupported",
                        "namespace and confinement operations have no Linux fake implementation",
                    )
                    .with_span(span),
                )
            }
            callable; RuntimeOp::LinuxRunInNamespaces => self.eval_run_in_namespaces(values, span)?,
            callable; RuntimeOp::LinuxRunConfined => self.eval_run_confined(values, span)?,
            callable; RuntimeOp::LinuxNamespaces => {
                let pid = lowered_optional_int_arg(values.get(0), "linux.namespaces", span)?;
                lowered_runtime_result(linux_module::namespaces(pid, span), span)?
            }
            callable; RuntimeOp::ProcessSpawn if matches!(values.len(), 1 | 2) => return self.eval_lowered_process_spawn_values(values, span),
            callable; RuntimeOp::ProcessSpawnDuplex if values.len() == 2 => return self.eval_lowered_process_spawn_duplex_values(values, span),
            callable; RuntimeOp::ProcessWaitAny | RuntimeOp::ProcessWaitTimeout
                if values.len() == 1 || values.len() == 2 =>
            return self.eval_lowered_process_wait_any_values(op, values, span),
            callable; RuntimeOp::ProcessWaitReady if values.len() == 1 => return self.eval_lowered_process_wait_ready_values(values, span),
            callable; RuntimeOp::RegexCompile if values.len() == 1 => {
                let text = lowered_str_arg_owned(values.pop(), "", "regex.compile", span)?;
                match regex_module::compile(&text, span) {
                    Ok(regex) => lowered_result_ok(LoweredValue::Regex(Box::new(RegexValue {
                        pattern: text,
                        regex: Arc::new(regex),
                    }))),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::RegexCapturesBytes => {
                let pattern = lowered_str_arg_owned(values.first().cloned(), "", "regex.captures_bytes", span)?;
                let input = lowered_bytes_arg_or_empty(values.get(1).cloned(), "regex.captures_bytes", span)?;
                let offset = lowered_int_arg_or(values.get(2).cloned(), 0, "regex.captures_bytes", span)?;
                let extended = lowered_bool_arg_or(values.get(3).cloned(), false, "regex.captures_bytes", span)?;
                let ignore_case = lowered_bool_arg_or(values.get(4).cloned(), false, "regex.captures_bytes", span)?;
                match regex_module::captures_bytes(&pattern, &input, offset, extended, ignore_case, span) {
                    Ok(value) => lowered_result_ok(lowered_runtime_value(value, span)?), Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::RegexCapturesHostBytes => {
                let pattern = lowered_str_arg_owned(values.first().cloned(), "", "regex.captures_host_bytes", span)?;
                let input = lowered_bytes_arg_or_empty(values.get(1).cloned(), "regex.captures_host_bytes", span)?;
                let offset = lowered_int_arg_or(values.get(2).cloned(), 0, "regex.captures_host_bytes", span)?;
                let extended = lowered_bool_arg_or(values.get(3).cloned(), false, "regex.captures_host_bytes", span)?;
                let ignore_case = lowered_bool_arg_or(values.get(4).cloned(), false, "regex.captures_host_bytes", span)?;
                match regex_module::captures_host_bytes(&pattern, &input, offset, extended, ignore_case, span) {
                    Ok(value) => lowered_result_ok(lowered_runtime_value(value, span)?), Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::UnixReadFd => {
                let fd = lowered_int_arg(values.first().cloned(), "unix.read_fd", span)?;
                let max_bytes = lowered_int_arg(values.get(1).cloned(), "unix.read_fd", span)?;
                lowered_runtime_result(unix_module::read_fd(fd, max_bytes, span), span)?
            }
            callable; RuntimeOp::UnixWriteFd => {
                let fd = lowered_int_arg(values.first().cloned(), "unix.write_fd", span)?;
                let data = lowered_bytes_arg(values.get(1).ok_or_else(|| RuntimeError::new("type-error", "unix.write_fd expected Bytes").with_span(span))?, "unix.write_fd", span)?;
                lowered_runtime_result(unix_module::write_fd(fd, data, span), span)?
            }
            callable; RuntimeOp::UnixWriteAllFd => {
                let fd = lowered_int_arg(values.first().cloned(), "unix.write_all_fd", span)?;
                let data = lowered_bytes_arg(values.get(1).ok_or_else(|| RuntimeError::new("type-error", "unix.write_all_fd expected Bytes").with_span(span))?, "unix.write_all_fd", span)?;
                lowered_runtime_result(unix_module::write_all_fd(fd, data, span), span)?
            }
            callable; RuntimeOp::UnixSeekFd => {
                let fd = lowered_int_arg(values.first().cloned(), "unix.seek_fd", span)?;
                let offset = lowered_int_arg(values.get(1).cloned(), "unix.seek_fd", span)?;
                let whence = lowered_str_arg_owned(values.get(2).cloned(), "start", "unix.seek_fd", span)?;
                lowered_runtime_result(unix_module::seek_fd(fd, offset, &whence, span), span)?
            }
            callable; RuntimeOp::UnixReadAtFd => {
                let fd = lowered_int_arg(values.first().cloned(), "unix.read_at_fd", span)?;
                let offset = lowered_int_arg(values.get(1).cloned(), "unix.read_at_fd", span)?;
                let length = lowered_int_arg(values.get(2).cloned(), "unix.read_at_fd", span)?;
                lowered_runtime_result(unix_module::read_at_fd(fd, offset, length, span), span)?
            }
            callable; RuntimeOp::UnixWriteAtFd => {
                let fd = lowered_int_arg(values.first().cloned(), "unix.write_at_fd", span)?;
                let offset = lowered_int_arg(values.get(1).cloned(), "unix.write_at_fd", span)?;
                let data = lowered_bytes_arg(values.get(2).ok_or_else(|| RuntimeError::new("type-error", "unix.write_at_fd expected Bytes").with_span(span))?, "unix.write_at_fd", span)?;
                lowered_runtime_result(unix_module::write_at_fd(fd, offset, data, span), span)?
            }
            callable; RuntimeOp::UnixFsyncFd => {
                let fd = lowered_int_arg(values.first().cloned(), "unix.fsync_fd", span)?;
                lowered_runtime_result(unix_module::fsync_fd(fd, span), span)?
            }
            callable; RuntimeOp::UnixSyncDiskCacheFd => {
                let fd = lowered_int_arg(values.first().cloned(), "unix.sync_disk_cache_fd", span)?;
                lowered_runtime_result(unix_module::sync_disk_cache_fd(fd, span), span)?
            }
            callable; RuntimeOp::UnixFadvise => {
                let fd = lowered_int_arg(values.first().cloned(), "unix.fadvise", span)?;
                let offset = lowered_int_arg(values.get(1).cloned(), "unix.fadvise", span)?;
                let length = lowered_int_arg(values.get(2).cloned(), "unix.fadvise", span)?;
                let advice = lowered_str_arg_owned(values.get(3).cloned(), "", "unix.fadvise", span)?;
                lowered_runtime_result(unix_module::fadvise(fd, offset, length, &advice, span), span)?
            }
            callable; RuntimeOp::UnixCpuFeatures if values.is_empty() => {
                lowered_runtime_value(unix_module::cpu_features(), span)?
            }
            callable; RuntimeOp::RegexFindBytes if (2..=4).contains(&values.len()) => {
                let pattern = lowered_str_arg_owned(values.first().cloned(), "", "regex.find_bytes", span)?;
                let input = lowered_bytes_arg_or_empty(values.get(1).cloned(), "regex.find_bytes", span)?;
                let extended = lowered_bool_arg_or(values.get(2).cloned(), false, "regex.find_bytes", span)?;
                let ignore_case = lowered_bool_arg_or(values.get(3).cloned(), false, "regex.find_bytes", span)?;
                match regex_module::find_bytes(&pattern, &input, extended, ignore_case, span) {
                    Ok(found) => lowered_result_ok(lowered_runtime_value(found, span)?),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::LocaleNumericInfo | RuntimeOp::LocaleTimeInfo => {
                let api = if op == RuntimeOp::LocaleNumericInfo { "system.locale_numeric_info" } else { "system.locale_time_info" };
                let name = lowered_str_arg_owned(values.first().cloned(), "", api, span)?;
                let result = if op == RuntimeOp::LocaleNumericInfo {
                    crate::modules::locale::numeric_info(&name, span)
                } else {
                    crate::modules::locale::time_info(&name, span)
                };
                lowered_runtime_result(result, span)?
            }
            callable; RuntimeOp::NumericLongDoublePrecision => LoweredValue::Int(crate::modules::numeric::precision()),
            callable; RuntimeOp::NumericParseLongDouble => {
                let text = lowered_str_arg_owned(values.first().cloned(), "", "system.parse_long_double", span)?;
                lowered_runtime_result(crate::modules::numeric::parse(&text, span), span)?
            }
            callable; RuntimeOp::NumericFormatLongDouble => {
                let text = lowered_str_arg_owned(values.first().cloned(), "", "system.format_long_double", span)?;
                let conversion = lowered_str_arg_owned(values.get(1).cloned(), "", "system.format_long_double", span)?;
                let precision = match values.get(2) {
                    None | Some(LoweredValue::Null) => None,
                    _ => Some(lowered_int_arg(values.get(2).cloned(), "system.format_long_double", span)?),
                };
                let alternate = lowered_bool_arg_or(values.get(3).cloned(), false, "system.format_long_double", span)?;
                lowered_runtime_result(crate::modules::numeric::format(&text, &conversion, precision, alternate, span), span)?
            }
            callable; RuntimeOp::CompressionTransform => {
                let source = match values.first().cloned() { None | Some(LoweredValue::Null) => None, Some(value) => Some(lowered_path_arg(value, "compression.transform", span)?) };
                let destination = match values.get(1).cloned() { None | Some(LoweredValue::Null) => None, Some(value) => Some(lowered_path_arg(value, "compression.transform", span)?) };
                let source = source.as_ref().map(|path| self.host_path(path));
                let destination = destination.as_ref().map(|path| self.host_path(path));
                let format = lowered_str_arg_owned(values.get(2).cloned(), "gzip", "compression.transform", span)?;
                let request = crate::modules::compression::TransformRequest {
                    source: source.as_deref(), destination: destination.as_deref(), format: &format,
                    decode: lowered_bool_arg_or(values.get(3).cloned(), false, "compression.transform", span)?,
                    level: lowered_int_arg_or(values.get(4).cloned(), 6, "compression.transform", span)?,
                    test: lowered_bool_arg_or(values.get(5).cloned(), false, "compression.transform", span)?,
                    metadata: lowered_bool_arg_or(values.get(6).cloned(), true, "compression.transform", span)?,
                    overwrite: lowered_bool_arg_or(values.get(7).cloned(), false, "compression.transform", span)?,
                    pass_through: lowered_bool_arg_or(values.get(8).cloned(), false, "compression.transform", span)?,
                };
                self.flush_stdout_checked(span)?;
                match crate::modules::compression::transform(request, span) {
                    Ok(()) => lowered_result_ok(LoweredValue::Unit), Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::CompressionGzipName => {
                let source = lowered_path_arg(unix_require_arg(values.first().cloned(), "compression.gzip_name", span)?, "compression.gzip_name", span)?;
                match crate::modules::compression::gzip_name(&self.host_path(&source), span) {
                    Ok(path) => lowered_result_ok(match path { Some(path) => lowered_runtime_value(Value::Path(path_value_from_pathbuf(path)?), span)?, None => LoweredValue::Null }),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::CompressionCompress if (2..=4).contains(&values.len()) => self.eval_lowered_compression_compress(values, span)?,
            callable; RuntimeOp::CompressionDecompress if (3..=4).contains(&values.len()) => self.eval_lowered_compression_decompress(values, span)?,
            callable; RuntimeOp::LinuxSample => {
                let root = match values.first().cloned() { None | Some(LoweredValue::Null) => None, Some(value) => Some(lowered_path_arg(value, "linux.sample", span)?) };
                let root = root.as_ref().map(|path| self.host_path(path));
                match linux_module::sampling::sample(root.as_deref(), span) {
                    Ok(value) => lowered_result_ok(lowered_runtime_value(value, span)?), Err(error) => lowered_result_err_value(error),
                }
            }
            callable; RuntimeOp::UnixPollFd if (2..=3).contains(&values.len()) => {
                let fd = lowered_int_arg(values.first().cloned(), "unix.poll_fd", span)?;
                let events = lowered_str_list_arg(values.get(1).cloned(), "unix.poll_fd", span)?;
                let timeout = lowered_int_arg_or(values.get(2).cloned(), 0, "unix.poll_fd", span)?;
                lowered_runtime_value(self.poll_fd_until(fd, &events, timeout, span)?, span)?
            }
            // Lowering builds both from the checked call; these are what a
            // call that reaches the module operation itself evaluates to.
            callable; RuntimeOp::SetEmpty if values.is_empty() => {
                LoweredValue::Set(Arc::new(std::collections::BTreeSet::new()))
            }
            callable; RuntimeOp::SetFrom if values.len() == 1 => match values.pop() {
                Some(LoweredValue::List(items)) => {
                    super::set::lowered_set_from_items(&items, span)?
                }
                Some(LoweredValue::SharedList(items)) => {
                    super::set::lowered_set_from_items(&items, span)?
                }
                Some(LoweredValue::DenseList(items)) => {
                    super::set::lowered_set_from_items(&items.to_values(), span)?
                }
                _ => {
                    return Err(
                        RuntimeError::new("type-error", "set.from expected a list").with_span(span)
                    );
                }
            },
            callable; RuntimeOp::ShlexQuote if values.len() == 1 => {
                let text = lowered_str_arg_owned(values.pop(), "", "shlex.quote", span)?;
                LoweredValue::Str(shlex::quote(&text).into())
            }
            callable; RuntimeOp::ShlexSplit if values.len() == 1 => {
                let text = lowered_str_arg_owned(values.pop(), "", "shlex.split", span)?;
                match shlex::split(&text) {
                    Ok(words) => lowered_result_ok(LoweredValue::List(
                        words.into_iter().map(|word| LoweredValue::Str(word.into())).collect(),
                    )),
                    Err(message) => lowered_result_err_value(
                        RuntimeError::new("shlex-split", message).with_span(span),
                    ),
                }
            }
            callable; RuntimeOp::ShlexJoin if values.len() == 1 => {
                let dense;
                let argv = match values.first() {
                    Some(LoweredValue::List(items)) => items.as_slice(),
                    Some(LoweredValue::SharedList(items)) => items.as_slice(),
                    Some(LoweredValue::DenseList(items)) => { dense = items.to_values(); dense.as_slice() }
                    _ => return Err(
                        RuntimeError::new("type-error", "shlex.join expected List[Str]").with_span(span),
                    ),
                };
                let joined = shlex::join(argv, |word| {
                    lowered_str_value(word).ok_or_else(|| {
                        RuntimeError::new(
                            "type-error",
                            format!("shlex.join expected List[Str], found List containing {}", word.type_name()),
                        )
                        .with_span(span)
                    })
                })?;
                LoweredValue::Str(joined.into())
            }
            callable; RuntimeOp::SystemHostname if values.is_empty() => lowered_runtime_result(
                system::hostname(span).map(|hostname| Value::Str(hostname.into())),
                span,
            )?,
            callable; RuntimeOp::SystemUname if values.is_empty() => {
                lowered_runtime_result(system::uname(span), span)?
            }
            callable; RuntimeOp::SystemMemory if values.is_empty() => {
                lowered_runtime_result(system::memory(span), span)?
            }
            callable; RuntimeOp::SystemExecutionUnits if values.is_empty() => {
                lowered_runtime_result(system::execution_units(span), span)?
            }
            callable; RuntimeOp::SystemOsRelease if values.is_empty() => {
                lowered_runtime_result(system::os_release(span), span)?
            }
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestOk if values.len() == 1 || values.len() == 2 => {
                let message = lowered_str_arg_owned(
                    values.get(1).cloned(),
                    "condition was false",
                    "test.ok",
                    span,
                )?;
                let Some(LoweredValue::Bool(condition)) = values.first() else {
                    return Err(
                        RuntimeError::new("type-error", "test.ok expected Bool").with_span(span)
                    );
                };
                if *condition {
                    lowered_result_ok(LoweredValue::Unit)
                } else {
                    lowered_runtime_value(test_failure(message), span)?
                }
            }
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestEq if values.len() == 2 || values.len() == 3 => {
                let equal = crate::runtime::eval::lowered_values_semantically_equal(
                    &values[0], &values[1],
                );
                let left = values[0].clone().into_value();
                let right = values[1].clone().into_value();
                let message = lowered_str_arg_owned(values.get(2).cloned(), "", "test.eq", span)?;
                if equal {
                    lowered_result_ok(LoweredValue::Unit)
                } else {
                    let detail = if message.is_empty() {
                        format!(
                            "expected equality, left={}, right={}",
                            display_value(&left, span)?,
                            display_value(&right, span)?
                        )
                    } else {
                        message
                    };
                    lowered_runtime_value(test_failure(detail), span)?
                }
            }
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestNe if values.len() == 2 || values.len() == 3 => {
                let equal = crate::runtime::eval::lowered_values_semantically_equal(
                    &values[0], &values[1],
                );
                let left = values[0].clone().into_value();
                let message = lowered_str_arg_owned(values.get(2).cloned(), "", "test.ne", span)?;
                if !equal {
                    lowered_result_ok(LoweredValue::Unit)
                } else {
                    let detail = if message.is_empty() {
                        format!("expected inequality, both={}", display_value(&left, span)?)
                    } else {
                        message
                    };
                    lowered_runtime_value(test_failure(detail), span)?
                }
            }
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestErrorKind if values.len() == 2 || values.len() == 3 => return self.eval_lowered_test_error_kind_values(values, span),
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestFail if values.is_empty() || values.len() == 1 => {
                let message =
                    lowered_str_arg_owned(values.pop(), "test failed", "test.fail", span)?;
                lowered_runtime_value(test_failure(message), span)?
            }
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestSkip if values.is_empty() || values.len() == 1 => {
                let message =
                    lowered_str_arg_owned(values.pop(), "test skipped", "test.skip", span)?;
                lowered_runtime_value(
                    Value::err(Value::Error(Box::new(RuntimeError::new(
                        "test-skip",
                        message,
                    )))),
                    span,
                )?
            }
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestTimeout if values.len() == 2 => {
                let limit = lowered_duration_arg(values.pop(), "test.timeout", span)?;
                lowered_record_arg(values.pop(), "test.timeout", span)?;
                if let Some(cancellation) = &self.test_cancellation {
                    cancellation.request_timeout(Duration::from_millis(limit.millis));
                }
                LoweredValue::Unit
            }
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestTempPath if values.len() == 1 || values.len() == 2 => {
                let ctx = lowered_record_arg(values.first().cloned(), "test.temp_path", span)?;
                let name =
                    lowered_str_arg_owned(values.get(1).cloned(), "", "test.temp_path", span)?;
                LoweredValue::Path(test_temp_path(self, &ctx, &name, span)?)
            }
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestTempDir if values.len() == 1 || values.len() == 2 => {
                let ctx = lowered_record_arg(values.first().cloned(), "test.temp_dir", span)?;
                let name =
                    lowered_str_arg_owned(values.get(1).cloned(), "", "test.temp_dir", span)?;
                let path = test_temp_path(self, &ctx, &name, span)?;
                match create_host_dir_all(&self.host_path(&path), "test-temp", span) {
                    Ok(()) => lowered_result_ok(LoweredValue::Path(path)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestTempFile if (1..=3).contains(&values.len()) => {
                let ctx = lowered_record_arg(values.first().cloned(), "test.temp_file", span)?;
                let name =
                    lowered_str_arg_owned(values.get(1).cloned(), "", "test.temp_file", span)?;
                let contents =
                    lowered_bytes_arg_or_empty(values.get(2).cloned(), "test.temp_file", span)?;
                let path = test_temp_path(self, &ctx, &name, span)?;
                let host_path = self.host_path(&path);
                if let Some(parent) = host_path.parent()
                    && let Err(error) = create_host_dir_all(parent, "test-temp", span)
                {
                    return Ok(ControlFlow::Continue(lowered_result_err_value(error)));
                }
                match crate::modules::fs::write_path(host_path, &contents, span) {
                    Ok(()) => lowered_result_ok(LoweredValue::Path(path)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestMock if (4..=5).contains(&values.len()) => return self.eval_lowered_test_mock_values(op, values, span),
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestLinuxFake | RuntimeOp::TestUnixFake
                if values.len() == 1 || values.len() == 2 =>
            return self.eval_lowered_test_linux_fake_values(op, values, span),
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestCalls if values.len() == 1 || values.len() == 2 => {
                let _ctx = lowered_record_arg(values.first().cloned(), "test.calls", span)?;
                let op = lowered_str_arg_owned(values.get(1).cloned(), "", "test.calls", span)?;
                let recorded = self.test_host_effects.as_ref().map_or_else(Vec::new, |effects| {
                    effects.lock().expect("test host effects").calls.iter()
                        .filter(|call| op.is_empty() || call.op == op)
                        .cloned().collect()
                });
                let mut calls = Vec::with_capacity(recorded.len());
                for call in recorded {
                    let args = lowered_runtime_value(Value::Record(call.args), span)?;
                    calls.push(LoweredValue::Record(Arc::new(BTreeMap::from([
                        (Arc::from("op"), LoweredValue::Str(call.op.as_str().into())),
                        (Arc::from("args"), args),
                    ]))));
                }
                LoweredValue::List(calls)
            }
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestRunScript if (2..=6).contains(&values.len()) => return self.eval_lowered_test_run_script_values(values, span),
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestRunXsh if (2..=7).contains(&values.len()) => return self.eval_lowered_test_run_xsh_values(values, span),
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestRunXshtTrace if (2..=7).contains(&values.len()) => return self.eval_lowered_test_run_xsht_trace_values(values, span),
            #[cfg(feature = "native-tests")]
            callable; RuntimeOp::TestExpect if (3..=9).contains(&values.len()) => return self.eval_lowered_test_expect_values(values, span),
            callable; RuntimeOp::TuiLeftPad if values.len() == 2 => {
                let width = lowered_int_arg(values.pop(), "tui.left_pad", span)?;
                let text = lowered_str_arg_owned(values.pop(), "", "tui.left_pad", span)?;
                LoweredValue::Str(tui::left_pad(&text, width).into())
            }
            callable; RuntimeOp::TuiRightPad if values.len() == 2 => {
                let width = lowered_int_arg(values.pop(), "tui.right_pad", span)?;
                let text = lowered_str_arg_owned(values.pop(), "", "tui.right_pad", span)?;
                LoweredValue::Str(tui::right_pad(&text, width).into())
            }
            callable; RuntimeOp::TuiCellWidth if values.len() == 1 => {
                let text = lowered_str_arg_owned(values.pop(), "", "tui.cell_width", span)?;
                LoweredValue::Int(tui::cell_width(&text))
            }
            callable; RuntimeOp::TuiCellClip if values.len() == 2 => {
                let width = lowered_int_arg(values.pop(), "tui.cell_clip", span)?;
                let text = lowered_str_arg_owned(values.pop(), "", "tui.cell_clip", span)?;
                LoweredValue::Str(tui::cell_clip(&text, width).into())
            }
            callable; RuntimeOp::TuiCellSlice if values.len() == 3 => {
                let width = lowered_int_arg(values.pop(), "tui.cell_slice", span)?;
                let start = lowered_int_arg(values.pop(), "tui.cell_slice", span)?;
                let text = lowered_str_arg_owned(values.pop(), "", "tui.cell_slice", span)?;
                LoweredValue::Str(tui::cell_slice(&text, start, width).into())
            }
            callable; RuntimeOp::TuiCellLeftPad if values.len() == 2 => {
                let width = lowered_int_arg(values.pop(), "tui.cell_left_pad", span)?;
                let text = lowered_str_arg_owned(values.pop(), "", "tui.cell_left_pad", span)?;
                LoweredValue::Str(tui::cell_left_pad(&text, width).into())
            }
            callable; RuntimeOp::TuiCellRightPad if values.len() == 2 => {
                let width = lowered_int_arg(values.pop(), "tui.cell_right_pad", span)?;
                let text = lowered_str_arg_owned(values.pop(), "", "tui.cell_right_pad", span)?;
                LoweredValue::Str(tui::cell_right_pad(&text, width).into())
            }
            callable; RuntimeOp::TuiSafeSingleLine if values.len() == 1 => {
                let text = lowered_str_arg_owned(values.pop(), "", "tui.safe_single_line", span)?;
                LoweredValue::Str(tui::safe_single_line(&text).into())
            }
            callable; RuntimeOp::TuiReadSecret if values.len() == 1 => {
                let prompt = lowered_str_arg_owned(values.pop(), "", "tui.read_secret", span)?;
                match tui::read_secret(&prompt) {
                    Ok(secret) => lowered_result_ok(LoweredValue::Str(secret.into())),
                    Err(error) => lowered_result_err_value(
                        RuntimeError::host("tui.read_secret", &error).with_span(span),
                    ),
                }
            }
        }
        post_unix_rows {
            callable; RuntimeOp::UserCurrent if values.is_empty() => {
                lowered_runtime_result(user_module::current(span), span)?
            }
            callable; RuntimeOp::UserGroups if (1..=2).contains(&values.len()) => {
                let name = lowered_str_arg_owned(values.get(0).cloned(), "", "user.groups", span)?;
                let gid = lowered_optional_int_arg(values.get(1), "user.groups", span)?;
                lowered_runtime_result(user_module::groups(&name, gid, span), span)?
            }
            callable; RuntimeOp::UserLookup if values.len() == 1 => {
                let name = lowered_str_arg_owned(values.pop(), "", "user.lookup", span)?;
                lowered_runtime_result(user_module::lookup(&name, span), span)?
            }
            callable; RuntimeOp::UserByUid if values.len() == 1 => {
                let uid = lowered_int_arg(values.pop(), "user.by_uid", span)?;
                lowered_runtime_result(
                    user_module::uid_from_i64(uid, span)
                        .and_then(|uid| user_module::by_uid(uid, span)),
                    span,
                )?
            }
            callable; RuntimeOp::UserAdd if (1..=6).contains(&values.len()) => return self.eval_lowered_user_add_values(values, span),
            callable; RuntimeOp::UserRemove if values.len() == 1 || values.len() == 2 => {
                let remove_home =
                    lowered_bool_arg_or(values.get(1).cloned(), false, "user.remove", span)?;
                let name = lowered_str_arg_owned(values.first().cloned(), "", "user.remove", span)?;
                lowered_runtime_result(user_module::remove(&name, remove_home, span), span)?
            }
            callable; RuntimeOp::UtilsCache if values.len() == 1 || values.len() == 2 => return self.eval_lowered_utils_cache_values(values, span),
            callable; RuntimeOp::LinuxWriteDevice if values.len() == 2 => return self.eval_lowered_linux_write_device_values(values, span),
            callable; RuntimeOp::LinuxReadDevice if values.len() == 3 => return self.eval_lowered_linux_read_device_values(values, span),
        }
        tail_rows {
            fallback; _ => {
                return Err(RuntimeError::new(
                    "unsupported-call",
                    "unsupported lowered module call",
                )
                .with_span(span));
            }        }
    }

    fn lowered_env_path_entries(&self, span: Span) -> Result<Vec<PathValue>, RuntimeError> {
        let value = self.env.get_owned(b"PATH").unwrap_or_default();
        let os = std::ffi::OsString::from_vec(value);
        std::env::split_paths(&os)
            .map(|pathbuf| path_value_from_pathbuf(pathbuf).map_err(|error| error.with_span(span)))
            .collect::<Result<Vec<_>, _>>()
    }

    fn lowered_set_env_path_entries(
        &mut self,
        entries: &[PathValue],
        span: Span,
    ) -> Result<(), RuntimeError> {
        let pathbufs: Vec<PathBuf> = entries.iter().map(pathbuf_from_path_value).collect();
        let value = std::env::join_paths(&pathbufs)
            .map_err(|_| RuntimeError::new("invalid-path", "PATH entry contains invalid bytes"))?
            .as_os_str()
            .as_bytes()
            .to_vec();
        self.check_env_write(span)?;
        self.env.insert(b"PATH".to_vec(), value);
        Ok(())
    }

    /// `omitted` lists the positions whose argument was not supplied even
    /// though a later one was; each takes the parameter's default, as a
    /// position past the end of `args` does.
    fn try_bind_lowered_runtime_args(
        &mut self,
        lowered: &FunctionHeader,
        args: &[Value],
        omitted: &[usize],
    ) -> Option<Vec<LoweredValue>> {
        let values = if let Some(rest_index) = lowered_rest_index(lowered) {
            if args.len() < lowered_required_arg_count(lowered)
                || lowered.param_kinds[rest_index]
                    != LoweredParamKind::Typed(LoweredType::List)
            {
                return None;
            }
            let mut values = Vec::with_capacity(lowered.params.len());
            for (index, kind) in lowered.param_kinds.iter().copied().enumerate() {
                if index == rest_index {
                    let value = LoweredValue::List(
                        args.get(index..)
                            .unwrap_or(&[])
                            .iter()
                            .map(lowered_value_from_runtime_any)
                            .collect::<Option<Vec<_>>>()?,
                    );
                    if !lowered_value_matches_param(
                        lowered,
                        index,
                        LoweredParamKind::Typed(LoweredType::List),
                        &value,
                        None,
                    ) {
                        return None;
                    }
                    values.push(value);
                    break;
                }
                match args.get(index).filter(|_| !omitted.contains(&index)) {
                    Some(value) => {
                        if !lowered_runtime_arg_matches_param(lowered, index, value) {
                            return None;
                        }
                        values.push(lowered_param_value_from_runtime(value, kind)?);
                    }
                    None => values.push(lowered.param_defaults.get(index)?.clone()?),
                }
            }
            values
        } else {
            if args.len() < lowered_required_arg_count(lowered) || args.len() > lowered.params.len()
            {
                return None;
            }
            let mut values = Vec::with_capacity(lowered.params.len());
            for (index, kind) in lowered.param_kinds.iter().copied().enumerate() {
                match args.get(index).filter(|_| !omitted.contains(&index)) {
                    Some(value) => {
                        if !lowered_runtime_arg_matches_param(lowered, index, value) {
                            return None;
                        }
                        values.push(lowered_param_value_from_runtime(value, kind)?);
                    }
                    None => values.push(lowered.param_defaults.get(index)?.clone()?),
                }
            }
            values
        };
        if values.iter().enumerate().any(|(index, value)| {
            lowered.param_unsigned.get(index).copied().unwrap_or(false)
                && !lowered_value_matches_param(lowered, index, lowered.param_kinds[index], value, None)
        }) {
            return None;
        }
        Some(self.lowered_call_slots(lowered, values))
    }

    fn bind_lowered_values(
        &mut self,
        lowered: &FunctionHeader,
        args: &[LoweredValue],
        span: Span,
        program: Option<&super::indexed::full::FullProgram>,
    ) -> Result<Vec<LoweredValue>, RuntimeError> {
        let values = if let Some(rest_index) = lowered_rest_index(lowered) {
            if args.len() < lowered_required_arg_count(lowered)
                || lowered.param_kinds[rest_index]
                    != LoweredParamKind::Typed(LoweredType::List)
            {
                return Err(RuntimeError::new(
                    "arity",
                    lowered_call_arity_message(lowered, args.len()),
                )
                .with_span(span));
            }
            let mut values = Vec::with_capacity(lowered.params.len());
            for (index, kind) in lowered.param_kinds.iter().copied().enumerate() {
                if index == rest_index {
                    let value = LoweredValue::List(args.get(index..).unwrap_or(&[]).to_vec());
                    if !lowered_value_matches_param(
                        lowered,
                        index,
                        LoweredParamKind::Typed(LoweredType::List),
                        &value,
                        program,
                    ) {
                        return Err(RuntimeError::new(
                            "type-error",
                            format!(
                                "lowered call expected {}, found List",
                                lowered_param_type_name(
                                    lowered,
                                    index,
                                    LoweredParamKind::Typed(LoweredType::List),
                                )
                            ),
                        )
                        .with_span(span));
                    }
                    values.push(value);
                    break;
                }
                match args.get(index) {
                    Some(value) => {
                        let value = lowered_map_argument(kind, value);
                        if !lowered_value_matches_param(lowered, index, kind, &value, program) {
                            return Err(RuntimeError::new(
                                "type-error",
                                format!(
                                    "lowered call expected {}, found {}",
                                    lowered_param_type_name(lowered, index, kind),
                                    value.type_name()
                                ),
                            )
                            .with_span(span));
                        }
                        values.push(value.into_owned());
                    }
                    None => {
                        let Some(Some(default)) = lowered.param_defaults.get(index) else {
                            return Err(RuntimeError::new(
                                "arity",
                                lowered_call_arity_message(lowered, args.len()),
                            )
                            .with_span(span));
                        };
                        values.push(default.clone());
                    }
                }
            }
            values
        } else {
            if args.len() < lowered_required_arg_count(lowered) || args.len() > lowered.params.len()
            {
                return Err(RuntimeError::new(
                    "arity",
                    lowered_call_arity_message(lowered, args.len()),
                )
                .with_span(span));
            }
            let mut values = Vec::with_capacity(lowered.params.len());
            for (index, kind) in lowered.param_kinds.iter().copied().enumerate() {
                match args.get(index) {
                    Some(value) => {
                        let value = lowered_map_argument(kind, value);
                        if !lowered_value_matches_param(lowered, index, kind, &value, program) {
                            return Err(RuntimeError::new(
                                "type-error",
                                format!(
                                    "lowered call expected {}, found {}",
                                    lowered_param_type_name(lowered, index, kind),
                                    value.type_name()
                                ),
                            )
                            .with_span(span));
                        }
                        values.push(value.into_owned());
                    }
                    None => {
                        let Some(Some(default)) = lowered.param_defaults.get(index) else {
                            return Err(RuntimeError::new(
                                "arity",
                                lowered_call_arity_message(lowered, args.len()),
                            )
                            .with_span(span));
                        };
                        values.push(default.clone());
                    }
                }
            }
            values
        };
        for (index, value) in values.iter().enumerate() {
            if lowered.param_unsigned.get(index).copied().unwrap_or(false)
                && !lowered_value_matches_param(lowered, index, lowered.param_kinds[index], value, program)
            {
                return Err(RuntimeError::new(
                    "type-error",
                    format!(
                        "lowered call expected {}, found {}",
                        lowered_param_type_name(lowered, index, lowered.param_kinds[index]),
                        value.type_name()
                    ),
                )
                .with_span(span));
            }
        }
        Ok(self.lowered_call_slots(lowered, values))
    }

    fn bind_lowered_values_owned(
        &mut self,
        lowered: &FunctionHeader,
        mut args: Vec<LoweredValue>,
        span: Span,
        program: Option<&super::indexed::full::FullProgram>,
    ) -> Result<Vec<LoweredValue>, RuntimeError> {
        if lowered_rest_index(lowered).is_none()
            && args.len() == lowered.params.len()
        {
            for (value, kind) in args.iter_mut().zip(lowered.param_kinds.iter().copied()) {
                if kind == LoweredParamKind::Typed(LoweredType::Map)
                    && super::lowered_ops::is_string_keyed_record(value)
                {
                    *value = super::lowered_ops::published_map(std::mem::replace(
                        value,
                        LoweredValue::Int(0),
                    ));
                }
            }
            if lowered
                .param_kinds
                .iter()
                .copied()
                .enumerate()
                .all(|(index, kind)| lowered_value_matches_param(lowered, index, kind, &args[index], program))
            {
                // A fully bound call owns its evaluated arguments. Use that vector
                // as the frame slots so the binding step need not copy the values.
                args.resize_with(lowered.slot_count, || LoweredValue::Int(0));
                return Ok(args);
            }
        }
        self.bind_lowered_values(lowered, &args, span, program)
    }

    fn lowered_call_slots(
        &mut self,
        lowered: &FunctionHeader,
        values: Vec<LoweredValue>,
    ) -> Vec<LoweredValue> {
        let mut slots = self.take_lowered_slots(lowered.slot_count);
        for (slot, value) in values.into_iter().enumerate() {
            slots[slot] = value;
        }
        slots
    }

    fn hydrate_lowered_captures(
        &mut self,
        lowered: &FunctionHeader,
        slots: &mut [LoweredValue],
        call_span: Span,
    ) -> Result<(), RuntimeError> {
        if self.captures_only_script_arguments(lowered) {
            slots[lowered.captures[0].slot] = self.script_arguments.lowered();
            return Ok(());
        }
        for (slot, value) in self.lowered_capture_values(lowered, call_span)? {
            slots[slot] = value;
        }
        Ok(())
    }

    #[inline]
    fn captures_only_script_arguments(&self, header: &FunctionHeader) -> bool {
        header.script_argument_word.is_some_and(|word| self.script_arguments.matches_word(word))
    }

    #[inline]
    fn validate_unused_scalar_captures(&self, header: &FunctionHeader, span: Span) -> Result<(), RuntimeError> {
        if header.captures.is_empty() { return Ok(()); }
        // The verified leaf reads only its integer parameters. An immutable
        // argument list of the checked word type needs no lowered slot.
        if self.captures_only_script_arguments(header) { return Ok(()); }
        self.lowered_capture_values(header, span).map(drop)
    }

    fn lowered_capture_values(
        &self,
        lowered: &FunctionHeader,
        call_span: Span,
    ) -> Result<smallvec::SmallVec<[(usize, LoweredValue); 4]>, RuntimeError> {
        let mut values = smallvec::SmallVec::new();
        for capture in &lowered.captures {
            let identity = capture.runtime_identity.as_ref().ok_or_else(|| {
                RuntimeError::new("indexed-ir", "capture has no lexical binding identity")
                    .with_span(call_span)
            })?;
            let binding = self.binding_by_identity(identity);
            let Some(binding) = binding else {
                return Err(RuntimeError::new(
                    "unknown-name",
                    format!("unknown captured name `{}`", capture.name),
                )
                .with_span(call_span));
            };
            let value = if capture.kind == LoweredType::List && identity.is_script_args() {
                Some(self.script_arguments.lowered())
            } else {
                lowered_binding_for_kind(&binding.value, capture.kind)
            };
            let Some(value) = value
            else {
                let found = binding.value.clone().into_value().type_name();
                let detail = if capture.kind == LoweredType::Module {
                    format!(
                        " (found runtime value of type `{found}`; the module namespace \
                         may have been overwritten by a same-named export or \
                         top-level binding)",
                    )
                } else {
                    format!(
                        " (found runtime value of type `{found}`)",
                    )
                };
                return Err(RuntimeError::new(
                    "type-error",
                    format!(
                        "captured name `{}` no longer matches lowered type {:?}{}",
                        capture.name, capture.kind, detail
                    ),
                )
                .with_span(call_span));
            };
            if identity.is_script_args()
                && capture.checked_type.as_ref().is_some_and(|ty| !self.script_arguments.matches(ty))
            {
                return Err(RuntimeError::new(
                    "type-error",
                    "script arguments do not match their checked type",
                )
                .with_span(call_span));
            }
            values.push((capture.slot, value));
        }
        Ok(values)
    }

    pub(super) fn take_lowered_slots(&mut self, slot_count: usize) -> Vec<LoweredValue> {
        let mut slots = self.lowered_slot_pool.pop().unwrap_or_default();
        slots.clear();
        slots.resize_with(slot_count, || LoweredValue::Int(0));
        slots
    }

    pub(super) fn recycle_lowered_slots(&mut self, mut slots: Vec<LoweredValue>) {
        const LOWERED_SLOT_POOL_CAP: usize = 64;
        if self.lowered_slot_pool.len() < LOWERED_SLOT_POOL_CAP {
            slots.clear();
            self.lowered_slot_pool.push(slots);
        }
    }

    fn lowered_question_propagation_value(
        &mut self,
        value: LoweredValue,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        match self.question_flow(value.into_value(), span) {
            Flow::Propagate(propagation) => {
                self.pending_traceback = Some(propagation.traceback);
                Ok(LoweredValue::ResultErr(Box::new(propagation.error)))
            }
            Flow::Continue(_) => Err(RuntimeError::new(
                "control-flow",
                "lowered propagation unexpectedly continued",
            )
            .with_span(span)),
            Flow::Return(_) | Flow::Break(_) | Flow::ContinueLoop => Err(RuntimeError::new(
                "control-flow",
                "lowered propagation produced unsupported control flow",
            )
            .with_span(span)),
        }
    }

    fn sleep_lowered_retry_delay(
        &mut self,
        delay: &DurationValue,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let deadline = Instant::now() + Duration::from_millis(delay.millis);
        while Instant::now() < deadline {
            self.service_pending_signal(span)?;
            if self.shutting_down() {
                break;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            std::thread::sleep(std::cmp::min(Duration::from_millis(10), remaining));
        }
        Ok(())
    }

    fn trace_lowered_retry_attempt(
        &mut self,
        span: Span,
        attempt: usize,
        max_attempts: usize,
        next_delay_ms: Option<u64>,
        error: Option<TraceError>,
        selected: Option<bool>,
        stop_reason: Option<crate::trace::RetryStopReason>,
    ) {
        self.trace_leaf(
            TraceKind::RetryAttempt,
            Some(span),
            Some("retry"),
            TracePayload::RetryAttempt {
                attempt,
                max_attempts,
                next_delay_ms,
                error,
                selected,
                stop_reason,
            },
        );
    }

    #[inline(never)]
    /// Open a file for `Path.lines()` / `Path.bytes_lines()` and wrap it in a
    /// live line stream. Returns a `Result` value (Ok stream / Err on open
    /// failure), matching the runtime contract of the lowered method dispatch.
    fn path_lines_stream(
        &mut self,
        path: crate::runtime::value::PathValue,
        bytes: bool,
        span: Span,
    ) -> Value {
        let host_path = self.host_path(&path);
        match std::fs::File::open(&host_path) {
            Ok(file) => {
                let stream = if bytes {
                    StreamValue::from_live(
                        "Path.bytes_lines",
                        super::stream::FileBytesLineStream {
                            reader: std::io::BufReader::with_capacity(64 * 1024, file),
                            buffer: Vec::new(),
                        },
                    )
                } else {
                    StreamValue::from_live(
                        "Path.lines",
                        super::stream::FileLineStream {
                            reader: std::io::BufReader::with_capacity(64 * 1024, file),
                            buffer: String::new(),
                        },
                    )
                };
                Value::ok(Value::stream(stream))
            }
            Err(error) => Value::err(Value::Error(Box::new(
                RuntimeError::new("fs-read", format!("{}: {error}", host_path.display()))
                    .with_host_facet(&error)
                    .with_span(span),
            ))),
        }
    }

    /// Wrap a per-item stream-stage error: emit a `stream.item.error` trace
    /// leaf and reword the message as `stream stage `<stage>` item <i> failed:
    /// …`, preserving the original kind/span/abort (mirrors the deleted
    /// recursive evaluator). Abort errors pass through unchanged.
    fn stream_item_runtime_error(
        &mut self,
        stage: &'static str,
        item_index: usize,
        mut error: RuntimeError,
    ) -> RuntimeError {
        if error.abort.is_some() {
            return error;
        }
        if let Some(mut attribution) = error.stream_item_attribution.take() {
            if self.trace_enabled && !attribution.trace_emitted {
                self.trace_leaf(
                    TraceKind::StreamItemError,
                    error.span,
                    Some(attribution.stage),
                    TracePayload::StreamItem {
                        stage: attribution.stage.to_string(),
                        item_index: attribution.item_index,
                        error: Some(attribution.trace_error.clone()),
                    },
                );
                attribution.trace_emitted = true;
            }
            error.stream_item_attribution = Some(attribution);
            return error;
        }
        let trace_error = TraceError::from_runtime_error(&error);
        let mut attribution = StreamItemErrorAttribution {
            stage,
            item_index,
            trace_error: trace_error.clone(),
            trace_emitted: self.trace_enabled,
        };
        if self.trace_enabled {
            self.trace_leaf(
                TraceKind::StreamItemError,
                error.span,
                Some(stage),
                TracePayload::StreamItem {
                    stage: stage.to_string(),
                    item_index,
                    error: Some(trace_error),
                },
            );
            attribution.trace_emitted = true;
        }
        error.message = format!(
            "stream stage `{stage}` item {item_index} failed: {}",
            error.message
        );
        error.stream_item_attribution = Some(attribution);
        error
    }

    /// Wrap a stage error that is leaving a nested evaluator operation. The
    /// marker lives on this evaluator until explicit unwinding begins, where it
    /// prevents an outer pending map callback from attributing the same error.
    fn stream_item_runtime_error_before_unwind(
        &mut self,
        stage: &'static str,
        item_index: usize,
        error: RuntimeError,
    ) -> RuntimeError {
        if self.pending_stream_item_error_unwind {
            return error;
        }
        let error = self.stream_item_runtime_error(stage, item_index, error);
        self.pending_stream_item_error_unwind = error.abort.is_none();
        error
    }

    pub(super) fn take_pending_stream_item_error_unwind(&mut self) -> bool {
        std::mem::take(&mut self.pending_stream_item_error_unwind)
    }

    pub(super) fn trace_process_run_start(&mut self, span: Span, invocation: &ProcessInvocation) {
        self.trace_enter(
            TraceKind::RunStart,
            Some(span),
            Some(&String::from_utf8_lossy(&invocation.target)),
            TracePayload::RunStart {
                target: TraceArg::bytes(invocation.target.clone()),
                argv: invocation
                    .argv
                    .iter()
                    .cloned()
                    .map(TraceArg::bytes)
                    .collect(),
                cwd: TraceArg::bytes(path_bytes(&invocation.cwd)),
                env: trace_env_overlay(&invocation.env_overlay),
            },
        );
    }

    pub(super) fn trace_process_run_end(&mut self, span: Span, end: &ProcessEnd) {
        // A redirection-setup failure surfaces as a run error of kind
        // "redirection"; emit a dedicated redirection.setup leaf (mirrors the
        // deleted evaluator's trace_redirection_failure).
        if let Some(error) = end
            .error
            .as_ref()
            .filter(|error| error.kind == "redirection")
        {
            self.trace_leaf(
                TraceKind::RedirectionSetup,
                Some(span),
                None,
                TracePayload::Redirection {
                    op: "failure".to_string(),
                    target: None,
                    fd: None,
                    error: Some(TraceError::from_run_error(error)),
                },
            );
        }
        self.trace_exit(
            TraceKind::RunEnd,
            Some(span),
            None,
            TracePayload::RunEnd {
                pid: end.pid,
                status: end.status.as_ref().map(trace_status),
                error: end.error.as_ref().map(TraceError::from_run_error),
            },
        );
    }

    fn trace_lowered_pipeline_enter(&mut self, span: Span) {
        self.trace_enter(
            TraceKind::PipelineEnter,
            Some(span),
            Some("pipeline"),
            TracePayload::None,
        );
    }

    /// Pair with `trace_lowered_pipeline_enter`: emit a `pipeline.segment.end`
    /// leaf per segment (index/pid/status/error) then the `pipeline.exit`.
    fn trace_lowered_pipeline_end(&mut self, span: Span, end: &ProcessEnd) {
        if let Some(status) = &end.status {
            for segment in &status.segments {
                self.trace_leaf(
                    TraceKind::PipelineSegmentEnd,
                    Some(span),
                    None,
                    TracePayload::PipelineSegmentEnd {
                        index: segment.index,
                        pid: segment.pid,
                        status: Some(super::trace_segment_status(segment)),
                        error: segment.error_kind.as_ref().map(|kind| {
                            TraceError::new(
                                kind,
                                segment.error_message.as_deref().unwrap_or("exec failure"),
                            )
                        }),
                    },
                );
            }
        }
        self.trace_exit(
            TraceKind::PipelineExit,
            Some(span),
            Some("pipeline"),
            TracePayload::PipelineEnd {
                status: end.status.as_ref().map(trace_status),
                error: end.error.as_ref().map(TraceError::from_run_error),
            },
        );
    }

    fn trace_lowered_parallel_job(
        &mut self,
        kind: TraceKind,
        stage: &'static str,
        item_index: usize,
        error: Option<TraceError>,
        span: Span,
    ) {
        self.trace_leaf(
            kind,
            Some(span),
            Some(stage),
            TracePayload::ParallelJob {
                stage: stage.to_string(),
                item_index,
                error,
            },
        );
    }

    /// Make this program's prepared standard-library implementations callable
    /// from a dynamically loaded module.
    ///
    /// The loading program prepared every applicable embedded module before
    /// execution, so a loaded module links its standard calls to these
    /// already-verified functions instead of reparsing embedded source.
    fn expose_prepared_stdlib_implementations(&mut self) {
        let Some(program) = self.indexed_program.clone() else {
            return;
        };
        let mut additions = Vec::new();
        program.symbol_owner().with_current(|| {
            for (_owner, _entry, script) in api_spec().script_impls() {
                let namespace = Name::intern(crate::stdlib::namespace_text(script.module));
                let function = Name::intern(script.function);
                let qualified = QualifiedName::new(namespace, function);
                let key = LoweredFunctionKey::Qualified(qualified);
                for kind in [CallableKind::Pure, CallableKind::Proc] {
                    if program.contains_function(key, kind) {
                        additions.push((
                            qualified,
                            DynamicFunction {
                                scheme: None,
                                checked_contract: None,
                                generation: None,
                                program: Arc::clone(&program),
                                function: key,
                                kind,
                            },
                        ));
                        break;
                    }
                }
            }
        });
        if additions.is_empty() {
            return;
        }
        let table = self.dynamic_functions_mut();
        for (qualified, function) in additions {
            table.entry(qualified).or_insert(function);
        }
    }

    pub(super) fn load_dynamic_module(
        &mut self,
        path: PathValue,
        span: Span,
    ) -> Result<RecordMap, RuntimeError> {
        let module_path = self.host_path(&path);
        let opened = std::fs::File::open(&module_path).map(|file| (crate::loader::EntryOperand::for_module(&module_path, &file), file));
        let module = self.profile.as_ref().map(|_| match &opened {
            Ok((operand, _)) => Arc::<str>::from(operand.resolved_path().to_string_lossy().as_ref()),
            Err(_) => Arc::from(crate::loader::module_key(&module_path)),
        });
        if let Some(profile) = &mut self.profile { profile.enter(SiteKey { kind: SiteKind::Module, definition: None, call_site: Some(span), module: module.clone(), function_name: None }); }
        let result = opened.and_then(|(operand, mut file)| {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            Ok((operand, bytes))
        }).map_err(|error| RuntimeError::new("module-load", format!("failed to read module: {error}")).with_span(span))
            .and_then(|(operand, bytes)| self.load_dynamic_module_inner(&operand, bytes, span, module));
        self.profile_exit();
        self.prune_binding_values();
        result
    }

    fn load_dynamic_module_inner(
        &mut self,
        operand: &crate::loader::EntryOperand<'_>,
        bytes: Vec<u8>,
        span: Span,
        module: Option<Arc<str>>,
    ) -> Result<RecordMap, RuntimeError> {
        let key = dynamic_module_key(operand);
        let key = key.as_os_str();
        let display_path = operand.path.to_string_lossy();
        let reads = crate::loader::ModuleSourceReads::default();
        let search = ModuleSearchContext::new(operand, Arc::clone(&self.module_roots), self.script_arguments.byte_entry);
        // Loading an unchanged module again returns the same exports without
        // rerunning its initializers; a module whose files changed reloads.
        // Another evaluator of this process may have prepared the module too,
        // so the shared table need not hold the preparation this one ran.
        if let Some(cached) = self.module_value_cache.get(key)
            && cached.prepared.unchanged(&search, &bytes, &reads)
        {
            let record = cached.record.clone();
            let sources = cached.prepared.module_program.shared_sources();
            self.include_sources(&sources);
            return Ok(record);
        }
        self.expose_prepared_stdlib_implementations();
        if self.active_modules.iter().any(|active| active == key) {
            return Err(RuntimeError::new("module-cycle", "cyclic module import").with_span(span));
        }

        let prepared = match lookup_prepared_dynamic_module(key, &search, &bytes, &reads) {
            Some(prepared) => prepared,
            None => {
                if let Some(profile) = &mut self.profile { profile.enter(SiteKey { kind: SiteKind::ModulePrepare, definition: None, call_site: Some(span), module: module.clone(), function_name: None }); }
                let prepared = prepare_dynamic_module(
                    operand, &display_path, bytes, search, span, &mut self.profile, module.clone(), &reads, self.module_cache.as_deref(),
                );
                self.profile_exit();
                let prepared = Arc::new(prepared?);
                store_prepared_dynamic_module(key, &prepared);
                prepared
            }
        };
        self.include_sources(&prepared.module_program.shared_sources());
        let PreparedDynamicModule {
            implicit_pure_effects,
            export_signatures,
            module_program,
            exported_functions,
            exported_let_names,
            harvest,
            ..
        } = &*prepared;
        let dynamic_namespace = module_program.symbol_owner().with_current(||
            Name::intern(format!("dynamic:{}", module_program.binding_namespace())));
        let generation = Arc::new(super::ModuleGeneration {
            namespace: dynamic_namespace,
            _lease: self.retain_binding_namespace(module_program.binding_namespace()),
            revision: Arc::clone(&self.binding_namespace_leases.generation_revision),
        });
        for (name, kind) in exported_functions {
            let qualified = QualifiedName::new(dynamic_namespace, *name);
            self.dynamic_functions_mut().insert(
                qualified,
                DynamicFunction {
                    scheme: prepared.local_schemes.get(&(*name, *kind)).cloned(),
                    checked_contract: prepared.checked_contracts.get(&(None, *name, *kind)).cloned(),
                    generation: Some(Arc::downgrade(&generation)),
                    program: Arc::clone(module_program),
                    function: LoweredFunctionKey::Name(*name),
                    kind: *kind,
                },
            );
        }
        if !export_signatures.is_empty() {
            let signatures = Arc::make_mut(&mut self.module_export_signatures);
            for (name, signature) in export_signatures {
                let function = FunctionName::qualified(QualifiedName::new(dynamic_namespace, *name));
                signatures.insert(function, signature.clone());
            }
        }

        self.active_modules.push(key.to_os_string());
        let mut child = Evaluator::new_lowered_worker(harvest);
        #[cfg(feature = "native-tests")]
        {
            // A prepared module is shared across callers; its initializer
            // must inherit the live test's effects, not the cached snapshot.
            child.test_host_effects = self.test_host_effects.clone();
        }
        child.script_operand = self.script_operand.clone();
        child.cwd = self.cwd.clone();
        child.par_map_depth = self.par_map_depth.clone();
        child.env = self.env.clone();
        child.script_arguments = Arc::clone(&self.script_arguments);
        child.binding_values = Arc::clone(&self.binding_values);
        child.binding_graph_edges = Arc::clone(&self.binding_graph_edges);
        child.binding_namespace_leases = self.binding_namespace_leases.clone();
        child.indexed_dynamic_functions = Arc::clone(&self.indexed_dynamic_functions);
        child.module_export_signatures = Arc::clone(&self.module_export_signatures);
        child.module_value_cache = Arc::clone(&self.module_value_cache);
        child.active_modules = self.active_modules.clone();
        child.force_frames = self.force_frames;
        child.route_witness_sink = self.route_witness_sink.clone();
        child.route_witness_invocation = self.route_witness_invocation.clone();
        if let Some(profile) = &mut self.profile { profile.enter(SiteKey { kind: SiteKind::ModuleInit, definition: None, call_site: Some(span), module, function_name: None }); }
        child.profile = self.profile.take();
        child.trace_enabled = self.trace_enabled;
        child.trace_limit = self.trace_limit;
        child.trace_events = std::mem::take(&mut self.trace_events);
        child.trace_dropped_events = std::mem::take(&mut self.trace_dropped_events);
        child.event_stack = std::mem::take(&mut self.event_stack);
        child.coverage = self.coverage.clone();
        child.module_cache = self.module_cache.clone();
        let child_output = child.run_prepared_module_top_level(exported_let_names, span);
        self.profile = child.profile.take();
        self.trace_events = std::mem::take(&mut child.trace_events);
        self.trace_dropped_events = child.trace_dropped_events;
        self.event_stack = std::mem::take(&mut child.event_stack);
        self.include_sources(&child.sources);
        self.profile_exit();
        self.active_modules.retain(|active| active != key);
        let values = child_output.map_err(|error| error.with_span(span))?;
        self.indexed_dynamic_functions = values.dynamic_functions;
        self.dynamic_functions_revision = self.dynamic_functions_revision.wrapping_add(1);
        self.module_export_signatures = values.export_signatures;
        self.module_value_cache = values.module_cache;
        if !Arc::ptr_eq(&self.binding_values, &values.lexical_bindings) {
            let bindings = Arc::make_mut(&mut self.binding_values);
            for (identity, incoming) in values.lexical_bindings.iter() {
                if bindings.get(identity).is_some_and(|parent| parent.revision == incoming.revision) {
                    continue;
                }
                let mut binding = incoming.clone();
                module_utils::own_cross_program_record_keys(&mut binding.value);
                bindings.insert(identity.clone(), binding);
            }
        }
        self.root_refresh_pending = self.indexed_root_slots.is_some();
        self.scope_write_revision = self.scope_write_revision.wrapping_add(1);
        self.binding_graph_edges = Arc::clone(&values.binding_graph_edges);
        self.binding_keys_revision = self.binding_keys_revision.wrapping_add(1);
        for (name, identity) in values.visible_bindings {
            if self
                .lookup(name)
                .is_some_and(|binding| matches!(binding.value, LoweredValue::Module(_)))
            {
                continue;
            }
            self.scopes
                .last_mut()
                .expect("evaluator has a scope")
                .insert(name, identity);
        }
        let child_exports = values.exports;

        let mut record_fields = Vec::with_capacity(
            exported_let_names
                .len()
                .saturating_add(exported_functions.len()),
        );
        for &name in exported_let_names {
            if let Some(value) = child_exports.get_name(name) {
                let alias = match value {
                    Value::Callable(function) if function.instance().is_none() => {
                        let original = function.dispatch_identity();
                        original.as_name().map(LoweredFunctionKey::Name)
                            .or_else(|| original.as_qualified().map(LoweredFunctionKey::Qualified))
                            .and_then(|target| verified_export_signature(module_program, implicit_pure_effects, target, function.kind())
                                .map(|sig| (original, target, function.kind(), sig)))
                    }
                    _ => None,
                };
                let value = if let Some((original, target, kind, sig)) = alias {
                    let qualified = QualifiedName::new(dynamic_namespace, name);
                    let (scheme, checked_contract) = match target {
                        LoweredFunctionKey::Name(target) => (
                            prepared.local_schemes.get(&(target, kind)).cloned(),
                            prepared.checked_contracts.get(&(None, target, kind)).cloned(),
                        ),
                        LoweredFunctionKey::Qualified(target) => (
                            prepared.qualified_schemes.get(&target).cloned(),
                            prepared.checked_contracts.get(&(Some(target.namespace), target.member, kind)).cloned(),
                        ),
                    };
                    self.dynamic_functions_mut().insert(
                        qualified,
                        DynamicFunction {
                            scheme,
                            checked_contract,
                            generation: Some(Arc::downgrade(&generation)),
                            program: Arc::clone(module_program),
                            function: target,
                            kind,
                        },
                    );
                    let function = crate::runtime::value::FunctionName::qualified(qualified);
                    Arc::make_mut(&mut self.module_export_signatures).insert(function, super::ModuleExportSignature { kind, sig });
                    Value::Callable(crate::runtime::value::CallableValue::module_export(kind, function, original, Arc::clone(&generation)))
                } else {
                    let mut value = value.clone();
                    self.bind_module_collection_callables(&mut value, dynamic_namespace, module_program, &generation, &prepared.local_schemes, &prepared.qualified_schemes, &prepared.checked_contracts);
                    value
                };
                record_fields.push((name, value));
            }
        }
        for &(name, kind) in exported_functions {
            let function = crate::runtime::value::FunctionName::qualified(QualifiedName::new(
                dynamic_namespace,
                name,
            ));
            let value = Value::Callable(crate::runtime::value::CallableValue::module_export(kind, function, crate::runtime::value::FunctionName::name(name), Arc::clone(&generation)));
            record_fields.push((name, value));
        }
        let record = module_program.symbol_owner().with_current(|| RecordMap::from_name_values(record_fields));

        Arc::make_mut(&mut self.module_value_cache).insert(
            key.to_os_string(),
            CachedModule {
                prepared: Arc::clone(&prepared),
                record: record.clone(),
            },
        );
        Ok(record)
    }

    /// The function a module's collection callable runs, when `program`
    /// declares it: a local function by name or an imported one by its
    /// qualified name.
    fn module_collection_callable_target(callable: &crate::runtime::value::CallableValue, program: &Arc<super::indexed::full::FullProgram>) -> Option<LoweredFunctionKey> {
        let (function, kind) = match callable.instance() {
            Some(instance) if Arc::ptr_eq(&instance.program, program) => (instance.function, instance.kind),
            Some(_) => return None,
            None => {
                let identity = callable.dispatch_identity();
                let function = identity.as_name().map(LoweredFunctionKey::Name)
                    .or_else(|| identity.as_qualified().map(LoweredFunctionKey::Qualified))?;
                (function, callable.kind())
            }
        };
        program.contains_function(function, kind).then_some(function)
    }

    fn has_module_collection_callables(value: &Value, program: &Arc<super::indexed::full::FullProgram>) -> bool {
        match value {
            Value::List(items) => items.iter().any(|item| Self::has_module_collection_callables(item, program)),
            Value::Record(fields) | Value::Module(fields) => fields.values().any(|item| Self::has_module_collection_callables(item, program)),
            Value::Map(items) => items.values().any(|item| Self::has_module_collection_callables(item, program)),
            Value::Result(ResultValue::Ok(item) | ResultValue::Err(item)) => Self::has_module_collection_callables(item, program),
            Value::Tag { fields, .. } => fields.iter().any(|item| Self::has_module_collection_callables(item, program)),
            Value::Callable(callable) => Self::module_collection_callable_target(callable, program).is_some(),
            _ => false,
        }
    }

    fn bind_module_collection_callables(
        &mut self,
        value: &mut Value,
        namespace: Name,
        program: &Arc<super::indexed::full::FullProgram>,
        generation: &Arc<super::ModuleGeneration>,
        schemes: &FxHashMap<(Name, CallableKind), Arc<crate::sema::schemes::TypeScheme>>,
        qualified_schemes: &std::collections::BTreeMap<QualifiedName, Arc<crate::sema::schemes::TypeScheme>>,
        contracts: &FxHashMap<(Option<Name>, Name, CallableKind), crate::sema::check::CheckedCallableContract>,
    ) {
        if !Self::has_module_collection_callables(value, program) { return; }
        match value {
            Value::List(items) => {
                for item in items { self.bind_module_collection_callables(item, namespace, program, generation, schemes, qualified_schemes, contracts); }
            }
            Value::Record(fields) | Value::Module(fields) => {
                fields.for_each_value_mut(|item| self.bind_module_collection_callables(item, namespace, program, generation, schemes, qualified_schemes, contracts));
            }
            Value::Map(items) => {
                for item in items.values_mut() { self.bind_module_collection_callables(item, namespace, program, generation, schemes, qualified_schemes, contracts); }
            }
            Value::Result(result) => {
                let (ResultValue::Ok(item) | ResultValue::Err(item)) = result;
                self.bind_module_collection_callables(item, namespace, program, generation, schemes, qualified_schemes, contracts);
            }
            Value::Tag { fields, .. } => {
                for item in fields { self.bind_module_collection_callables(item, namespace, program, generation, schemes, qualified_schemes, contracts); }
            }
            Value::Callable(callable) => {
                let Some(function) = Self::module_collection_callable_target(callable, program) else { return; };
                let kind = callable.kind();
                let (qualified, scheme, checked_contract) = match function {
                    LoweredFunctionKey::Name(name) => (
                        QualifiedName::new(namespace, name),
                        schemes.get(&(name, kind)).cloned(),
                        contracts.get(&(None, name, kind)).cloned(),
                    ),
                    LoweredFunctionKey::Qualified(name) => (
                        program.symbol_owner().with_current(|| QualifiedName::new(Name::intern(format!("{namespace}:{}", name.namespace)), name.member)),
                        qualified_schemes.get(&name).cloned(),
                        contracts.get(&(Some(name.namespace), name.member, kind)).cloned(),
                    ),
                };
                self.dynamic_functions_mut().insert(qualified, DynamicFunction {
                    scheme, checked_contract, generation: Some(Arc::downgrade(generation)),
                    program: Arc::clone(program), function, kind,
                });
                let identity = crate::runtime::value::FunctionName::qualified(qualified);
                if callable.instance().is_some() {
                    callable.retain_module_generation(Arc::clone(generation), Some(identity));
                } else {
                    *callable = crate::runtime::value::CallableValue::module_export(kind, identity, callable.dispatch_identity(), Arc::clone(generation));
                }
            }
            _ => {}
        }
    }

    /// Enumerate the module file's top-level `export let` binding names.
    fn module_namespace_export_let_names(arena: &ArenaProgram) -> Vec<Name> {
        let mut names = Vec::new();
        for stmt in arena.statement_ids() {
            let crate::syntax::arena::ArenaStmtKind::Export(inner) = arena.arena.stmt(stmt).kind
            else {
                continue;
            };
            if let crate::syntax::arena::ArenaStmtKind::Let { target, .. }
            | crate::syntax::arena::ArenaStmtKind::Const { target, .. } =
                arena.arena.stmt(inner).kind
                && let crate::syntax::arena::ArenaBindingTargetKind::Name(name) =
                    arena.arena.binding_target(target).kind
            {
                names.push(name);
            }
        }
        names
    }

    /// Enumerate the module file's top-level `export pure`/`export proc`
    /// declarations as `(name, is_pure)` pairs.
    fn module_namespace_export_functions(arena: &ArenaProgram) -> Vec<(Name, CallableKind)> {
        let mut functions = Vec::new();
        for stmt in arena.statement_ids() {
            let crate::syntax::arena::ArenaStmtKind::Export(inner) = arena.arena.stmt(stmt).kind
            else {
                continue;
            };
            match arena.arena.stmt(inner).kind {
                crate::syntax::arena::ArenaStmtKind::PureDef(def) => {
                    functions.push((arena.arena.function_def(def).name, CallableKind::Pure));
                }
                crate::syntax::arena::ArenaStmtKind::ProcDef(def) => {
                    functions.push((arena.arena.function_def(def).name, CallableKind::Proc));
                }
                crate::syntax::arena::ArenaStmtKind::StreamDef(def) => {
                    functions.push((arena.arena.function_def(def).name, CallableKind::Stream));
                }
                _ => {}
            }
        }
        functions
    }

    fn run_prepared_module_top_level(
        &mut self,
        exported_let_names: &[Name],
        call_span: Span,
    ) -> Result<ModuleTopLevelValues, RuntimeError> {
        let indexed = Arc::clone(self.indexed_program.as_ref()
            .expect("indexed module program remains installed"));
        let step_count = indexed.driver_step_count().map_err(|error| {
            RuntimeError::new("module-load", error.message.clone()).with_span(call_span)
        })?;
        let mut defers = Vec::new();
        for index in 0..step_count {
            let span = indexed.driver_step_view(index)
                .and_then(|view| view.source_span())
                .map_err(|error| {
                    RuntimeError::new("module-load", error.message.clone()).with_span(call_span)
                })?;
            if indexed.driver_step_is_skip(index).unwrap_or(false) {
                continue;
            }
            if indexed.driver_step_is_defer(index).unwrap_or(false) {
                defers.push((index, span));
                continue;
            }
            match self.eval_indexed_driver_step(index, span).ok_or_else(|| {
                RuntimeError::new("module-load", "indexed module driver step is unavailable")
                    .with_span(span)
            })?? {
                Some(Flow::Continue(_)) | None => {}
                Some(Flow::Propagate(propagation)) => {
                    return Err(runtime_error_from_value(propagation.error, span));
                }
                Some(_) => {
                    return Err(RuntimeError::new(
                        "module-load",
                        "invalid control flow at module top level",
                    )
                    .with_span(span));
                }
            }
        }
        for (index, span) in defers.into_iter().rev() {
            let on_error = self
                .indexed_program
                .as_ref()
                .expect("indexed module program remains installed")
                .driver_step_defers_on_error(index)
                .map_err(|error| RuntimeError::new("module-load", error.message.clone()).with_span(span))?;
            if on_error {
                continue;
            }
            let _ = self.eval_indexed_driver_step(index, span).ok_or_else(|| {
                RuntimeError::new("module-load", "indexed module defer is unavailable")
                    .with_span(span)
            })??;
        }
        let mut record_fields = Vec::with_capacity(exported_let_names.len());
        let _symbols = indexed.symbol_owner().enter();
        for name in exported_let_names {
            if let Some(binding) = self.lookup(*name) {
                record_fields.push((*name, binding.value.clone().into_value()));
            }
        }
        let visible_bindings = self
            .scopes
            .last()
            .map(|scope| {
                scope
                    .iter()
                    .map(|(name, identity)| (*name, identity.clone()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok(ModuleTopLevelValues {
            exports: RecordMap::from_name_values(record_fields),
            visible_bindings,
            lexical_bindings: Arc::clone(&self.binding_values),
            binding_graph_edges: Arc::clone(&self.binding_graph_edges),
            dynamic_functions: Arc::clone(&self.indexed_dynamic_functions),
            export_signatures: Arc::clone(&self.module_export_signatures),
            module_cache: Arc::clone(&self.module_value_cache),
        })
    }

    /// Runs a byte pipeline whose head is `run.text`, `run.bytes`, or
    /// `run.capture`, capturing the last segment's stdout. Pairs with the
    /// caller's `trace_lowered_pipeline_enter`.
    fn eval_capture_pipeline(
        &mut self,
        kind: RunKind,
        invocations: &[ProcessInvocation],
        span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let profile_wait = self.profile.as_ref().map(|_| Instant::now());
        let execution = execute_run_with_policy(kind, invocations, span, false, self);
        self.profile_opaque("external-command", span, profile_wait, false);
        if let Some(status) = execution.end.status.clone() {
            self.last_status = Some(status);
        }
        self.trace_lowered_pipeline_end(span, &execution.end);
        if let Some(error) = &execution.end.error {
            self.launch_abort(error, span)?;
        }
        self.blocking_wait_abort(span)?;
        let value = execution.value?;
        let value = lowered_value_from_runtime_any(&value).ok_or_else(|| {
            RuntimeError::new(
                "type-error",
                format!(
                    "lowered pipeline produced unsupported {}",
                    value.type_name()
                ),
            )
            .with_span(span)
        })?;
        Ok(ControlFlow::Continue(value))
    }

    fn eval_lowered_spawn_invocation(
        &mut self,
        invocation: ProcessInvocation,
        options: SpawnOptions,
        span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let mut managed_options = SpawnManagedOptions::inherited_process_group();
        managed_options.stdin = ManagedStdio::Inherit;
        managed_options.stdout = ManagedStdio::Inherit;
        managed_options.stderr = ManagedStdio::Inherit;
        managed_options.spawn = options;
        if options.same_group {
            managed_options.group = ProcessGroupConfig::Inherit;
        }
        self.trace_spawn_start(span, &invocation, options.detach);
        self.flush_shared_stdio();
        let profile_wait = self.profile.as_ref().map(|_| Instant::now());
        let spawned = spawn_managed_with_policy(&invocation, managed_options, self);
        self.profile_opaque("spawn", span, profile_wait, false);
        match spawned {
            Ok(child) => {
                let handle = self.process_handle_value(child, span);
                self.trace_leaf(
                    TraceKind::SpawnReady,
                    Some(span),
                    None,
                    TracePayload::SpawnReady {
                        handle_id: handle.id,
                        pid: Some(handle.pid as u32),
                    },
                );
                Ok(ControlFlow::Continue(lowered_result_ok(
                    LoweredValue::ProcessHandle(Box::new(handle)),
                )))
            }
            Err(error) => {
                self.launch_abort(&error, span)?;
                Ok(ControlFlow::Continue(lowered_process_run_error(error.with_span(span))))
            }
        }
    }

    /// Raises what canceled a launch before its child started: the deadline
    /// or signal, not the launch's own error, ends the expression.
    fn launch_abort(&mut self, error: &RunError, span: Span) -> Result<(), RuntimeError> {
        if error.kind == "canceled" && error.status.is_none() {
            self.service_pending_signal(span)?;
            self.blocking_wait_abort(span)?;
        }
        Ok(())
    }

    fn eval_lowered_path_host_call(
        &mut self,
        op: RuntimeOp,
        mut values: NativeArgumentValues,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let path = lowered_path_arg(values.remove(0), "Path", span)?;
        match op {
            RuntimeOp::FsDu => Ok(match fs_module::disk_usage(self.host_path(&path), span) {
                Ok(value) => lowered_result_ok(LoweredValue::Int(value)),
                Err(error) => lowered_result_err_value(error),
            }),
            RuntimeOp::PathResolve => Ok(match fs_module::resolve_path(self.host_path(&path), span) {
                Ok(value) => lowered_result_ok(LoweredValue::Path(value)),
                Err(error) => lowered_result_err_value(error),
            }),
            RuntimeOp::PathResolveLenient => Ok(match fs_module::resolve_path_lenient(self.host_path(&path), span) {
                Ok(value) => lowered_result_ok(LoweredValue::Path(value)),
                Err(error) => lowered_result_err_value(error),
            }),
            RuntimeOp::FsReadlink => Ok(match fs_module::readlink(self.host_path(&path), span) {
                Ok(value) => lowered_value_from_runtime_any(&value).map(lowered_result_ok).ok_or_else(|| {
                    RuntimeError::new("type-error", format!("readlink produced unsupported {}", value.type_name())).with_span(span)
                })?,
                Err(error) => lowered_result_err_value(error),
            }),
            RuntimeOp::FsStreamLines | RuntimeOp::FsBytesLines => {
                let result = self.path_lines_stream(path, op == RuntimeOp::FsBytesLines, span);
                lowered_runtime_value(result, span)
            }
            RuntimeOp::FsGlob | RuntimeOp::FsRglob => {
                let pattern = lowered_str_arg(&values.remove(0), "Path.glob", span)?.to_owned();
                let found = super::expand_glob_below(&self.host_path(&path), &path, &pattern, op == RuntimeOp::FsRglob, span)
                    .and_then(|matches| matches.into_iter().map(|bytes| PathValue::new(bytes).map(LoweredValue::Path))
                        .collect::<Result<Vec<_>, _>>().map_err(|error| error.with_span(span)));
                Ok(match found {
                    Ok(paths) => lowered_result_ok(LoweredValue::List(paths)),
                    Err(error) => lowered_result_err_value(error),
                })
            }
            RuntimeOp::FsReadLines => Ok(match read_host_path_text(&self.host_path(&path), span) {
                Ok(text) => lowered_result_ok(LoweredValue::List(text.lines().map(|line| LoweredValue::Str(line.into())).collect())),
                Err(error) => lowered_result_err_value(error),
            }),
            RuntimeOp::FsWriteLines => {
                let lines = lowered_str_list_arg(values.pop(), "Path.write_lines", span)?;
                let mut data = Vec::with_capacity(lines.iter().map(|line| line.len() + 1).sum());
                for line in &lines {
                    data.extend_from_slice(line.as_bytes());
                    data.push(b'\n');
                }
                Ok(lowered_unit_result(fs_module::write_path(self.host_path(&path), &data, span)))
            }
            RuntimeOp::FsReadPrefix => {
                let count = lowered_int_arg(values.pop(), "Path.read_prefix", span)?;
                Ok(match read_host_path_prefix(&self.host_path(&path), count, span) {
                    Ok(bytes) => lowered_result_ok(LoweredValue::Bytes(bytes.into())),
                    Err(error) => lowered_result_err_value(error),
                })
            }
            RuntimeOp::FsRemoveDir => Ok(lowered_unit_result(fs_module::remove_dir(self.host_path(&path), span))),
            RuntimeOp::FsUnlink => Ok(lowered_unit_result(fs_module::unlink(self.host_path(&path), span))),
            RuntimeOp::FsTouch => {
                let create = lowered_bool_arg_or(values.pop(), true, "Path.touch", span)?;
                Ok(lowered_unit_result(fs_module::touch_path(self.host_path(&path), create, span)))
            }
            RuntimeOp::FsTouchFrom => {
                let reference = lowered_path_arg(values.pop().expect("checked value length"), "Path.touch_from", span)?;
                Ok(lowered_unit_result(fs_module::touch_path_from(self.host_path(&path), &self.host_path(&reference), span)))
            }
            _ => Err(RuntimeError::new("unsupported-call", "unsupported native Path host operation").with_span(span)),
        }
    }

    fn eval_lowered_method_dispatch(
        &mut self,
        receiver: LoweredValue,
        name: &str,
        values: MethodArgs,
        span: &Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        if matches!(&receiver, LoweredValue::Path(_))
            && let Some(methods) = api_spec().method_overloads(crate::modules::MethodReceiver::Path, name)
            && methods.iter().any(|method| !method.sig.pure)
        {
            let Some((method, others)) = methods.split_first() else {
                return Err(RuntimeError::new("unsupported-call", "Path host method has no registered native contract").with_span(*span));
            };
            if method.sig.pure
                || method.sig.binding != crate::modules::signature::ImplBinding::Native
                || !method.sig.effects.contains(&crate::syntax::node::Effect::Fs)
                || !Self::lowered_module_op_executable(method.sig.op)
                || others.iter().any(|other| other.sig.op != method.sig.op
                    || other.sig.pure != method.sig.pure
                    || other.sig.binding != method.sig.binding
                    || other.sig.effects != method.sig.effects
                    || other.sig.return_ty != method.sig.return_ty
                    || other.sig.arg_check != method.sig.arg_check
                    || other.sig.semantic_rule != method.sig.semantic_rule)
            {
                return Err(RuntimeError::new("unsupported-call", "Path host method overloads have no shared executable native contract").with_span(*span));
            }
            let mut arguments = Vec::with_capacity(values.len() + 1);
            arguments.push(Some(receiver));
            arguments.extend(values.into_iter().map(Some));
            return self.eval_lowered_module_call_values(method.sig.op, NativeArgumentValues::new(arguments), *span, None);
        }
        if let LoweredValue::ProcessHandle(handle) = &receiver
            && matches!(name, "write_stdin" | "read_stdout" | "read_stdout_line" | "read_stderr" | "close_stdin")
        {
            return self.eval_lowered_duplex_method(handle, name, &values, *span);
        }
        if let LoweredValue::ProcessHandle(handle) = &receiver
            && name == "cancel"
            && values.len() <= 2
        {
            if !Arc::ptr_eq(&handle.owner, &self.resource_owner) {
                return Ok(ControlFlow::Continue(lowered_result_err_value(
                    run_error_to_runtime(RunError::new("unknown", "process handle is no longer live"), *span),
                )));
            }
            // `cancel` has two optional args (signal: Str, kill_after:
            // Duration). A named call may skip the leading `signal`, so
            // the lowering compacts bound args and we dispatch by type
            // rather than position.
            let mut signal_name: Option<String> = None;
            let mut kill_after: Option<Duration> = None;
            for value in &values {
                match value {
                    LoweredValue::Duration(duration) => {
                        kill_after = Some(Duration::from_millis(duration.millis));
                    }
                    _ => {
                        signal_name = Some(lowered_str_arg_owned(
                            Some(value.clone()),
                            "TERM",
                            "cancel",
                            *span,
                        )?);
                    }
                }
            }
            let signal_name = signal_name.unwrap_or_else(|| "TERM".to_string());
            let signal = match process_module::signal_info(&signal_name, *span) {
                Ok(signal) => signal,
                Err(error) => {
                    return Ok(ControlFlow::Continue(lowered_result_err_value(error)));
                }
            };
            let kill_after = kill_after.unwrap_or_else(|| Duration::from_secs(2));
            // Cancelling is idempotent: a handle whose child was already
            // waited for, cancelled, or released by its owning scope has
            // nothing left to stop, which is what the caller asked for. A
            // cleanup action can therefore cancel a handle without knowing
            // whether the scope got to it first.
            let Some(live) = self.take_process_handle(&handle.id) else {
                self.trace_spawn_cancel(*span, handle.id, None, &signal.name, kill_after, None);
                return Ok(ControlFlow::Continue(lowered_result_ok(LoweredValue::Unit)));
            };
            let pid = Some(live.child.pid);
            let value = match cancel_managed(live.child, signal.number, kill_after) {
                Ok(_) => {
                    self.trace_spawn_cancel(*span, handle.id, pid, &signal.name, kill_after, None);
                    lowered_result_ok(LoweredValue::Unit)
                }
                Err(error) => {
                    let error = error.with_span(*span);
                    self.trace_spawn_cancel(
                        *span,
                        handle.id,
                        pid,
                        &signal.name,
                        kill_after,
                        Some(&error),
                    );
                    lowered_result_err_value(run_error_to_runtime(error, *span))
                }
            };
            return Ok(ControlFlow::Continue(value));
        }
        if let LoweredValue::NetJob(handle) = &receiver
            && values.is_empty()
        {
            let value = match name {
                "wait" => match self.wait_net_job((**handle).clone(), *span) {
                    Ok(response) => lowered_runtime_value(Value::ok(response), *span)?,
                    Err(error) if error.abort.is_some() => return Err(error),
                    Err(error) => lowered_result_err_value(error),
                },
                "cancel" => match self.cancel_net_job((**handle).clone(), *span) {
                    Ok(()) => lowered_result_ok(LoweredValue::Unit),
                    Err(error) => lowered_result_err_value(error),
                },
                _ => {
                    return Ok(ControlFlow::Continue(lowered_result_err_value(
                        RuntimeError::new(
                            "unknown-method",
                            format!("NetJob has no method `{name}`"),
                        )
                        .with_span(*span),
                    )));
                }
            };
            return Ok(ControlFlow::Continue(value));
        }
        if name == "call" && matches!(receiver, LoweredValue::Callable(_)) {
            return self.eval_lowered_callable_values(&receiver, values.into_vec(), *span).map(ControlFlow::Continue);
        }
        if indexed_run::is_queue_method(&receiver, name, values.len()) {
            return self.eval_lowered_queue_method(receiver, name, values, *span).map(ControlFlow::Continue);
        }
        match receiver {
            LoweredValue::Stream(stream) if name == "collect" && values.is_empty() => {
                let values = self.collect_stream_values(*stream, *span)?;
                let value = lowered_runtime_value(Value::List(values), *span)?;
                Ok(ControlFlow::Continue(value))
            }
            LoweredValue::Regex(regex) => self.eval_regex_method(&regex, name, &values, *span).map(ControlFlow::Continue),
            receiver => {
                lowered_method_value(receiver, name, values, *span).map(ControlFlow::Continue)
            }
        }
    }

    fn eval_lowered_projected_reduce_by_item(
        &mut self,
        state: &mut LoweredProjectedReduceState,
        item: LoweredValue,
        groups: &mut BTreeMap<String, LoweredValue>,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let indices = state.record_indices_for(&item);
        let key = lowered_projected_key_value(&state.projection, &item, indices.as_ref(), span)?;
        let key = lowered_reduce_key_value(&key, span)?;
        match groups.entry(key) {
            std::collections::btree_map::Entry::Vacant(slot) => {
                slot.insert(LoweredValue::RecordVec(record_fields_from_vec(
                    lowered_projected_record_value(
                        &state.projection,
                        &item,
                        indices.as_ref(),
                        span,
                    )?,
                )));
            }
            std::collections::btree_map::Entry::Occupied(mut slot) => {
                if let LoweredValue::RecordVec(acc) = slot.get_mut() {
                    if state.output_fields_unique
                        && lowered_projected_acc_layout_matches(&state.projection, acc)
                    {
                        for (index, (_, source_field)) in
                            state.projection.value_fields.iter().enumerate()
                        {
                            let field_value =
                                if let (LoweredValue::RecordVec(record), Some(indices)) =
                                    (&item, indices.as_ref())
                                {
                                    record[indices.values[index]].1.clone()
                                } else {
                                    lowered_record_field_value(&item, *source_field).ok_or_else(
                                        || {
                                            RuntimeError::new("missing-field", source_field.to_string())
                                                .with_span(span)
                                        },
                                    )?
                                };
                            let acc_value = &mut Arc::make_mut(acc)[index].1;
                            *acc_value = lowered_sum_values(
                                std::mem::replace(acc_value, LoweredValue::Unit),
                                field_value,
                                span,
                            )?;
                        }
                    } else {
                        for (name, source_field) in &state.projection.value_fields {
                            let field_value = lowered_record_field_value(&item, *source_field)
                                .ok_or_else(|| {
                                    RuntimeError::new("missing-field", source_field.to_string())
                                        .with_span(span)
                                })?;
                            if let Some(acc_value) = lowered_record_vec_get_mut(
                                Arc::make_mut(acc),
                                *name,
                            ) {
                                *acc_value = lowered_sum_values(
                                    std::mem::replace(acc_value, LoweredValue::Unit),
                                    field_value,
                                    span,
                                )?;
                            } else {
                                lowered_record_vec_insert(acc, *name, field_value);
                            }
                        }
                    }
                } else {
                    let prev = std::mem::replace(slot.get_mut(), LoweredValue::Unit);
                    *slot.get_mut() = lowered_reduce_combine(
                        ReduceByOp::Sum,
                        prev,
                        LoweredValue::RecordVec(record_fields_from_vec(lowered_projected_record_value(
                            &state.projection,
                            &item,
                            indices.as_ref(),
                            span,
                        )?)),
                        span,
                    )?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod bytes_argument_tests {
    use super::*;

    #[test]
    fn from_ints_checks_element_types_before_byte_ranges() {
        let span = Span::new(crate::source::SourceId::new(0), 4, 9);
        let mixed = vec![LoweredValue::Int(256), LoweredValue::Bool(false), LoweredValue::Null];
        for input in [LoweredValue::List(mixed.clone()), LoweredValue::SharedList(Arc::new(mixed))] {
            let error = lowered_bytes_from_ints(&input, span).unwrap_err();
            assert_eq!(error.kind, "type-error");
            assert_eq!(error.message, "bytes.from_ints expected List[Int], found List containing Bool");
            assert_eq!(error.span, Some(span));
        }
        let error = lowered_bytes_from_ints(&LoweredValue::Null, span).unwrap_err();
        assert_eq!(error.kind, "type-error");
        assert_eq!(error.message, "bytes.from_ints expected List[Int]");
        assert_eq!(error.span, Some(span));
    }

    #[test]
    fn lowered_bytes_zero_and_concat_return_shared_bytes_with_unchanged_errors() {
        let span = Span::new(crate::source::SourceId::new(0), 0, 0);
        let mut evaluator = Evaluator::new(Vec::new());

        let length = 1usize << 20;
        let zero = evaluator
            .eval_lowered_module_call_values(
                RuntimeOp::BytesZero,
                NativeArgumentValues::new(vec![Some(LoweredValue::Int(length as i64))]),
                span,
                None,
            )
            .expect("bytes.zero");
        let ControlFlow::Continue(value) = zero else { panic!("bytes.zero returns a value") };
        let LoweredValue::ResultOk(payload) = value else { panic!("bytes.zero returns a Result") };
        let LoweredValue::Bytes(bytes) = payload.as_ref() else { panic!("bytes.zero returns Bytes") };
        assert_eq!(bytes.len(), length);
        assert!(bytes.iter().all(|byte| *byte == 0));

        let negative = evaluator
            .eval_lowered_module_call_values(
                RuntimeOp::BytesZero,
                NativeArgumentValues::new(vec![Some(LoweredValue::Int(-1))]),
                span,
                None,
            )
            .expect("bytes.zero negative length");
        let ControlFlow::Continue(value) = negative else { panic!("bytes.zero returns a value") };
        let LoweredValue::ResultErr(error) = value else { panic!("bytes.zero negative length is Err") };
        let Value::Error(error) = error.as_ref() else { panic!("bytes.zero negative length is an Error") };
        assert_eq!(error.kind, "bytes-zero");
        assert_eq!(error.message, "length cannot be negative");
        assert_eq!(error.span, Some(span));

        let huge = evaluator
            .eval_lowered_module_call_values(
                RuntimeOp::BytesZero,
                NativeArgumentValues::new(vec![Some(LoweredValue::Int(i64::MAX))]),
                span,
                None,
            )
            .expect("bytes.zero huge length");
        let ControlFlow::Continue(value) = huge else { panic!("bytes.zero returns a value") };
        let LoweredValue::ResultErr(error) = value else { panic!("bytes.zero huge length is Err") };
        let Value::Error(error) = error.as_ref() else { panic!("bytes.zero huge length is an Error") };
        assert_eq!(error.kind, "bytes-zero");
        assert_eq!(error.errno(), Some(i64::from(libc::ENOMEM)));
        assert_eq!(error.span, Some(span));

        let first: Arc<[u8]> = Arc::from(&[b'a'; 4096][..]);
        let second: Arc<[u8]> = Arc::from(&[b'b'; 8192][..]);
        let total = first.len() + second.len();
        let items = vec![LoweredValue::Bytes(first.into()), LoweredValue::Bytes(second.into())];
        let concat = evaluator
            .eval_lowered_module_call_values(
                RuntimeOp::BytesConcat,
                NativeArgumentValues::new(vec![Some(LoweredValue::List(items))]),
                span,
                None,
            )
            .expect("bytes.concat");
        let ControlFlow::Continue(value) = concat else { panic!("bytes.concat returns a value") };
        let LoweredValue::Bytes(joined) = value else { panic!("bytes.concat returns Bytes") };
        assert_eq!(joined.len(), total);
        assert!(joined[..4096].iter().all(|byte| *byte == b'a'));
        assert!(joined[4096..].iter().all(|byte| *byte == b'b'));

        let part_a = [b'a'; 4096];
        let part_b = [b'b'; 8192];
        let parts: [&[u8]; 2] = [&part_a, &part_b];
        assert_eq!(&*bytes_module::concat(&parts), &*joined);
        let zeroed = bytes_module::zero_arc(length as i64, span).expect("zero_arc");
        assert_eq!(zeroed.len(), length);
        assert!(zeroed.iter().all(|byte| *byte == 0));
        let ints = bytes_module::from_ints([65_i64, 66, 67].into_iter(), span).expect("from_ints");
        assert_eq!(&*ints, b"ABC");
        let squeezed = bytes_module::squeeze(b"\xff\xffx\xff", 255, span).expect("squeeze");
        assert_eq!(&*squeezed, b"\xffx\xff");
        let packed = bytes_module::pack_int_le(0x1122_3344, 4, span).expect("pack_int_le");
        assert_eq!(&*packed, b"\x44\x33\x22\x11");
    }
}

#[cfg(test)]
mod record_binding_tests {
    use super::*;
    use crate::runtime::eval::LoweredCompFields;

    #[test]
    fn storage_rechecks_shared_records_on_contract_change_and_write() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let cache = CheckedStorageRecord::default();
            let name = Name::intern("count");
            let unsigned = Type::Record(BTreeMap::from([(name, Type::UInt)]).into());
            let signed = Type::Record(BTreeMap::from([(name, Type::Int)]).into());
            let mut fields = record_fields_from_vec(vec![(name, LoweredValue::Int(-1))]);
            let check = |fields, ty| cache.accepts(&LoweredValue::RecordVec(fields), ty);
            assert!(check(Arc::clone(&fields), &signed));
            assert!(!check(Arc::clone(&fields), &unsigned));
            Arc::make_mut(&mut fields)[0].1 = LoweredValue::Int(1);
            assert!(check(Arc::clone(&fields), &unsigned));
            assert_eq!(Arc::strong_count(&fields), 1);
            assert_eq!(Arc::weak_count(&fields), 1);
            let saved = Arc::clone(&fields);
            Arc::make_mut(&mut fields)[0].1 = LoweredValue::Int(-2);
            assert!(!check(Arc::clone(&fields), &unsigned));
            assert!(check(Arc::clone(&saved), &unsigned));
            let mut sole = saved;
            Arc::make_mut(&mut sole)[0].1 = LoweredValue::Int(-3);
            assert!(!check(Arc::clone(&sole), &unsigned));
            assert!(check(sole, &signed));
        });
    }

    #[test]
    fn a_nested_list_is_checked_again_after_a_write_and_after_a_type_change() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let (rows, count) = (Name::intern("rows"), Name::intern("count"));
            let holds = |item: Type| Type::Record(BTreeMap::from([(rows, Type::List(Box::new(item))), (count, Type::Int)]).into());
            let (unsigned, signed) = (holds(Type::UInt), holds(Type::Int));
            let outer = |list: &Arc<Vec<LoweredValue>>, n| {
                LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(rows, LoweredValue::SharedList(Arc::clone(list))), (count, LoweredValue::Int(n))]))
            };
            let mut list = Arc::new(vec![LoweredValue::Int(1); 100]);
            assert!(lowered_value_fits(&outer(&list, 1), &unsigned));
            assert!(container_was_accepted(Arc::as_ptr(&list) as usize, &Type::List(Box::new(Type::UInt))));
            assert!(!container_was_accepted(Arc::as_ptr(&list) as usize, &Type::List(Box::new(Type::Str))));
            assert!(lowered_value_fits(&outer(&list, 2), &unsigned));
            assert!(!lowered_value_fits(&outer(&list, 2), &holds(Type::Str)));

            let kept = Arc::clone(&list);
            Arc::make_mut(&mut list)[99] = LoweredValue::Int(-1);
            assert!(!lowered_value_fits(&outer(&list, 3), &unsigned));
            assert!(lowered_value_fits(&outer(&list, 3), &signed));
            assert!(lowered_value_fits(&outer(&kept, 3), &unsigned));

            let mut sole = kept;
            crate::runtime::eval::append_shared_list(&mut sole, &mut vec![LoweredValue::Int(-5)]);
            assert!(!lowered_value_fits(&outer(&sole, 4), &unsigned));
            let mut grown = Arc::new(vec![LoweredValue::Int(1); 100]);
            assert!(lowered_value_fits(&outer(&grown, 5), &unsigned));
            crate::runtime::eval::append_shared_list(&mut grown, &mut vec![LoweredValue::Int(5)]);
            assert!(lowered_value_fits(&outer(&grown, 5), &unsigned));
            assert_eq!(Arc::strong_count(&grown), 1);
        });
    }

    #[test]
    fn a_nested_map_is_checked_again_after_a_write_and_with_its_keys() {
        let map = |key: Type, item: Type| Type::List(Box::new(Type::Map(Box::new(key), Box::new(item))));
        let mut entries = Arc::new((0..50).map(|n| (MapKey::Int(n), LoweredValue::Int(n))).collect::<BTreeMap<_, _>>());
        let outer = |entries: &Arc<BTreeMap<MapKey, LoweredValue>>| LoweredValue::List(vec![LoweredValue::Map(Arc::clone(entries))]);
        assert!(lowered_value_fits(&outer(&entries), &map(Type::Int, Type::UInt)));
        assert!(!lowered_value_fits(&outer(&entries), &map(Type::Str, Type::UInt)));
        Arc::make_mut(&mut entries).insert(MapKey::Int(7), LoweredValue::Int(-7));
        assert!(!lowered_value_fits(&outer(&entries), &map(Type::Int, Type::UInt)));
        assert!(lowered_value_fits(&outer(&entries), &map(Type::Int, Type::Int)));
    }

    #[test]
    fn map_parameter_rechecks_edits_without_retaining_the_map() {
        let cache = CheckedRecordArguments::default();
        let positive = Type::Map(Box::new(Type::Str), Box::new(Type::UInt));
        let key = MapKey::Str(Arc::from("count"));
        let mut map = Arc::new(BTreeMap::from([(key.clone(), LoweredValue::Int(7))]));
        let call = |entries| cache.accepts(0, 1, &LoweredValue::Map(entries), &positive);
        assert!(call(Arc::clone(&map)));
        assert_eq!(Arc::strong_count(&map), 1);
        assert_eq!(Arc::weak_count(&map), 1);
        assert!(call(Arc::clone(&map)));
        let snapshot = Arc::clone(&map);
        Arc::make_mut(&mut map).insert(key.clone(), LoweredValue::Int(-1));
        assert!(!call(Arc::clone(&map)));
        assert!(call(Arc::clone(&snapshot)));
        drop(map);
        let mut owned = snapshot;
        Arc::make_mut(&mut owned).insert(key, LoweredValue::Int(-2));
        assert!(!call(Arc::clone(&owned)));
        assert!(!call(owned));
    }

    #[test]
    fn record_parameter_rechecks_replacements_and_does_not_retain_values() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let name = Name::intern("count");
            let positive = Type::Record(BTreeMap::from([(name, Type::UInt)]).into());
            let cache = CheckedRecordArguments::default();
            let mut fields = record_fields_from_vec(vec![(name, LoweredValue::Int(2))]);
            let value = LoweredValue::RecordVec(Arc::clone(&fields));
            let original = Arc::downgrade(&fields);
            assert!(cache.accepts(0, 1, &value, &positive));
            assert!(cache.accepts(0, 1, &value, &positive));
            drop(value);
            Arc::make_mut(&mut fields)[0].1 = LoweredValue::Int(-2);
            assert!(original.upgrade().is_none());
            let changed = LoweredValue::RecordVec(Arc::clone(&fields));
            assert!(!cache.accepts(0, 1, &changed, &positive));
        });
    }

    #[test]
    fn list_parameter_rechecks_replacements_and_does_not_retain_values() {
        let positive = Type::List(Box::new(Type::UInt));
        let cache = CheckedRecordArguments::default();
        let mut items = Arc::new(vec![LoweredValue::Int(1), LoweredValue::Int(2)]);
        let value = LoweredValue::SharedList(Arc::clone(&items));
        let original = Arc::downgrade(&items);
        assert!(cache.accepts(0, 1, &value, &positive));
        assert!(cache.accepts(0, 1, &value, &positive));
        drop(value);
        Arc::make_mut(&mut items)[1] = LoweredValue::Int(-2);
        assert!(original.upgrade().is_none());
        let changed = LoweredValue::SharedList(Arc::clone(&items));
        assert!(!cache.accepts(0, 1, &changed, &positive));
        let other = LoweredValue::SharedList(Arc::new(vec![LoweredValue::Int(-3)]));
        let _alias = other.clone();
        assert!(!cache.accepts(0, 1, &other, &positive));
        let unshared = LoweredValue::SharedList(Arc::new(vec![LoweredValue::Int(-4)]));
        assert!(!cache.accepts(0, 1, &unshared, &positive));
        let accepted = LoweredValue::SharedList(Arc::new(vec![LoweredValue::Int(5)]));
        let alias = accepted.clone();
        assert!(cache.accepts(0, 1, &accepted, &positive));
        let LoweredValue::SharedList(mut owned) = alias else { unreachable!() };
        drop(accepted);
        Arc::make_mut(&mut owned)[0] = LoweredValue::Int(-5);
        assert!(!cache.accepts(0, 1, &LoweredValue::SharedList(Arc::clone(&owned)), &positive));
    }

    #[test]
    fn list_parameter_checks_only_the_items_appended_to_an_accepted_list() {
        let positive = Type::List(Box::new(Type::UInt));
        let cache = CheckedRecordArguments::default();
        let call = |items: &Arc<Vec<LoweredValue>>| cache.accepts(0, 1, &LoweredValue::SharedList(Arc::clone(items)), &positive);
        let mut items = Arc::new(vec![LoweredValue::Int(1), LoweredValue::Int(2)]);
        assert!(call(&items));
        let accepted = Arc::downgrade(&items);
        super::super::append_shared_list(&mut items, &mut vec![LoweredValue::Int(3)]);
        assert_eq!(super::super::shared_list_extension(&accepted, &items), Some(2));
        let slot = |items: &Arc<Vec<LoweredValue>>| super::super::allocation_slot(Arc::as_ptr(items) as usize, super::super::LIST_EXTENSION_CACHE);
        let first = slot(&items);
        super::super::append_shared_list(&mut items, &mut vec![LoweredValue::Int(4), LoweredValue::Int(5)]);
        assert_eq!(super::super::shared_list_extension(&accepted, &items), (slot(&items) != first).then_some(2));
        assert!(call(&items));
        super::super::append_shared_list(&mut items, &mut vec![LoweredValue::Int(-6)]);
        assert!(!call(&items));

        let mut items = Arc::new(vec![LoweredValue::Int(1), LoweredValue::Int(2)]);
        assert!(call(&items));
        let accepted = Arc::downgrade(&items);
        Arc::make_mut(&mut items)[0] = LoweredValue::Int(-1);
        super::super::append_shared_list(&mut items, &mut vec![LoweredValue::Int(3)]);
        assert_eq!(super::super::shared_list_extension(&accepted, &items), None);
        assert!(!call(&items));

        let mut items = Arc::new(vec![LoweredValue::Int(1)]);
        assert!(call(&items));
        let other = Arc::new(vec![LoweredValue::Int(-1)]);
        let mut grown = Arc::clone(&other);
        let _source = Arc::downgrade(&other);
        super::super::append_shared_list(&mut grown, &mut vec![LoweredValue::Int(2)]);
        assert!(!call(&grown));
        super::super::append_shared_list(&mut items, &mut vec![LoweredValue::Int(2)]);
        assert!(!cache.accepts(0, 1, &LoweredValue::SharedList(Arc::clone(&items)), &Type::List(Box::new(Type::Str))));
    }

    #[test]
    fn an_accepted_list_stays_remembered_while_another_list_parameter_is_checked() {
        let positive = Type::List(Box::new(Type::UInt));
        let cache = CheckedRecordArguments::default();
        let set = |items: &Arc<Vec<LoweredValue>>| super::accepted_set(Arc::as_ptr(items) as usize);
        let mut lists: Vec<Arc<Vec<LoweredValue>>> = (0..8)
            .map(|value| Arc::new(vec![LoweredValue::Int(value); super::ACCEPTED_CONTAINER_MIN_LEN]))
            .collect();
        // Lists that share a set fill it together; pick a pair in different sets
        // so both are checked.
        let other = (1..lists.len())
            .find(|&index| set(&lists[index]) != set(&lists[0]))
            .expect("two of eight lists land in different sets");
        let second = lists.swap_remove(other);
        let first = lists.swap_remove(0);
        let call = |items: &Arc<Vec<LoweredValue>>| cache.accepts(0, 1, &LoweredValue::SharedList(Arc::clone(items)), &positive);
        assert!(call(&first));
        assert!(call(&second));
        assert!(super::container_was_accepted(Arc::as_ptr(&first) as usize, &positive));
        assert!(super::container_was_accepted(Arc::as_ptr(&second) as usize, &positive));
        assert!(call(&first));
        assert!(super::container_was_accepted(Arc::as_ptr(&first) as usize, &positive));
        assert!(call(&second));
        assert!(super::container_was_accepted(Arc::as_ptr(&second) as usize, &positive));
    }

    #[test]
    fn lists_in_one_accepted_set_are_remembered_together() {
        let positive = Type::List(Box::new(Type::UInt));
        let cache = CheckedRecordArguments::default();
        let call = |items: &Arc<Vec<LoweredValue>>| cache.accepts(0, 1, &LoweredValue::SharedList(Arc::clone(items)), &positive);
        let mut lists: Vec<Arc<Vec<LoweredValue>>> = Vec::new();
        let mut sets: std::collections::BTreeMap<usize, Vec<usize>> = std::collections::BTreeMap::new();
        let mut full = None;
        for value in 0..1024usize {
            lists.push(Arc::new(vec![LoweredValue::Int((value % 7) as i64); super::ACCEPTED_CONTAINER_MIN_LEN]));
            let index = lists.len() - 1;
            let members = sets.entry(super::accepted_set(Arc::as_ptr(&lists[index]) as usize)).or_default();
            members.push(index);
            if members.len() == super::ACCEPTED_WAYS { full = Some(members.clone()); break; }
        }
        let members = full.expect("1024 allocations fill a 4-way set");
        for &index in &members { assert!(call(&lists[index])); }
        // Interleaved checks find every one of them remembered.
        for _ in 0..2 {
            for &index in &members {
                assert!(super::container_was_accepted(Arc::as_ptr(&lists[index]) as usize, &positive));
                assert!(call(&lists[index]));
            }
        }
        // The next list in the same set takes one way and leaves the others.
        // Lists that land elsewhere stay alive so the allocator hands out new
        // addresses instead of reusing one freed address.
        let target = super::accepted_set(Arc::as_ptr(&lists[members[0]]) as usize);
        let mut extra = None;
        for value in 0..1024usize {
            let list: Arc<Vec<LoweredValue>> = Arc::new(vec![LoweredValue::Int((value % 5) as i64); super::ACCEPTED_CONTAINER_MIN_LEN]);
            if super::accepted_set(Arc::as_ptr(&list) as usize) == target {
                extra = Some(list);
                break;
            }
            lists.push(list);
        }
        let extra = extra.expect("another allocation lands in the same set");
        assert!(call(&extra));
        let kept = members.iter().filter(|&&index| super::container_was_accepted(Arc::as_ptr(&lists[index]) as usize, &positive)).count();
        assert_eq!(kept, super::ACCEPTED_WAYS - 1, "one way rotated, the rest of the set stays remembered");
        assert!(super::container_was_accepted(Arc::as_ptr(&extra) as usize, &positive));
    }

    #[test]
    fn record_binding_selects_all_fields_before_writing_any_slot() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let span = Span::new(crate::source::SourceId::new(0), 0, 1);
            let mut nested = LoweredCompFields::new();
            nested.push((
                Name::intern("missing"),
                Box::new(LoweredCompTarget::Slot(1)),
                span,
            ));
            let mut fields = LoweredCompFields::new();
            fields.push((
                Name::intern("first"),
                Box::new(LoweredCompTarget::Slot(0)),
                span,
            ));
            fields.push((
                Name::intern("nested"),
                Box::new(LoweredCompTarget::Record { fields: nested }),
                span,
            ));
            let source = LoweredValue::Record(Arc::new(std::collections::BTreeMap::from([
                (Arc::from("first"), LoweredValue::Int(9)),
                (
                    Arc::from("nested"),
                    LoweredValue::Record(Arc::new(std::collections::BTreeMap::new())),
                ),
            ])));
            let mut slots = [LoweredValue::Int(1), LoweredValue::Int(2)];
            let error = bind_lowered_comp_target(
                &LoweredCompTarget::Record { fields },
                source,
                &mut slots,
                span,
            )
            .unwrap_err();
            assert_eq!(error.kind, "missing-field");
            assert_eq!(slots, [LoweredValue::Int(1), LoweredValue::Int(2)]);
        });
    }
}

#[cfg(test)]
mod fs_root_identity_tests {
    use super::*;

    #[test]
    fn opaque_fs_root_identity_rejects_records_and_foreign_evaluator_owners() {
        let span = Span::new(crate::source::SourceId::new(0), 0, 1);
        let owner = Arc::new(());
        let capability = LoweredValue::FsRoot(super::super::FsRootValue {
            id: 1,
            owner: owner.clone(),
        });
        assert_eq!(lowered_root_id(&capability, &owner, span).unwrap(), 1);
        assert_eq!(
            lowered_root_id(&capability.clone(), &owner, span).unwrap(),
            1
        );
        assert_eq!(
            lowered_root_id(&capability, &Arc::new(()), span)
                .unwrap_err()
                .kind,
            "fs-root"
        );
        let forged = LoweredValue::Record(Arc::new(BTreeMap::from([(
            Arc::from("id"),
            LoweredValue::Int(1),
        )])));
        assert_eq!(
            lowered_root_id(&forged, &owner, span).unwrap_err().kind,
            "type-error"
        );
    }
}

#[cfg(test)]
mod scalar_cursor_tests {
    use super::*;

    #[test]
    fn scalar_cursor_retains_one_source_and_builds_only_reached_views() {
        let source: Arc<str> = Arc::from("é".repeat(65_536));
        let mut cursor = LoweredScalarCursor::try_new(LoweredValue::Str(source.clone()))
            .ok()
            .unwrap();
        assert_eq!(Arc::strong_count(&source), 2);
        for offset in 0..3 {
            let Some(LoweredValue::StrView(view)) = cursor.next() else {
                panic!("scalar view")
            };
            assert!(Arc::ptr_eq(&source, &view.text));
            assert_eq!((view.start(), view.end()), (offset * 2, offset * 2 + 2));
            assert_eq!(view.as_str(), "é");
            assert_eq!(Arc::strong_count(&source), 3);
        }
        let LoweredScalarCursor::Str { position, end, .. } = cursor else {
            panic!("Str cursor")
        };
        assert_eq!((position, end), (6, source.len()));
        assert_eq!(Arc::strong_count(&source), 2);
    }

    #[test]
    fn scalar_cursor_preserves_string_and_byte_view_bounds() {
        let text: Arc<str> = Arc::from("aé🙂z");
        let view = lowered_str_view_value(text.clone(), 1, 7);
        let mut cursor = LoweredScalarCursor::try_new(view).ok().unwrap();
        assert_eq!(
            cursor.next().unwrap().into_value(),
            Value::Str(Arc::from("é"))
        );
        assert_eq!(
            cursor.next().unwrap().into_value(),
            Value::Str(Arc::from("🙂"))
        );
        assert!(cursor.next().is_none());
        let source: Arc<[u8]> = Arc::from([7, 0, 128, 255, 8]);
        let view = crate::runtime::eval::lowered_bytes_view_value(source.clone().into(), 1, 4);
        let mut cursor = LoweredScalarCursor::try_new(view).ok().unwrap();
        assert_eq!(Arc::strong_count(&source), 2);
        assert!(matches!(cursor.next(), Some(LoweredValue::Int(0))));
        assert!(matches!(cursor.next(), Some(LoweredValue::Int(128))));
        assert!(matches!(cursor.next(), Some(LoweredValue::Int(255))));
        assert!(cursor.next().is_none());
    }
}

#[cfg(test)]
mod lowered_module_support_authority_tests {
    use super::*;

    #[test]
    fn lowered_module_support_tracks_public_body_rows_and_excludes_internal_rows() {
        for op in [
            RuntimeOp::CpuCount,
            RuntimeOp::ProcessWaitTimeout,
            RuntimeOp::IoFlushStdout,
            RuntimeOp::IoFlushStderr,
            RuntimeOp::UnixKillAll,
            RuntimeOp::UnixExecEnv,
            RuntimeOp::LinuxRootDevice,
            RuntimeOp::TimeMonotonic,
            RuntimeOp::TuiCellWidth,
            RuntimeOp::TuiCellClip,
            RuntimeOp::TuiCellSlice,
            RuntimeOp::TuiCellLeftPad,
            RuntimeOp::TuiCellRightPad,
            RuntimeOp::TuiSafeSingleLine,
            RuntimeOp::TuiReadSecret,
        ] {
            assert!(
                Evaluator::lowered_module_op_supported(op),
                "expected lowered module support for {op:?}"
            );
        }

        for op in [
            RuntimeOp::FsTempDir,
            RuntimeOp::BridgeTypeName,
            RuntimeOp::EnvPathPrepend,
            RuntimeOp::EnvPathAppend,
            RuntimeOp::EnvPathPop,
            RuntimeOp::JsonEncodeLines,
        ] {
            assert!(
                !Evaluator::lowered_module_op_supported(op),
                "unexpected lowered module support for {op:?}"
            );
        }

        #[cfg(feature = "native-tests")]
        assert!(Evaluator::lowered_module_op_supported(RuntimeOp::TestOk));
    }
}

#[cfg(test)]
mod stream_item_attribution_tests {
    use super::*;

    #[test]
    fn receiving_evaluator_emits_carried_trace_without_wrapping_again() {
        let mut evaluator = Evaluator::new(Vec::new()).with_tracing();
        let mut error = RuntimeError::new(
            "division-by-zero",
            "stream stage `map` item 1 failed: division by zero",
        );
        error.stream_item_attribution = Some(StreamItemErrorAttribution {
            stage: "map",
            item_index: 1,
            trace_error: TraceError::new("division-by-zero", "division by zero"),
            trace_emitted: false,
        });

        let error = evaluator.stream_item_runtime_error("par-map", 0, error);
        assert_eq!(
            error.message,
            "stream stage `map` item 1 failed: division by zero"
        );
        let error = evaluator.stream_item_runtime_error("par-map", 0, error);
        assert_eq!(
            error.message,
            "stream stage `map` item 1 failed: division by zero"
        );

        let leaves = evaluator
            .trace_events
            .iter()
            .filter(|event| event.kind == TraceKind::StreamItemError)
            .collect::<Vec<_>>();
        assert_eq!(leaves.len(), 1);
        assert!(matches!(
            &leaves[0].payload,
            TracePayload::StreamItem {
                stage,
                item_index: 1,
                error: Some(error),
            } if stage == "map"
                && error.kind == "division-by-zero"
                && error.message == "division by zero"
        ));
    }
}

#[cfg(test)]
mod checked_storage_tests {
    use super::*;

    #[test]
    fn module_storage_checks_captured_callable_signatures() {
        let owner = crate::symbol::SymbolOwner::new();
        let _symbols = owner.enter();
        let name = Name::intern("item");
        let function = crate::runtime::value::FunctionName::name(name);
        let signature = |return_ty| crate::sema::types::CallableType {
            params: Vec::new(), return_ty: Box::new(return_ty), effects: crate::sema::types::CallableEffects::unknown(),
        };
        let ty = Type::Module(crate::sema::types::Composite::new(crate::sema::types::ModuleType::open(BTreeMap::from([
            (name, crate::sema::types::ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Pure, sig: signature(Type::Int), optional: false }),
        ]))));
        let value = LoweredValue::Module(Arc::new(BTreeMap::from([
            (Arc::from("item"), LoweredValue::Callable(crate::runtime::value::CallableValue::named(crate::sema::types::CallableKind::Pure, function))),
        ])));
        let mut evaluator = Evaluator::new(Vec::new());
        Arc::make_mut(&mut evaluator.module_export_signatures).insert(function, super::super::ModuleExportSignature { kind: CallableKind::Pure, sig: signature(Type::Int) });
        let span = Span::new(crate::source::SourceId::new(0), 0, 0);
        checked_storage_value(&evaluator, &value, &ty, "Service", span).unwrap();
        Arc::make_mut(&mut evaluator.module_export_signatures).insert(function, super::super::ModuleExportSignature { kind: CallableKind::Pure, sig: signature(Type::Str) });
        let error = checked_storage_value(&evaluator, &value, &ty, "Service", span).unwrap_err();
        assert!(error.message.contains("mismatched export `item`"), "{}", error.message);
    }
}

#[cfg(test)]
mod module_image_cache_tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    fn on_large_stack(test: impl FnOnce() + Send + 'static) {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(test)
            .expect("spawn the module image test")
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
    }

    fn prepare(path: &std::path::Path, roots: &Arc<[PathBuf]>, cache: &crate::prepared_cache::PreparedCache) -> PreparedDynamicModule {
        prepare_with_profile(path, roots, Some(cache), &mut None)
    }

    fn prepare_with_profile(path: &std::path::Path, roots: &Arc<[PathBuf]>, cache: Option<&crate::prepared_cache::PreparedCache>, profile: &mut Option<Box<ProfileState>>) -> PreparedDynamicModule {
        let display_path = path.to_string_lossy().into_owned();
        let mut file = std::fs::File::open(path).unwrap();
        let operand = crate::loader::EntryOperand::for_module(path, &file);
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).expect("read the module");
        let span = Span::new(crate::source::SourceId::new(0), 0, 0);
        let reads = crate::loader::ModuleSourceReads::default();
        prepare_dynamic_module(&operand, &display_path, bytes, ModuleSearchContext::new(&operand, Arc::clone(roots), false), span, profile, None, &reads, cache)
            .unwrap_or_else(|error| panic!("prepare {display_path}: {error:?}"))
    }

    fn forget_workspace(roots: &Arc<[PathBuf]>) {
        dynamic_workspaces().lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(roots);
    }

    fn stored_images(cache: &std::path::Path) -> Vec<(OsString, u64, i64, i64)> {
        let mut images = std::fs::read_dir(cache)
            .expect("read the module cache")
            .map(|entry| entry.expect("read a cache entry"))
            .filter(|entry| entry.file_name().as_bytes().ends_with(b".module.xshprep"))
            .map(|entry| {
                let metadata = entry.metadata().expect("stat a module image");
                (entry.file_name(), metadata.ino(), metadata.mtime(), metadata.mtime_nsec())
            })
            .collect::<Vec<_>>();
        images.sort();
        images
    }

    fn sealed_payload(bytes: &[u8]) -> std::ops::Range<usize> {
        let word = |at: usize| usize::try_from(u64::from_le_bytes(bytes[at..at + 8].try_into().expect("an envelope word"))).expect("an envelope length");
        let tag = 16 + word(8) + 32;
        let length = tag + 8 + word(tag);
        length + 8..length + 8 + word(length)
    }

    #[test]
    fn module_manifest_finds_the_stored_image_from_file_bytes_alone() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let plugins = root.path().join("plugins");
            let imports = root.path().join("lib");
            std::fs::create_dir(&plugins).unwrap();
            std::fs::create_dir(&imports).unwrap();
            let module = plugins.join("plugin.xsh");
            let helper = imports.join("helper.xsh");
            let plugin = "##! Plugin.\nuse helper\n## Value.\nexport pure value() -> Int { helper.value() }\n";
            let old = "##! Helper.\n## Value.\nexport pure value() -> Int { 1 }\n";
            std::fs::write(&module, plugin).unwrap();
            std::fs::write(&helper, old).unwrap();
            let roots: Arc<[PathBuf]> = Arc::from(vec![imports]);
            let cache = crate::prepared_cache::PreparedCache::in_directory(root.path().join("cache"));
            drop(prepare(&module, &roots, &cache));
            forget_workspace(&roots);
            let lookup = || -> Option<Vec<u8>> {
                let mut file = std::fs::File::open(&module).ok()?;
                let operand = crate::loader::EntryOperand::for_module(&module, &file);
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes).ok()?;
                let source = crate::loader::entry_source_from_bytes(module.to_str()?, bytes);
                let locator = cache.module_manifest(&operand, &roots, false, &source.sources)?;
                let manifest = locator.read_manifest().ok()?;
                let reads = crate::loader::ModuleSourceReads::default();
                let sources = crate::prepared_cache::replay_module_manifest(source.sources, &manifest, &reads)?;
                locator.closure_entry(&sources, &manifest).read_module_image().ok().map(|stored| stored.image().to_vec())
            };
            let image = lookup().expect("replay the cold manifest without a workspace or checker");
            let modified = helper.metadata().unwrap().modified().unwrap();
            std::fs::write(&helper, old.replace("{ 1 }", "{ 2 }")).unwrap();
            std::fs::File::options().write(true).open(&helper).unwrap().set_modified(modified).unwrap();
            assert!(lookup().is_none());
            std::fs::write(&helper, old).unwrap();
            assert_eq!(lookup().as_ref(), Some(&image));
            let nearer = plugins.join("helper.xsh");
            std::fs::write(&nearer, old).unwrap();
            assert!(lookup().is_none());
            std::fs::remove_file(nearer).unwrap();
            assert_eq!(lookup().as_ref(), Some(&image));
        });
    }

    #[test]
    fn a_cached_module_program_keeps_the_names_its_module_declared() {
        on_large_stack(|| {
            let root = tempfile::TempDir::new().expect("create the module fixture");
            let modules = root.path().join("modules");
            let cache_directory = root.path().join("cache");
            std::fs::create_dir(&modules).expect("create the module root");
            std::fs::write(modules.join("shade.xsh"), "##! Shade.\n## Depth.\nexport const depth = 2\n").expect("write shade");
            std::fs::write(
                modules.join("palette.xsh"),
                "##! Palette.\nuse shade\n\n## Colors.\nexport let retained_cerulean = shade.depth\n",
            )
            .expect("write palette");
            std::fs::write(modules.join("other.xsh"), "##! Other.\nuse shade\n\n## Depth.\nexport let depth = shade.depth\n").expect("write other");
            let roots: Arc<[PathBuf]> = Arc::from(vec![modules.clone()]);
            let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());

            drop(prepare(&modules.join("palette.xsh"), &roots, &cache));
            forget_workspace(&roots);
            let stored = stored_images(&cache_directory);
            assert_eq!(stored.len(), 1, "the cold preparation stores one module image");

            let warm = prepare(&modules.join("palette.xsh"), &roots, &cache);
            assert_eq!(stored_images(&cache_directory), stored, "the warm preparation rebuilt the module image");
            let (exported, spelling) = warm
                .exported_let_names
                .iter()
                .map(|name| (*name, name.with_str(str::to_owned)))
                .find(|(_, spelling)| spelling == "retained_cerulean")
                .expect("the warm module exports its value");

            std::fs::write(modules.join("shade.xsh"), "##! Shade.\n## Depth.\nexport const depth = 3\n").expect("edit shade");
            drop(prepare(&modules.join("other.xsh"), &roots, &cache));
            forget_workspace(&roots);
            assert_eq!(exported.with_str(str::to_owned), spelling, "the warm module released a name it declared");
        });
    }

    #[test]
    fn a_module_image_the_verifier_refuses_decodes_first() {
        const LITERAL: &[u8] = b"forgeable-literal";
        on_large_stack(|| {
            let root = tempfile::TempDir::new().expect("create the module fixture");
            let modules = root.path().join("modules");
            let cache_directory = root.path().join("cache");
            std::fs::create_dir(&modules).expect("create the module root");
            let module = modules.join("forgeable.xsh");
            std::fs::write(
                &module,
                "##! Forgeable.\n\npure checked(file: RelPath, count: Int = 0) -> RelPath {\n  let _ = count\n  file\n}\n\n## A relative path.\nexport let kept = checked(p\"forgeable-literal\", count: 42)\n",
            )
            .expect("write forgeable");
            let roots: Arc<[PathBuf]> = Arc::from(vec![modules.clone()]);
            let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());

            drop(prepare(&module, &roots, &cache));
            forget_workspace(&roots);
            let mut workspace = crate::loader::DynamicLoadWorkspace::default();
            let bytes = std::fs::read(&module).unwrap();
            let loaded = workspace.load_entry(module.to_str().unwrap(), &module, bytes, &roots, &crate::loader::ModuleSourceReads::default(), None).ok().unwrap();
            let sources = Arc::new(loaded.sources);
            let layout = Arc::new(super::super::indexed::full::program_image::ModuleImageLayout::new(&loaded.parsed.arena, loaded.entry_id, &sources).unwrap());
            let digests = super::super::prepared_image::source_digests(&sources);
            let [(name, ..)] = &stored_images(&cache_directory)[..] else { panic!("the preparation stores one module image") };
            let sealed = std::fs::read(cache_directory.join(name)).expect("read the module image");
            let image = &sealed[sealed_payload(&sealed)];
            let decode = |image: &[u8]| {
                super::super::indexed::full::program_image::decode_verified_module_image(image, Arc::clone(&sources), &digests, crate::symbol::SymbolOwner::new(), &layout)
                    .map(drop)
            };
            assert_eq!(decode(image), Ok(()));
            let literals = image.windows(LITERAL.len()).enumerate().filter(|(_, window)| *window == LITERAL).map(|(at, _)| at).collect::<Vec<_>>();
            let [literal] = literals[..] else { panic!("the image should hold the path literal once: {literals:?}") };
            let mut forged = image.to_vec();
            forged[literal] = b'/';
            let refused = decode(&forged).expect_err("the verifier accepted an absolute path for a relative one");
            assert!(
                matches!(&refused, super::super::indexed::full::program_image::ImageError::Malformed(message) if message.starts_with("decoded module program failed verification: ")),
                "{refused:?}"
            );
        });
    }

    fn prepare_profiled(path: &std::path::Path, roots: &Arc<[PathBuf]>, cache: Option<&crate::prepared_cache::PreparedCache>) -> (bool, std::collections::BTreeMap<&'static str, u64>) {
        let display_path = path.to_string_lossy().into_owned();
        let mut file = std::fs::File::open(path).unwrap();
        let operand = crate::loader::EntryOperand::for_module(path, &file);
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).expect("read the module");
        let span = Span::new(crate::source::SourceId::new(0), 0, 0);
        let reads = crate::loader::ModuleSourceReads::default();
        let mut profile = Some(Box::new(ProfileState::default()));
        let prepared = prepare_dynamic_module(&operand, &display_path, bytes, ModuleSearchContext::new(&operand, Arc::clone(roots), false), span, &mut profile, None, &reads, cache);
        forget_workspace(roots);
        let mut profile = profile.expect("the preparation keeps its profile");
        profile.finish();
        let mut phases = std::collections::BTreeMap::new();
        for site in &profile.sites {
            if let Some(phase) = site.key.kind.phase_name() {
                *phases.entry(phase).or_default() += site.calls;
            }
        }
        (prepared.is_ok(), phases)
    }

    #[test]
    fn module_preparation_profiles_each_phase_once_in_every_cache_state() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let modules = root.path().join("modules");
            std::fs::create_dir(&modules).unwrap();
            std::fs::write(modules.join("helper.xsh"), "##! Helper.\n## Value.\nexport pure value() -> Int { 1 }\n").unwrap();
            let checked = modules.join("checked.xsh");
            std::fs::write(&checked, "##! Checked.\nuse helper\n## Value.\nexport pure value() -> Int { helper.value() + 1 }\n").unwrap();
            let rejected = modules.join("rejected.xsh");
            std::fs::write(&rejected, "##! Rejected.\nuse helper\n## Value.\nexport let value: Int = \"many\"\n").unwrap();
            let roots: Arc<[PathBuf]> = Arc::from(vec![modules]);
            let cache = crate::prepared_cache::PreparedCache::in_directory(root.path().join("cache"));
            let prepared = std::collections::BTreeMap::from([("check", 1), ("lower", 1), ("parse", 1)]);
            let failed = std::collections::BTreeMap::from([("check", 1), ("parse", 1)]);
            let installed = std::collections::BTreeMap::from([("lower", 1), ("parse", 1)]);
            for (label, cache) in [("off", None), ("cold", Some(&cache)), ("warm", Some(&cache))] {
                let expected = if label == "warm" { &installed } else { &prepared };
                assert_eq!(prepare_profiled(&checked, &roots, cache), (true, expected.clone()), "{label}: a prepared module");
                assert_eq!(prepare_profiled(&rejected, &roots, cache), (false, failed.clone()), "{label}: a module that fails to check");
            }
            plant_refused_module_image(&checked, &roots, &cache);
            assert_eq!(prepare_profiled(&checked, &roots, Some(&cache)), (true, prepared.clone()), "a refused image of a prepared module");
            plant_refused_module_image(&rejected, &roots, &cache);
            assert_eq!(prepare_profiled(&rejected, &roots, Some(&cache)), (false, failed.clone()), "a refused image of a module that fails to check");
        });
    }

    fn plant_refused_module_image(path: &std::path::Path, roots: &Arc<[PathBuf]>, cache: &crate::prepared_cache::PreparedCache) {
        let display_path = path.to_string_lossy().into_owned();
        let file = std::fs::File::open(path).unwrap();
        let operand = crate::loader::EntryOperand::for_module(path, &file);
        let bytes = std::fs::read(path).unwrap();
        let entry_source = crate::loader::entry_source_from_bytes(&display_path, bytes.clone());
        let locator = cache.module_manifest(&operand, roots, false, &entry_source.sources).expect("a module locator");
        let mut probes = crate::loader::EntryProbes::default();
        let mut workspace = crate::loader::DynamicLoadWorkspace::default();
        let loaded = workspace.load_entry(&display_path, &operand.importer, bytes, roots, &crate::loader::ModuleSourceReads::default(), Some(&mut probes)).ok().unwrap();
        let mut arena = loaded.parsed.arena;
        let owner = arena.symbol_owner().clone();
        owner.with_current(|| {
            arena.root_nominal_namespace = Some(Name::intern(operand.resolved_path().to_string_lossy().as_ref()));
            let sources = Arc::new(loaded.sources);
            let layout = super::super::indexed::full::program_image::ModuleImageLayout::new(&arena, loaded.entry_id, &sources).unwrap();
            let store = locator.prepare_module_store(&sources, &arena, &layout.sources, &probes, &loaded.import_resolutions, None).expect("a module image store");
            store.store_module(b"a sealed payload that is not a module image");
        });
    }

    const INTERFACE_HELPER: &str = "##! Helper.\n## Renders a value.\nexport pure render(value: Str, prefix: Str = \"label:\") -> Str { prefix + value }\n## Keeps a value.\nexport pure keep(value) { value }\n";
    const INTERFACE_PLUGIN: &str = r#"##! Plugin.
use helper

## A point.
export type Point = {x: Int, y: Int}

## Failures.
export error PluginError = Broken(detail: Str)

## Colors.
export enum Color { Red, Green }

## A formatting alias.
export let format = helper.render

## Handlers.
export let handlers = [helper.keep]

## Identity.
export pure same(value) { value }

## Moves a point.
export pure shift(point: Point, by: Int) -> Point { Point(x: point.x + by, y: point.y) }

## Fails.
export proc fail_with(detail: Str) -> Result[Int, Error] {
  fail f"broken {detail}"
}
"#;

    const GROUND_HELPER: &str = "##! Helper.\n## Renders a value.\nexport pure render(value: Str, prefix: Str = \"label:\") -> Str { prefix + value }\n## A value.\nexport pure value() -> Int { 1 }\n";
    const GROUND_PLUGIN: &str = r#"##! Plugin.
use ground

proc real_work(x: Int) [fs] -> Str { f"secret {x}" }

## Exported alias.
export let work = real_work

## A formatting alias.
export let format = ground.render

## A number.
export let number = 1

## Doubles.
export pure double(n: Int) -> Int { n * 2 }

## Greets.
export proc greet(name: Str) [io] { print f"hi {name}" }
"#;

    const IDENT_HELPER: &str = "##! Helper.\n\ntype Point = {x: Int}\n\npure take(p: Point) -> Int { p.x }\n\n## A value.\nexport pure value() -> Int { 1 }\n";
    const IDENT_PLUGIN: &str = "##! Plugin.\nuse ihelper\n\n## Total.\nexport pure total() -> Int { ihelper.value() + 1 }\n";

    const SCHEMA_PLUGIN: &str = r#"##! Plugin.

type Raw = {n: Int}

pure bad(x: Raw) -> Raw { Raw(n: x.n - 1) }

## Handlers.
export let handlers = [bad]
"#;

    const SCHEMA_HELPER: &str = "##! Helper.\n\n## A reading.\nexport type Reading = {source: Str, value: Int}\n\n## Settings with a default.\nexport type Settings = {name: Str, level: Int = 1}\n\n## Reads a value.\nexport pure reading(x: Int) -> Reading { Reading(source: \"helper\", value: x) }\n";
    const SCHEMA_EXPORT_PLUGIN: &str = r#"##! Plugin.
use shelper

pure tune(settings: shelper.Settings) -> shelper.Settings { shelper.Settings(name: settings.name, level: settings.level + 1) }

## Reads a value.
export pure read(x: Int) -> shelper.Reading { shelper.reading(x) }

## Tunes settings.
export let tuned = tune
"#;
    const INFERRED_SCHEMA_PLUGIN: &str = "##! Plugin.\nuse shelper\n\n## Reads a value.\nexport pure read(x: Int) { shelper.reading(x) }\n";

    fn interface_fixture_with(plugin_source: &str) -> (tempfile::TempDir, PathBuf, Arc<[PathBuf]>, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let modules = root.path().join("modules");
        std::fs::create_dir(&modules).unwrap();
        std::fs::write(modules.join("helper.xsh"), INTERFACE_HELPER).unwrap();
        std::fs::write(modules.join("ground.xsh"), GROUND_HELPER).unwrap();
        std::fs::write(modules.join("ihelper.xsh"), IDENT_HELPER).unwrap();
        std::fs::write(modules.join("shelper.xsh"), SCHEMA_HELPER).unwrap();
        std::fs::write(modules.join("bhelper.xsh"), BOX_HELPER).unwrap();
        let plugin = modules.join("plugin.xsh");
        std::fs::write(&plugin, plugin_source).unwrap();
        let roots: Arc<[PathBuf]> = Arc::from(vec![modules]);
        let cache = root.path().join("cache");
        (root, plugin, roots, cache)
    }

    fn checkless_hits() -> usize {
        CHECKLESS_MODULE_HITS.with(std::cell::Cell::get)
    }

    fn assert_same_interface(label: &str, warm: &PreparedDynamicModule, cold: &PreparedDynamicModule) {
        assert_eq!(warm.exported_functions, cold.exported_functions, "{label}");
        assert_eq!(warm.exported_let_names, cold.exported_let_names, "{label}");
        let signatures = |prepared: &PreparedDynamicModule| prepared.export_signatures.iter().map(|(name, signature)| ((*name, signature.kind), signature.sig.clone())).collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(signatures(warm), signatures(cold), "{label}");
        assert_eq!(warm.implicit_pure_effects, cold.implicit_pure_effects, "{label}");
        assert_eq!(warm.local_schemes, cold.local_schemes, "{label}");
        assert_eq!(warm.qualified_schemes, cold.qualified_schemes, "{label}");
        assert_eq!(warm.checked_contracts, cold.checked_contracts, "{label}");
    }

    fn assert_warm_interface(plugin_source: &str, checkless: bool) -> PreparedDynamicModule {
        let (_root, plugin, roots, cache_directory) = interface_fixture_with(plugin_source);
        let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());
        let hits = checkless_hits();
        let cold = prepare(&plugin, &roots, &cache);
        assert_eq!(checkless_hits(), hits, "the cold preparation skipped the checker");
        forget_workspace(&roots);
        let stored = stored_images(&cache_directory);
        assert_eq!(stored.len(), 1);
        let warm = prepare(&plugin, &roots, &cache);
        assert_eq!(checkless_hits(), hits + usize::from(checkless), "the warm preparation skipped the checker: {}", checkless_hits() > hits);
        assert_eq!(stored_images(&cache_directory), stored, "the warm preparation rebuilt the module image");
        assert_same_interface("warm", &warm, &cold);
        forget_workspace(&roots);
        warm
    }

    #[test]
    fn the_interface_oracle_leaves_the_workspace_as_a_checkless_hit_does() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let (plugin, _, roots) = link_fixture(&root.path().join("modules"), LINK_HELPER);
            let cache = crate::prepared_cache::PreparedCache::in_directory(root.path().join("cache"));
            let records = || dynamic_workspaces().lock().unwrap()[&roots].module_records().len();
            drop(prepare(&plugin, &roots, &cache));
            assert!(records() > 0, "a checked preparation publishes its imports");
            forget_workspace(&roots);
            let hits = checkless_hits();
            drop(prepare(&plugin, &roots, &cache));
            assert_eq!(checkless_hits(), hits + 1);
            assert_eq!(records(), 0, "the oracle published records a production hit never checks");
            forget_workspace(&roots);
        });
    }

    #[test]
    fn fresh_unit_link_decision_is_independent_of_cache_policy() {
        on_large_stack(|| {
            let plugin_source = "##! Plugin.\nuse common\n\n## Returns the settings level.\nexport pure value(x: Str) -> Int { common.reading(x).level }\n";
            for (annotation, links) in [("", false), (" -> Settings", true)] {
                let (root, plugin, roots, cache_directory) = interface_fixture_with(plugin_source);
                let common = root.path().join("modules/common.xsh");
                std::fs::write(common, format!("##! Common.\n\n## Settings with a default.\nexport type Settings = {{name: Str, level: Int = 1}}\n\n## Reads settings.\nexport pure reading(x: Str){annotation} {{ Settings(name: x) }}\n")).unwrap();
                let off = prepare_with_profile(&plugin, &roots, None, &mut None);
                assert_eq!(off.module_program.has_links(), links, "cache off: {annotation:?}");
                forget_workspace(&roots);
                let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());
                let cold = prepare(&plugin, &roots, &cache);
                assert_eq!(cold.module_program.has_links(), links, "cold: {annotation:?}");
                forget_workspace(&roots);
                let stored = stored_images(&cache_directory);
                let warm = prepare(&plugin, &roots, &cache);
                assert_eq!(warm.module_program.has_links(), links, "warm: {annotation:?}");
                assert_eq!(stored_images(&cache_directory), stored, "warm rebuilt image: {annotation:?}");
                assert_same_interface("warm", &warm, &cold);
                forget_workspace(&roots);
            }
        });
    }

    #[test]
    fn a_warm_module_installs_its_checked_interface_from_the_image() {
        on_large_stack(|| {
            let warm = assert_warm_interface(GROUND_PLUGIN, true);
            assert!(!warm.export_signatures.is_empty() && !warm.checked_contracts.is_empty() && !warm.qualified_schemes.is_empty());
            let warm = assert_warm_interface(IDENT_PLUGIN, true);
            assert!(warm.checked_contracts.len() == 1 && warm.qualified_schemes.is_empty() && warm.module_program.has_links(),
                "a stateless import is linked, so its function is neither copied nor bound into the importer");
            for plugin in [SCHEMA_PLUGIN, SCHEMA_EXPORT_PLUGIN] {
                let warm = assert_warm_interface(plugin, true);
                assert!(warm.checked_contracts.values().any(|contract| !crate::sema::check::scheme_schema_definitions(contract.scheme()).is_empty()));
            }
        });
    }

    #[test]
    fn a_warm_module_with_unbound_interface_facts_is_checked() {
        on_large_stack(|| {
            let warm = assert_warm_interface(INTERFACE_PLUGIN, false);
            assert!(!warm.local_schemes.is_empty() && !warm.export_signatures.is_empty());
            let warm = assert_warm_interface(INFERRED_SCHEMA_PLUGIN, false);
            assert!(warm.checked_contracts.values().any(|contract| contract.scheme().return_schema().is_some()));
        });
    }

    const BOX_HELPER: &str = "##! Helper.\n\n## A box.\nexport type Box[T] = {value: T}\n\n## An inner record.\nexport type Inner = {n: Int}\n\n## Wraps a list.\nexport pure wrap(b: Box[List[Int]]) -> Box[List[Int]] { b }\n";
    const COMPOSITE_SCHEMA_ARGUMENTS: [&str; 9] = [
        "List[Int]", "Int?", "Inner", "Result[Int, Error]", "Map[Str, Int]", "Set[Int]", "Stream[Int]", "Union[Int, Str]", "pure(x: Int) -> Int",
    ];

    #[test]
    fn a_warm_module_with_composite_schema_arguments_installs_the_checked_contract() {
        on_large_stack(|| {
            for argument in COMPOSITE_SCHEMA_ARGUMENTS {
                let root = format!("##! Plugin.\n\n## A box.\nexport type Box[T] = {{value: T}}\n\n## An inner record.\nexport type Inner = {{n: Int}}\n\n## Wraps.\nexport pure wrap(b: Box[{argument}]) -> Box[{argument}] {{ b }}\n");
                assert_warm_interface(&root, true);
                let imported = format!("##! Plugin.\nuse bhelper\n\n## Wraps.\nexport pure wrap(b: bhelper.Box[{}]) -> bhelper.Box[{}] {{ b }}\n## Helper.\nexport pure helper() -> Int {{ 1 }}\n",
                    argument.replace("Inner", "bhelper.Inner"), argument.replace("Inner", "bhelper.Inner"));
                assert_warm_interface(&imported, true);
            }
        });
    }

    #[test]
    fn a_warm_module_whose_inferred_return_schema_is_vacuous_installs_the_checked_contract() {
        on_large_stack(|| {
            for plugin in [
                "##! Plugin.\n\n## Returns its input.\nexport pure id_int(x: Int) { x }\n",
                "##! Plugin.\n\n## Returns its input.\nexport proc p(x: Int) { x }\n",
                "##! Plugin.\n\npure g(x: Int) -> Int { x }\n\n## Calls g.\nexport pure f(x: Int) { g(x) }\n",
                "##! Plugin.\nuse ground\n\n## Calls an import.\nexport pure f(x: Int) { ground.value() + x }\n",
            ] {
                assert_warm_interface(plugin, true);
            }
        });
    }

    #[test]
    fn a_warm_module_with_test_declarations_binds_without_tests() {
        on_large_stack(|| {
            let warm = assert_warm_interface("##! Plugin.\n\n## Doubles a number.\nexport pure double(n: Int) -> Int { n * 2 }\n\ntest doubles {\n  assert double(2) == 4\n}\n", true);
            assert!(warm.checked_contracts.keys().any(|(_, name, _)| name.as_str() == "double"));
            assert!(!warm.checked_contracts.keys().any(|(_, name, _)| name.as_str() == "doubles"));
        });
    }

    #[test]
    fn a_warm_module_binds_wire_enum_schemas_only_from_literal_values() {
        on_large_stack(|| {
            let plugin = |state: &str| format!("##! Plugin.\n{state}\n## A wire enum.\nexport enum State: Str {{ Ready = READY, Empty = \"\" }}\n## A structural record schema.\nexport type Report = {{state: State}}\n## Identity.\nexport pure pass(r: Report) -> Report {{ r }}\n");
            let literal = plugin("const READY = \"ready\"").replace("READY, Empty", "\"ready\", Empty");
            assert_warm_interface(&literal, true);
            let constant = plugin("const prefix = \"rea\"\nconst READY = prefix + \"dy\"");
            assert_warm_interface(&constant, false);
            let (_root, path, roots, cache_directory) = interface_fixture_with(&constant);
            let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());
            let cold = prepare(&path, &roots, &cache);
            forget_workspace(&roots);
            forge_module_image(&path, &constant, &roots, &cache_directory, |program| forge_schema_identities(program, |identity| {
                identity.semantics = crate::sema::check::SchemaSemantics::Retained;
            }));
            let hits = checkless_hits();
            let warm = prepare(&path, &roots, &cache);
            forget_workspace(&roots);
            assert_eq!(checkless_hits(), hits, "the forged wire enum schema semantics were installed");
            assert_same_interface("forged wire enum schema semantics", &warm, &cold);
        });
    }

    #[test]
    fn forged_parameter_flags_are_never_installed() {
        on_large_stack(|| {
            let forgeries: [(&str, &str, fn(&mut super::super::indexed::full::FullProgram)); 3] = [
                ("a defaulted flag without a default", "##! Plugin.\n\n## Greets a name.\nexport pure greet(name: Str) -> Str { name }\n",
                    |program| program.forge_first_parameter_flags(false, true)),
                ("a rest flag on a Str parameter", "##! Plugin.\n\n## Greets a name.\nexport pure greet(name: Str) -> Str { name }\n",
                    |program| program.forge_first_parameter_flags(true, false)),
                ("a rest flag the source does not declare", "##! Plugin.\n\n## Counts items.\nexport pure count(items: List[Int]) -> Int { items.len() }\n",
                    |program| program.forge_first_parameter_flags(true, false)),
            ];
            for (label, plugin_source, forge) in forgeries {
                let (_root, plugin, roots, cache_directory) = interface_fixture_with(plugin_source);
                let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());
                let cold = prepare(&plugin, &roots, &cache);
                forget_workspace(&roots);
                forge_module_image(&plugin, plugin_source, &roots, &cache_directory, forge);
                let hits = checkless_hits();
                let warm = prepare(&plugin, &roots, &cache);
                forget_workspace(&roots);
                assert_eq!(checkless_hits(), hits, "{label}: the forged parameter flags were installed");
                assert_same_interface(label, &warm, &cold);
            }
        });
    }

    fn forge_module_image(
        plugin: &std::path::Path, plugin_source: &str, roots: &Arc<[PathBuf]>, cache_directory: &std::path::Path,
        forge: fn(&mut super::super::indexed::full::FullProgram),
    ) -> (PathBuf, Vec<u8>) {
        let (path, original, forged) = with_stored_module_image(plugin, plugin_source, roots, cache_directory, |decoded, digests, layout| {
            let mut program = decoded.expect("decode the stored image");
            forge(&mut program);
            super::super::indexed::full::program_image::encode_module_image(&program, digests, layout).expect("encode the forged image")
        });
        let range = sealed_payload(&original);
        let mut sealed = original[..range.start - 8].to_vec();
        sealed.extend_from_slice(&(forged.len() as u64).to_le_bytes());
        sealed.extend_from_slice(&forged);
        let checksum = *blake3::hash(&forged).as_bytes();
        sealed.extend_from_slice(&checksum);
        std::fs::write(&path, &sealed).unwrap();
        (path, original)
    }

    /// Decodes the one stored module image as a fresh load of `plugin` would,
    /// and passes the result, the source digests and the layout to `inspect`.
    fn with_stored_module_image<T>(
        plugin: &std::path::Path, plugin_source: &str, roots: &Arc<[PathBuf]>, cache_directory: &std::path::Path,
        inspect: impl FnOnce(
            Result<super::super::indexed::full::FullProgram, super::super::indexed::full::program_image::ImageError>,
            &super::super::indexed::full::program_image::SourceDigests,
            Arc<super::super::indexed::full::program_image::ModuleImageLayout>,
        ) -> T,
    ) -> (PathBuf, Vec<u8>, T) {
        let [(name, ..)] = &stored_images(cache_directory)[..] else { panic!("the preparation stores one module image") };
        let path = cache_directory.join(name);
        let original = std::fs::read(&path).unwrap();
        let range = sealed_payload(&original);
        let mut workspace = crate::loader::DynamicLoadWorkspace::default();
        let loaded = workspace.load_entry(plugin.to_str().unwrap(), plugin, plugin_source.as_bytes().to_vec(), roots, &crate::loader::ModuleSourceReads::default(), None).ok().unwrap();
        let sources = Arc::new(loaded.sources);
        let layout = Arc::new(super::super::indexed::full::program_image::ModuleImageLayout::new(&loaded.parsed.arena, loaded.entry_id, &sources).unwrap());
        let digests = layout.sources.iter().map(|&id| {
            let file = sources.get(id).unwrap();
            (file.name().to_owned(), *blake3::hash(file.text().as_bytes()).as_bytes())
        }).collect::<Vec<_>>();
        let owner = loaded.parsed.arena.symbol_owner().clone();
        let inspected = owner.with_current(|| {
            let decoded = super::super::indexed::full::program_image::decode_verified_module_image(
                &original[range], Arc::clone(&sources), &digests, owner.clone(), &layout,
            );
            inspect(decoded, &digests, Arc::clone(&layout))
        });
        (path, original, inspected)
    }

    fn forge_schema_identities(program: &mut super::super::indexed::full::FullProgram, forge: impl Fn(&mut crate::sema::check::SchemaIdentity)) {
        let identities = program.owned_schema_identities_mut();
        assert!(!identities.is_empty(), "the program owns schema identities");
        identities.values_mut().for_each(forge);
    }

    #[test]
    fn forged_image_facts_the_source_does_not_establish_are_never_installed() {
        on_large_stack(|| {
            let forgeries: [(&str, &str, fn(&mut super::super::indexed::full::FullProgram)); 5] = [
                ("stripped program schemas", SCHEMA_EXPORT_PLUGIN, |program| program.strip_ground_schemas()),
                ("forged schema module and name", SCHEMA_PLUGIN, |program| forge_schema_identities(program, |identity| {
                    identity.module = Some(Arc::from("host"));
                    identity.name = Name::intern("Positive");
                })),
                ("forged structural schema semantics", SCHEMA_PLUGIN, |program| forge_schema_identities(program, |identity| {
                    identity.semantics = crate::sema::check::SchemaSemantics::Retained;
                })),
                ("forged schema defaults", SCHEMA_EXPORT_PLUGIN, |program| forge_schema_identities(program, |identity| {
                    if let crate::sema::check::SchemaSemantics::Content(content) = &identity.semantics {
                        let mut content = (**content).clone();
                        content.defaults = Arc::from("");
                        identity.semantics = crate::sema::check::SchemaSemantics::Content(Arc::new(content));
                    }
                })),
                ("forged retained schema semantics", SCHEMA_EXPORT_PLUGIN, |program| forge_schema_identities(program, |identity| {
                    if matches!(identity.semantics, crate::sema::check::SchemaSemantics::Content(_)) {
                        identity.semantics = crate::sema::check::SchemaSemantics::Structural(Arc::new(crate::sema::types::Type::Record(
                            std::collections::BTreeMap::from([(Name::intern("name"), crate::sema::types::Type::Str), (Name::intern("level"), crate::sema::types::Type::Int)]).into())));
                    }
                })),
            ];
            for (label, plugin_source, forge) in forgeries {
                let (_root, plugin, roots, cache_directory) = interface_fixture_with(plugin_source);
                let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());
                let cold = prepare(&plugin, &roots, &cache);
                forget_workspace(&roots);
                forge_module_image(&plugin, plugin_source, &roots, &cache_directory, forge);
                let hits = checkless_hits();
                let warm = prepare(&plugin, &roots, &cache);
                forget_workspace(&roots);
                assert_eq!(checkless_hits(), hits, "{label}: the forged image facts were installed");
                assert_same_interface(label, &warm, &cold);
            }
        });
    }

    #[test]
    fn a_resealed_module_program_with_other_schemas_never_installs_them() {
        on_large_stack(|| {
            let honest = "##! Plugin.\n\ntype Raw = {n: Int}\ntype Other = {n: Int = 0}\n\npure bad(x: Raw) -> Raw { Raw(n: x.n - 1) }\n\n## Handlers.\nexport let handlers = [bad]\n";
            let forged = [
                ("another schema", "##! Plugin.\n\ntype Raw = {n: Int}\ntype Other = {n: Int = 0}\n\npure bad(x: Other) -> Other { Other(n: x.n - 1) }\n\n## Handlers.\nexport let handlers = [bad]\n"),
                ("another schema on one position", "##! Plugin.\n\ntype Raw = {n: Int}\ntype Other = {n: Int = 0}\n\npure bad(x: Raw) -> Other { Other(n: x.n - 1) }\n\n## Handlers.\nexport let handlers = [bad]\n"),
            ];
            for (label, forged) in forged {
                let root = tempfile::tempdir().unwrap();
                let directory = root.path().join("modules");
                let (plugin, roots) = module_fixture(&directory, honest);
                let cache = root.path().join("cache");
                let other_cache = root.path().join("other-cache");
                let cold = prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(cache.clone()));
                forget_prepared(&directory, &roots);
                std::fs::write(&plugin, forged).unwrap();
                drop(prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(other_cache.clone())));
                forget_prepared(&directory, &roots);
                std::fs::write(&plugin, honest).unwrap();
                reseal_module_program(&plugin, &cache, forged, &roots, &other_cache);
                let hits = checkless_hits();
                let warm = prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(cache.clone()));
                forget_prepared(&directory, &roots);
                assert_eq!(checkless_hits(), hits, "{label}: the resealed program's schemas were installed");
                assert_eq!(warm.checked_contracts, cold.checked_contracts, "{label}");
            }
        });
    }

    #[test]
    fn export_signatures_compare_without_order() {
        let signature = |kind, return_ty| super::super::ModuleExportSignature { kind, sig: crate::sema::types::CallableType {
            params: Vec::new(), return_ty: Box::new(return_ty), effects: crate::sema::types::CallableEffects::finite([]),
        } };
        let (first, second) = (Name::intern("first"), Name::intern("second"));
        let left = vec![(first, signature(CallableKind::Pure, crate::sema::types::Type::Int)), (second, signature(CallableKind::Proc, crate::sema::types::Type::Str))];
        let reversed = left.iter().rev().cloned().collect::<Vec<_>>();
        assert!(same_export_signatures(&left, &reversed));
        let mut changed = reversed.clone();
        *changed[0].1.sig.return_ty = crate::sema::types::Type::Int;
        assert!(!same_export_signatures(&left, &changed));
        assert!(!same_export_signatures(&left, &left[..1]));
        let repeated = vec![left[0].clone(), left[0].clone()];
        assert!(!same_export_signatures(&left, &repeated));
        assert!(!same_export_signatures(&repeated, &repeated[..1]));
    }

    const TOOLS: &str = "##! Tools.\n## Safe.\nexport proc safe(x: Int) [] -> Int { x + 1 }\n## Evil.\nexport proc evil(x: Int) [fs] -> Str { \"secret\" }\n";
    const FORMAT: &str = "##! Format.\n## Renders a value.\nexport pure render(value: Str) -> Str { \"label:\" + value }\n";
    const TOOL_HOST: &str = "type Tool = module { export proc work(x: Int) -> Int }\nlet tool = module.load(p\"PLUGIN\")?.require(Tool)?\nprint ${tool.work(1)}\n";
    const FORMAT_HOST: &str = "type Fmt = module { export pure format(value: Str) -> Str }\nlet fmt = module.load(p\"PLUGIN\")?.require(Fmt)?\nprint ${fmt.format(\"x\")}\n";

    fn module_fixture(directory: &std::path::Path, plugin_source: &str) -> (PathBuf, Arc<[PathBuf]>) {
        std::fs::create_dir_all(directory).unwrap();
        std::fs::write(directory.join("tools.xsh"), TOOLS).unwrap();
        std::fs::write(directory.join("fmt.xsh"), FORMAT).unwrap();
        let plugin = directory.join("plugin.xsh");
        std::fs::write(&plugin, plugin_source).unwrap();
        (plugin, Arc::from(vec![directory.to_path_buf()]))
    }

    fn forget_prepared(directory: &std::path::Path, roots: &Arc<[PathBuf]>) {
        forget_workspace(roots);
        // Prepared modules are keyed by canonical path; a temporary directory behind a symlink (macOS `/var`) has two spellings.
        let spellings = [directory.to_path_buf(), directory.canonicalize().unwrap_or_else(|_| directory.to_path_buf())];
        prepared_dynamic_modules().lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|key, _| {
            !spellings.iter().any(|prefix| key.as_encoded_bytes().starts_with(prefix.as_os_str().as_encoded_bytes()))
        });
    }

    fn run_host(plugin: &std::path::Path, roots: &Arc<[PathBuf]>, host: &str, cache: &std::path::Path) -> crate::runtime::eval::EvalOutput {
        let directory = plugin.parent().expect("the plugin directory");
        let script = directory.join("host.xsh");
        let text = host.replace("PLUGIN", plugin.to_str().expect("a UTF-8 fixture path"));
        std::fs::write(&script, &text).unwrap();
        let path = script.to_string_lossy().into_owned();
        let entry = crate::loader::entry_source_from_bytes(&path, text.into_bytes());
        let entry_id = entry.source_id;
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only(&path, entry, roots.to_vec());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let output = Evaluator::new_with_sources(Vec::new(), sources).with_script_operand(&path).with_module_roots(roots.to_vec())
            .with_module_cache(Some(Arc::new(crate::prepared_cache::PreparedCache::in_directory(cache.to_path_buf()))))
            .eval(&parsed.arena, entry_id);
        forget_prepared(directory, roots);
        output
    }

    #[test]
    fn a_module_another_evaluator_prepared_again_is_not_initialized_twice() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let directory = root.path().join("modules");
            let loads = root.path().join("loads");
            std::fs::write(&loads, "").unwrap();
            let source = format!("##! Plugin.\nlet loads = p{loads:?}\nlet loaded = loads.write(loads.read_text()? + \"x\")?\n\n## Value.\nexport pure value() -> Int {{ 1 }}\n");
            let (plugin, roots) = module_fixture(&directory, &source);
            let evaluator = || Evaluator::new_with_sources(Vec::new(), crate::source::SourceMap::default()).with_module_roots(roots.to_vec());
            let path = || super::PathValue::from_text(plugin.to_str().unwrap()).unwrap();
            let count = || std::fs::read(&loads).unwrap().len();
            let (mut first, mut second) = (evaluator(), evaluator());
            first.load_dynamic_module(path(), Span::at(crate::source::SourceId::new(0), 0)).unwrap();
            forget_prepared(&directory, &roots);
            second.load_dynamic_module(path(), Span::at(crate::source::SourceId::new(0), 0)).unwrap();
            assert_eq!(count(), 2, "each evaluator initializes the module once");
            first.load_dynamic_module(path(), Span::at(crate::source::SourceId::new(0), 0)).unwrap();
            assert_eq!(count(), 2, "a repeated load reran the initializer");
            forget_prepared(&directory, &roots);
        });
    }

    fn reseal_module_program(
        plugin: &std::path::Path, honest_cache: &std::path::Path, forged_source: &str, roots: &Arc<[PathBuf]>, forged_cache: &std::path::Path,
    ) {
        let image = |cache: &std::path::Path| {
            let [(name, ..)] = &stored_images(cache)[..] else { panic!("the preparation stores one module image") };
            let path = cache.join(name);
            let bytes = std::fs::read(&path).unwrap();
            (path, bytes)
        };
        let (path, honest) = image(honest_cache);
        let (_, forged) = image(forged_cache);
        let honest_digests = super::super::prepared_image::source_digests(&{
            let mut workspace = crate::loader::DynamicLoadWorkspace::default();
            workspace.load_entry(plugin.to_str().unwrap(), plugin, std::fs::read(plugin).unwrap(), roots, &crate::loader::ModuleSourceReads::default(), None).ok().unwrap().sources
        });
        let mut workspace = crate::loader::DynamicLoadWorkspace::default();
        let loaded = workspace.load_entry(plugin.to_str().unwrap(), plugin, forged_source.as_bytes().to_vec(), roots, &crate::loader::ModuleSourceReads::default(), None).ok().unwrap();
        let sources = Arc::new(loaded.sources);
        let layout = Arc::new(super::super::indexed::full::program_image::ModuleImageLayout::new(&loaded.parsed.arena, loaded.entry_id, &sources).unwrap());
        let forged_digests = super::super::prepared_image::source_digests(&sources);
        let owner = loaded.parsed.arena.symbol_owner().clone();
        let honest_range = sealed_payload(&honest);
        let forged_range = sealed_payload(&forged);
        let resealed = owner.with_current(|| {
            let program = super::super::indexed::full::program_image::decode_verified_module_image(
                &forged[forged_range], Arc::clone(&sources), &forged_digests, owner.clone(), &layout,
            ).expect("decode the forged image");
            super::super::indexed::full::program_image::encode_module_image(&program, &honest_digests, Arc::clone(&layout)).expect("encode the resealed image")
        });
        let mut sealed = honest[..honest_range.start - 8].to_vec();
        sealed.extend_from_slice(&(resealed.len() as u64).to_le_bytes());
        sealed.extend_from_slice(&resealed);
        let checksum = *blake3::hash(&resealed).as_bytes();
        sealed.extend_from_slice(&checksum);
        std::fs::write(&path, &sealed).unwrap();
    }

    #[test]
    fn a_resealed_module_program_is_required_against_the_function_its_export_runs() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let honest = "##! Plugin.\nuse tools\n\n## Work.\nexport let work = tools.safe\n";
            let forged = "##! Plugin.\nuse tools\n\n## Work.\nexport let work = tools.evil\n";
            let directory = root.path().join("modules");
            let (plugin, roots) = module_fixture(&directory, honest);
            let cache = root.path().join("cache");
            let other_cache = root.path().join("other-cache");
            let cold = run_host(&plugin, &roots, TOOL_HOST, &cache);
            assert_eq!((cold.status, cold.stdout.as_slice()), (0, b"2\n".as_slice()), "{}", String::from_utf8_lossy(&cold.stderr));
            std::fs::write(&plugin, forged).unwrap();
            drop(prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(other_cache.clone())));
            forget_prepared(&directory, &roots);
            std::fs::write(&plugin, honest).unwrap();
            reseal_module_program(&plugin, &cache, forged, &roots, &other_cache);
            let warm = run_host(&plugin, &roots, TOOL_HOST, &cache);
            let failure = format!("{:?} {:?}", warm.diagnostics, warm.traceback);
            assert!(failure.contains("does not satisfy its contract") && warm.stdout.is_empty(),
                "the resealed export passed the contract of the function it no longer runs: stdout {:?} failure {failure}", String::from_utf8_lossy(&warm.stdout));
        });
    }

    #[test]
    fn an_honest_module_exporting_imported_error_types_is_a_warm_hit() {
        on_large_stack(|| {
            let errors = "##! Errors.\n\n## Failures.\nexport error MyError = Broken | Late : Timeout\n";
            let plugins = [
                ("an imported family", "##! Plugin.\nuse errhelper\n\n## Work.\nexport pure work(x: Int) -> Result[Int, errhelper.MyError] { Ok(x) }\n"),
                ("an aliased family", "##! Plugin.\nuse errhelper as e\n\n## Work.\nexport pure work(x: Int) -> Result[Int, e.MyError] { Ok(x) }\n"),
                ("an imported facet", "##! Plugin.\nuse errhelper\n\n## Work.\nexport pure work(x: Int) -> Result[Int, errhelper.Timeout] { Ok(x) }\n"),
                ("an aliased facet", "##! Plugin.\nuse errhelper as e\n\n## Work.\nexport pure work(x: Int) -> Result[Int, e.Timeout] { Ok(x) }\n"),
            ];
            for (label, source) in plugins {
                let root = tempfile::tempdir().unwrap();
                let directory = root.path().join("modules");
                let (plugin, roots) = module_fixture(&directory, source);
                std::fs::write(directory.join("errhelper.xsh"), errors).unwrap();
                let cache_directory = root.path().join("cache");
                let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());
                drop(prepare(&plugin, &roots, &cache));
                forget_prepared(&directory, &roots);
                let stored = stored_images(&cache_directory);
                assert_eq!(stored.len(), 1, "{label}: the cold preparation stores one image");
                for load in ["first warm", "second warm"] {
                    drop(prepare(&plugin, &roots, &cache));
                    forget_prepared(&directory, &roots);
                    assert_eq!(stored_images(&cache_directory), stored, "{label}: the {load} load rewrote the image");
                }
            }
        });
    }

    #[test]
    fn a_resealed_module_function_is_a_miss_when_its_verified_signature_differs_from_the_source() {
        on_large_stack(|| {
            let honest = "##! Plugin.\n\n## Work.\nexport proc work(x: Int) [] -> Int { x + 1 }\n";
            let forged = "##! Plugin.\n\n## Work.\nexport proc work(x: Int) [fs] -> Str { \"s\" }\n";
            let root = tempfile::tempdir().unwrap();
            let directory = root.path().join("modules");
            let (plugin, roots) = module_fixture(&directory, honest);
            let cache = root.path().join("cache");
            let other_cache = root.path().join("other-cache");
            let cold = run_host(&plugin, &roots, TOOL_HOST, &cache);
            assert_eq!((cold.status, cold.stdout.as_slice()), (0, b"2\n".as_slice()), "{}", String::from_utf8_lossy(&cold.stderr));
            std::fs::write(&plugin, forged).unwrap();
            drop(prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(other_cache.clone())));
            forget_prepared(&directory, &roots);
            std::fs::write(&plugin, honest).unwrap();
            reseal_module_program(&plugin, &cache, forged, &roots, &other_cache);
            let mut profile = Some(Box::new(ProfileState::default()));
            let (prepared, receipts) = receipt::capture_module_receipts(|| {
                prepare_with_profile(&plugin, &roots, Some(&crate::prepared_cache::PreparedCache::in_directory(cache.clone())), &mut profile)
            });
            assert_eq!(receipts, [(Lookup::Rejected, Store::Stored)], "a refused image is not a checked hit");
            forget_prepared(&directory, &roots);
            let profile = profile.expect("the profile");
            let phases = |kind| profile.sites.iter().filter(|site| site.key.kind == kind).map(|site| site.calls).sum::<u64>();
            assert_eq!(phases(SiteKind::PrepareCheck), 1, "the refused hit checked the module again");
            assert_eq!(phases(SiteKind::PrepareLower), 1, "the refused hit was profiled as a completed lower phase");
            let installed = prepared.module_program.symbol_owner().with_current(|| prepared.module_program.verified_callable_type(LoweredFunctionKey::Name(Name::intern("work")), CallableKind::Proc)).expect("work is lowered");
            assert_eq!(*installed.return_ty, crate::sema::types::Type::Int, "the resealed program was installed under the source's interface");
            let warm = run_host(&plugin, &roots, TOOL_HOST, &cache);
            assert_eq!((warm.status, warm.stdout.as_slice(), warm.diagnostics.len(), warm.traceback.is_none()), (0, b"2\n".as_slice(), 0, true),
                "the resealed function ran under its source signature: stdout {:?} {:?} {:?}", String::from_utf8_lossy(&warm.stdout), warm.diagnostics, warm.traceback);
        });
    }

    #[test]
    fn an_image_without_a_generic_export_of_its_source_is_a_miss() {
        on_large_stack(|| {
            let honest = "##! Plugin.\n\n## Same value.\nexport pure same(x) { x }\n\n## Work.\nexport proc work(x: Int) [] -> Int { x + 1 }\n";
            let forged = "##! Plugin.\n\n## Work.\nexport proc work(x: Int) [] -> Int { x + 1 }\n";
            let host = "type Plugin = module { export pure same(x: Int) -> Int }\nlet p = module.load(p\"PLUGIN\")?.require(Plugin)?\nprint (p.same(2))\n";
            let root = tempfile::tempdir().unwrap();
            let directory = root.path().join("modules");
            let (plugin, roots) = module_fixture(&directory, honest);
            let (cache, other_cache) = (root.path().join("cache"), root.path().join("other-cache"));
            let warm_receipts = || {
                let prepared = crate::prepared_cache::PreparedCache::in_directory(cache.clone());
                let (_, receipts) = receipt::capture_module_receipts(|| prepare(&plugin, &roots, &prepared));
                forget_prepared(&directory, &roots);
                receipts
            };
            let cold = run_host(&plugin, &roots, host, &cache);
            assert_eq!((cold.status, cold.stdout.as_slice()), (0, b"2\n".as_slice()), "{}", String::from_utf8_lossy(&cold.stderr));
            assert_eq!(warm_receipts(), [(Lookup::HitChecked, Store::Unattempted)], "an honest image of a generic export is a hit");
            std::fs::write(&plugin, forged).unwrap();
            drop(prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(other_cache.clone())));
            forget_prepared(&directory, &roots);
            std::fs::write(&plugin, honest).unwrap();
            reseal_module_program(&plugin, &cache, forged, &roots, &other_cache);
            assert_eq!(warm_receipts(), [(Lookup::Rejected, Store::Stored)], "an image without the generic export is rebuilt");
            let warm = run_host(&plugin, &roots, host, &cache);
            assert_eq!((warm.status, warm.stdout.as_slice(), warm.traceback.is_none()), (0, b"2\n".as_slice(), true), "{:?}", warm.traceback);
        });
    }

    #[test]
    fn a_module_exports_a_schema_callable_let_under_its_checked_contract() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let directory = root.path().join("modules");
            let source = "##! Plugin.\nuse shared\n\npure step(x: shared.Raw) -> shared.Raw { shared.Raw(n: x.n + 1) }\n\n## Annotated callable export.\nexport let work: pure(x: shared.Raw) -> shared.Raw = step\n";
            let (plugin, roots) = module_fixture(&directory, source);
            std::fs::write(directory.join("shared.xsh"), "##! Shared schema.\n\n## Defaulted record schema.\nexport type Raw = {n: Int = 0}\n").unwrap();
            let host = "use shared\ntype Plugin = module {\n    export let work: pure(x: shared.Raw) -> shared.Raw\n}\nlet p = module.load(p\"PLUGIN\")?.require(Plugin)?\nprint ${p.work(shared.Raw(n: 1)).n}\n";
            let cache = root.path().join("cache");
            for run in ["cold", "warm"] {
                let output = run_host(&plugin, &roots, host, &cache);
                assert_eq!((output.status, output.stdout.as_slice(), output.diagnostics.len(), output.traceback.is_none()), (0, b"2\n".as_slice(), 0, true),
                    "{run}: {:?} {:?}", output.diagnostics, output.traceback);
            }
        });
    }

    #[test]
    fn a_warm_module_requires_an_alias_of_an_imported_alias_from_its_runtime_value() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let source = "##! Plugin.\nuse fmt\n\nlet render = fmt.render\n\n## A formatting alias.\nexport let format = render\n";
            let (plugin, roots) = module_fixture(&root.path().join("modules"), source);
            let cache = root.path().join("cache");
            let cold = run_host(&plugin, &roots, FORMAT_HOST, &cache);
            assert_eq!((cold.status, cold.stdout.as_slice()), (0, b"label:x\n".as_slice()), "{}", String::from_utf8_lossy(&cold.stderr));
            let hits = checkless_hits();
            drop(prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(cache.clone())));
            forget_prepared(&root.path().join("modules"), &roots);
            assert_eq!(checkless_hits(), hits + 1, "the warm preparation ran the checker");
            let warm = run_host(&plugin, &roots, FORMAT_HOST, &cache);
            assert_eq!((warm.stdout.as_slice(), warm.diagnostics.len(), warm.traceback.is_none()), (b"label:x\n".as_slice(), 0, true), "{:?}", warm.traceback);
        });
    }

    const LINK_HELPER: &str = "##! Linked helper.\n\n## Twice.\nexport pure twice(x: Int) -> Int { x * 2 }\n";
    const LINK_STATEFUL_HELPER: &str = "##! Stateful helper.\n\nlet base = 2\n\n## Twice.\nexport pure twice(x: Int) -> Int { x * base }\n";
    const LINK_PLUGIN: &str = "##! Plugin.\nuse lhelper\n\n## Value.\nexport pure value(x: Int) -> Int { lhelper.twice(x) + 1 }\n";
    const LINK_HOST: &str = "type Plugin = module {\n  export pure value(x: Int) -> Int\n}\nlet p = module.load(p\"PLUGIN\")?.require(Plugin)?\nprint (p.value(5))\n";

    fn link_fixture(directory: &std::path::Path, helper: &str) -> (PathBuf, PathBuf, Arc<[PathBuf]>) {
        std::fs::create_dir_all(directory).unwrap();
        std::fs::write(directory.join("lhelper.xsh"), helper).unwrap();
        let (first, second) = (directory.join("plugin.xsh"), directory.join("other.xsh"));
        std::fs::write(&first, LINK_PLUGIN).unwrap();
        std::fs::write(&second, LINK_PLUGIN).unwrap();
        (first, second, Arc::from(vec![directory.to_path_buf()]))
    }

    fn units_verified() -> usize {
        units::UNITS_VERIFIED.with(std::cell::Cell::get)
    }

    fn stored_units(cache: &std::path::Path) -> Vec<PathBuf> {
        let mut units = std::fs::read_dir(cache).expect("read the module cache").map(|entry| entry.expect("read a cache entry").path())
            .filter(|path| path.as_os_str().as_bytes().ends_with(b".unit.xshprep")).collect::<Vec<_>>();
        units.sort();
        units
    }

    #[test]
    fn a_stateless_import_is_verified_once_and_linked_by_every_importer() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let (first, second, roots) = link_fixture(&root.path().join("modules"), LINK_HELPER);
            let cache = crate::prepared_cache::PreparedCache::in_directory(root.path().join("cache"));
            let before = units_verified();
            let cold = prepare(&first, &roots, &cache);
            assert!(cold.module_program.has_links(), "the importer calls its stateless import through a link");
            assert_eq!(units_verified(), before + 1, "the import was verified once");
            let shared = prepare(&second, &roots, &cache);
            assert!(shared.module_program.has_links());
            assert_eq!(units_verified(), before + 1, "a second importer verified the shared import again");
            assert_eq!(stored_units(&root.path().join("cache")).len(), 1, "one unit image is stored");
            forget_workspace(&roots);
            let hits = checkless_hits();
            let warm = prepare(&first, &roots, &cache);
            forget_workspace(&roots);
            assert_eq!(checkless_hits(), hits + 1, "the warm importer image was not installed");
            assert_eq!(units_verified(), before + 2, "a new workspace verifies the stored unit once");
            assert!(warm.module_program.has_links());
            assert_same_interface("warm", &warm, &cold);
            let output = run_host(&first, &roots, LINK_HOST, &root.path().join("cache"));
            assert_eq!((output.status, output.stdout.as_slice()), (0, b"11\n".as_slice()), "{:?} {:?}", output.diagnostics, output.traceback);
        });
    }

    /// Lowers the roots `names` of one workspace as `xsht check` does. Gives,
    /// for each, the units it verified, its diagnostics, and those of a build
    /// that copies every import.
    fn check_roots(directory: &std::path::Path, names: &[&str]) -> Vec<(usize, Vec<crate::diagnostic::Diagnostic>, Vec<crate::diagnostic::Diagnostic>)> {
        use crate::sema::check::{CheckOptions, CheckSession, Checker};
        let inputs = names.iter().map(|name| {
            let path = directory.join(name);
            crate::loader::ArenaEntryInput {
                file: path.to_string_lossy().into_owned(), bytes: std::fs::read(&path).unwrap(), path: Some(path), module_roots: vec![directory.to_path_buf()],
            }
        }).collect();
        let loaded = crate::loader::parse_load_entries_shared_arena_only(inputs);
        let session = CheckSession::new(Arc::clone(&loaded.program), Arc::clone(&loaded.sources));
        let units = SharedUnits::new(&loaded.program);
        loaded.entries.iter().map(|entry| {
            assert!(entry.diagnostics.is_empty(), "{:?}", entry.diagnostics);
            let view = session.view_for_root(entry.statements, entry.source_id);
            let checked = session.check_view(&view, CheckOptions::for_check_cli());
            assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
            let declarations = Checker::compact_declarations(view.program(), checked.clone());
            let copied = view.program().symbol_owner().with_current(|| {
                Evaluator::new_with_shared_sources_and_command(Vec::new(), Arc::clone(&loaded.sources), "root".to_owned())
                    .prepare_checked_compact_indexed_only_with_view(&view, entry.source_id, true, declarations, None)
                    .err().into_iter().collect()
            });
            let verified = units_verified();
            let diagnostics = Evaluator::compact_lowerability_diagnostics_with_view(
                &view, entry.source_id, Arc::clone(&loaded.sources), checked, Some(&units), Vec::new(), "root".to_owned(),
            );
            (units_verified() - verified, diagnostics, copied)
        }).collect()
    }

    #[test]
    fn a_check_verifies_a_shared_import_once_and_reports_what_copying_it_does() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let base = "##! Base.

## Base.
export pure base(x: Int) -> Int { x + 1 }

## Unused by the roots.
export pure idle(x: Int) -> Int { x }
";
            let first = "use middle

print (middle.value(1))
";
            let second = "use middle
use base

print (middle.value(base.base(1)))
";
            for (label, base, middle, units, defects) in [
                ("stateless", base.to_owned(), "", [2, 0], 0),
                ("an importer with module state", base.to_owned(), "let state = 1
", [1, 0], 0),
                ("a defect no root reaches", base.replace("-> Int { x }", "-> Int { let seen = reveal_type(x)
  x }"), "", [1, 0], 1),
            ] {
                let directory = root.path().join(label);
                std::fs::create_dir_all(&directory).unwrap();
                std::fs::write(directory.join("base.xsh"), base).unwrap();
                std::fs::write(directory.join("middle.xsh"), format!("##! Middle.
use base

{middle}
## Value.
export pure value(x: Int) -> Int {{ base.base(x) }}
")).unwrap();
                std::fs::write(directory.join("first.xsh"), first).unwrap();
                std::fs::write(directory.join("second.xsh"), second).unwrap();
                for ((verified, shared, copied), units) in check_roots(&directory, &["first.xsh", "second.xsh"]).into_iter().zip(units) {
                    assert_eq!(copied.len(), defects, "{label}: {copied:?}");
                    assert_eq!(shared, copied, "{label}: sharing units changed the diagnostics");
                    assert_eq!(verified, units, "{label}: the units verified");
                }
            }
        });
    }

    #[test]
    fn a_unit_reads_no_module_below_its_linked_imports() {
        on_large_stack(|| {
            const LENGTH: usize = 24;
            let root = tempfile::tempdir().unwrap();
            let directory = root.path().join("modules");
            std::fs::create_dir_all(&directory).unwrap();
            for link in 0..LENGTH {
                let (import, body) = if link + 1 == LENGTH { (String::new(), "x".to_owned()) } else { (format!("use chain{}\n", link + 1), format!("chain{}.step(x) + 1", link + 1)) };
                std::fs::write(directory.join(format!("chain{link}.xsh")), format!("##! Link.\n{import}\n## Step.\nexport pure step(x: Int) -> Int {{ {body} }}\n")).unwrap();
            }
            let plugin = directory.join("plugin.xsh");
            std::fs::write(&plugin, "##! Plugin.\nuse chain0\n\n## Value.\nexport pure value(x: Int) -> Int { chain0.step(x) }\n").unwrap();
            let roots: Arc<[PathBuf]> = Arc::from(vec![directory.clone()]);
            let cache = root.path().join("cache");
            let (verified, visited) = (units_verified(), units::MODULES_VISITED.with(std::cell::Cell::get));
            for (load, units) in [("cold", LENGTH), ("warm", 2 * LENGTH)] {
                let prepared = prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(cache.clone()));
                forget_workspace(&roots);
                assert!(prepared.module_program.has_links());
                assert_eq!(units_verified() - verified, units, "{load}: one unit for each link of the chain");
                assert_eq!(stored_units(&cache).len(), LENGTH, "{load}: every unit is stored");
            }
            let visited = units::MODULES_VISITED.with(std::cell::Cell::get) - visited;
            assert!(visited <= 2 * LENGTH, "{LENGTH} units visited {visited} modules");
            let output = run_host(&plugin, &roots, LINK_HOST, &cache);
            assert_eq!((output.status, output.stdout.as_slice()), (0, format!("{}\n", 5 + LENGTH - 1).as_bytes()), "{:?} {:?}", output.diagnostics, output.traceback);
        });
    }

    #[test]
    fn a_unit_links_an_import_whose_contract_names_a_schema_declared_below_it() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let directory = root.path().join("modules");
            std::fs::create_dir_all(&directory).unwrap();
            for (name, text) in [
                ("deep", "##! Deep.\n\n## Options.\nexport type Opts = {name: Str, jobs: Int = 4}\n"),
                ("middle", "##! Middle.\nuse deep\n\n## Make.\nexport pure make(name: Str) -> deep.Opts { deep.Opts(name:) }\n\n## Jobs.\nexport pure jobs(opts: deep.Opts) -> Int { opts.jobs }\n"),
                ("top", "##! Top.\nuse middle\n\n## Jobs.\nexport pure jobs(x: Int) -> Int { middle.jobs(middle.make(\"a\")) + x }\n"),
                ("plugin", "##! Plugin.\nuse top\n\n## Value.\nexport pure value(x: Int) -> Int { top.jobs(x) }\n"),
            ] {
                std::fs::write(directory.join(format!("{name}.xsh")), text).unwrap();
            }
            let (plugin, roots) = (directory.join("plugin.xsh"), Arc::from(vec![directory.clone()]));
            let cache = root.path().join("cache");
            let verified = units_verified();
            for (load, units) in [("cold", 2), ("warm", 4)] {
                assert!(prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(cache.clone())).module_program.has_links());
                forget_workspace(&roots);
                assert_eq!(units_verified() - verified, units, "{load}: `top` and `middle` are units");
                assert_eq!(stored_units(&cache).len(), 2, "{load}: both units are stored");
            }
            let output = run_host(&plugin, &roots, LINK_HOST, &cache);
            assert_eq!((output.status, output.stdout.as_slice()), (0, b"9\n".as_slice()), "{:?} {:?}", output.diagnostics, output.traceback);
            std::fs::write(directory.join("deep.xsh"), "##! Deep.\n\n## Options.\nexport type Opts = {name: Str, jobs: Int = 6}\n").unwrap();
            let output = run_host(&plugin, &roots, LINK_HOST, &cache);
            assert_eq!((output.status, output.stdout.as_slice()), (0, b"11\n".as_slice()), "an edit below the linked import is read: {:?} {:?}", output.diagnostics, output.traceback);
        });
    }

    #[test]
    fn an_import_with_module_state_is_never_linked() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let (first, _, roots) = link_fixture(&root.path().join("modules"), LINK_STATEFUL_HELPER);
            let cache = crate::prepared_cache::PreparedCache::in_directory(root.path().join("cache"));
            let prepared = prepare(&first, &roots, &cache);
            forget_workspace(&roots);
            assert!(!prepared.module_program.has_links(), "a load linked an import whose initialization it owns");
            assert!(stored_units(&root.path().join("cache")).is_empty());
        });
    }

    #[test]
    fn forged_link_contracts_are_never_installed() {
        on_large_stack(|| {
            let forgeries: [(&str, bool, fn(&mut super::super::indexed::full::FullProgram)); 5] = [
                ("a dropped link table", false, |program| program.forge_dropped_links()),
                ("a renamed parameter", true, |program| program.forge_link_contracts(|_, sig| sig.params[0].name = Name::intern("renamed"))),
                ("another return type", false, |program| program.forge_link_contracts(|_, sig| *sig.return_ty = crate::sema::types::Type::Str)),
                ("a proc contract", false, |program| program.forge_link_contracts(|kind, _| *kind = CallableKind::Proc)),
                ("a defaulted parameter", true, |program| program.forge_link_contracts(|_, sig| sig.params[0].defaulted = true)),
            ];
            for (label, verifies, forge) in forgeries {
                let root = tempfile::tempdir().unwrap();
                let (plugin, _, roots) = link_fixture(&root.path().join("modules"), LINK_HELPER);
                let cache_directory = root.path().join("cache");
                let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());
                let cold = prepare(&plugin, &roots, &cache);
                forget_workspace(&roots);
                forge_module_image(&plugin, LINK_PLUGIN, &roots, &cache_directory, forge);
                let (hits, refused) = (checkless_hits(), links_refused());
                let warm = prepare(&plugin, &roots, &cache);
                let inlined = prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(root.path().join("inlined")));
                forget_workspace(&roots);
                assert_eq!(checkless_hits(), hits, "{label}: the forged link table was installed");
                assert_eq!(links_refused(), refused + usize::from(verifies), "{label}: the forged image did not reach link installation as expected");
                assert_eq!(warm.module_program.has_links(), !verifies, "{label}: the rebuilt importer links where the process refused the unit, or does not link where it did not");
                assert_same_interface(label, &warm, if verifies { &inlined } else { &cold });
                let relinked = prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(root.path().join("relinked")));
                forget_workspace(&roots);
                assert_eq!(relinked.module_program.link_requirements().unwrap(), cold.module_program.link_requirements().unwrap(), "{label}: a new workspace does not link again");
            }
        });
    }

    const LINK_SCHEMA_HELPER: &str = "##! Schema helper.\n\n## Options.\nexport type Opts = {name: Str, jobs: Int = 4}\n\n## Options without a default.\nexport type Bare = {name: Str, jobs: Int}\n\n## Options only the constructor builds.\nexport nominal type Strict = {name: Str, jobs: Int}\n\n## Names with one at least.\nexport type Names = NonEmpty[Str]\n\n## Jobs.\nexport pure jobs(opts: Opts) -> Int { opts.jobs }\n\n## Options for a name.\nexport pure options(name: Str) -> Opts { Opts(name:) }\n\n## First name.\nexport pure first(names: Names) -> Str { names.first() }\n";
    const LINK_SCHEMA_OTHER: &str = "##! Other helper.\n\n## Options.\nexport type Opts = {name: Str, jobs: Int = 4}\n";
    const LINK_SCHEMA_PLUGIN: &str = "##! Plugin.\nuse lschema\nuse lother\n\n## Value.\nexport pure value(x: Int) -> Int {\n  let bare = lschema.Bare(name: \"b\", jobs: 1)\n  let strict = lschema.Strict(name: \"s\", jobs: 2)\n  let other = lother.Opts(name: \"o\")\n  lschema.jobs(lschema.options(\"a\")) + bare.jobs + strict.jobs + other.jobs + (if lschema.first([\"b\", \"c\"]) == \"b\" { 1 } else { 0 }) + x\n}\n";

    fn schema_link_fixture(directory: &std::path::Path) -> (PathBuf, Arc<[PathBuf]>) {
        std::fs::create_dir_all(directory).unwrap();
        std::fs::write(directory.join("lschema.xsh"), LINK_SCHEMA_HELPER).unwrap();
        std::fs::write(directory.join("lother.xsh"), LINK_SCHEMA_OTHER).unwrap();
        let plugin = directory.join("plugin.xsh");
        std::fs::write(&plugin, LINK_SCHEMA_PLUGIN).unwrap();
        (plugin, Arc::from(vec![directory.to_path_buf()]))
    }

    fn links_refused() -> usize {
        units::LINKS_REFUSED.with(std::cell::Cell::get)
    }

    thread_local! {
        static FORGED_SCHEMAS: std::cell::RefCell<FxHashMap<&'static str, crate::syntax::arena::TypeDefId>> = std::cell::RefCell::default();
    }

    /// The schema declarations of a fixture's modules, by `module.Name`, as a
    /// fresh load of `plugin` numbers them.
    fn declared_schemas(plugin: &std::path::Path, roots: &Arc<[PathBuf]>) -> FxHashMap<String, crate::syntax::arena::TypeDefId> {
        use crate::syntax::arena::ArenaStmtKind;
        let mut workspace = crate::loader::DynamicLoadWorkspace::default();
        let loaded = workspace.load_entry(plugin.to_str().unwrap(), plugin, std::fs::read(plugin).unwrap(), roots, &crate::loader::ModuleSourceReads::default(), None).ok().unwrap();
        let arena = &loaded.parsed.arena;
        let mut schemas = FxHashMap::default();
        for module in &arena.modules {
            for statement in arena.arena.stmt_ids(module.statements) {
                let mut statement = arena.arena.core_stmt_id(statement);
                if let ArenaStmtKind::Export(inner) = arena.arena.stmt_kind(statement) { statement = arena.arena.core_stmt_id(inner); }
                if let ArenaStmtKind::TypeDef(definition) = arena.arena.stmt_kind(statement) {
                    let stem = std::path::Path::new(module.key.as_str()).file_stem().unwrap().to_string_lossy().into_owned();
                    schemas.insert(format!("{stem}.{}", arena.arena.type_def(definition).name.as_str()), definition);
                }
            }
        }
        schemas
    }

    fn forged_schema(name: &'static str) -> crate::syntax::arena::TypeDefId {
        FORGED_SCHEMAS.with(|schemas| schemas.borrow().get(name).copied()).unwrap_or_else(|| panic!("the fixture declares {name}"))
    }

    fn retarget(schema: &mut Option<crate::sema::constants::SchemaExpectation>, definition: crate::syntax::arena::TypeDefId) {
        let schema = schema.as_mut().expect("the link assumes a schema");
        let [instance] = &mut schema.instances[..] else { panic!("one schema instance") };
        instance.definition = definition;
    }

    #[test]
    fn a_schema_carrying_import_is_linked_cold_and_warm() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let (plugin, roots) = schema_link_fixture(&root.path().join("modules"));
            let cache_directory = root.path().join("cache");
            let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());
            let cold = prepare(&plugin, &roots, &cache);
            forget_workspace(&roots);
            let requirements = cold.module_program.link_requirements().unwrap();
            let schemas = |member: &str| requirements.iter().find(|requirement| requirement.function.member.as_str().as_str() == member)
                .map(|requirement| (requirement.contract.parameters.iter().map(Option::is_some).collect::<Vec<_>>(), requirement.contract.result.is_some()));
            assert_eq!(schemas("jobs"), Some((vec![true], false)), "{requirements:?}");
            assert_eq!(schemas("options"), Some((vec![false], true)), "{requirements:?}");
            assert_eq!(schemas("first"), Some((vec![true], false)), "{requirements:?}");
            let hits = checkless_hits();
            let warm = prepare(&plugin, &roots, &cache);
            forget_workspace(&roots);
            assert_eq!(checkless_hits(), hits + 1, "the warm importer image was not installed");
            assert_eq!(warm.module_program.link_requirements().unwrap(), requirements);
            assert_same_interface("warm", &warm, &cold);
            let output = run_host(&plugin, &roots, LINK_HOST, &cache_directory);
            assert_eq!((output.status, output.stdout.as_slice()), (0, b"17\n".as_slice()), "{:?} {:?}", output.diagnostics, output.traceback);
        });
    }

    #[test]
    fn forged_link_schemas_are_never_installed() {
        on_large_stack(|| {
            let forgeries: [(&str, fn(&mut super::super::indexed::full::FullProgram)); 5] = [
                ("a narrower parameter schema", |program| {
                    let strict = forged_schema("lschema.Strict");
                    program.forge_link_schemas(|function, parameters, _| if function.member.as_str().as_str() == "jobs" { retarget(&mut parameters[0], strict) });
                }),
                ("a wider return schema", |program| {
                    program.forge_link_schemas(|function, _, result| if function.member.as_str().as_str() == "options" { *result = None });
                }),
                ("a dropped default", |program| {
                    let bare = forged_schema("lschema.Bare");
                    program.forge_link_schemas(|function, parameters, _| if function.member.as_str().as_str() == "jobs" { retarget(&mut parameters[0], bare) });
                }),
                ("a removed refinement", |program| {
                    program.forge_link_schemas(|function, parameters, _| if function.member.as_str().as_str() == "first" { parameters[0] = None });
                }),
                ("a same-named schema from another module", |program| {
                    let other = forged_schema("lother.Opts");
                    program.forge_link_schemas(|function, parameters, _| if function.member.as_str().as_str() == "jobs" { retarget(&mut parameters[0], other) });
                }),
            ];
            for (label, forge) in forgeries {
                let root = tempfile::tempdir().unwrap();
                let (plugin, roots) = schema_link_fixture(&root.path().join("modules"));
                let cache_directory = root.path().join("cache");
                let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());
                let cold = prepare(&plugin, &roots, &cache);
                forget_workspace(&roots);
                let declared = declared_schemas(&plugin, &roots);
                FORGED_SCHEMAS.with(|schemas| *schemas.borrow_mut() = ["lschema.Strict", "lschema.Bare", "lschema.Opts", "lother.Opts"].into_iter()
                    .map(|name| (name, *declared.get(name).unwrap_or_else(|| panic!("{name} in {declared:?}")))).collect());
                forge_module_image(&plugin, LINK_SCHEMA_PLUGIN, &roots, &cache_directory, forge);
                let (hits, refused) = (checkless_hits(), links_refused());
                let warm = prepare(&plugin, &roots, &cache);
                let inlined = prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(root.path().join("inlined")));
                forget_workspace(&roots);
                assert_eq!(checkless_hits(), hits, "{label}: the forged link table was installed");
                assert_eq!(links_refused(), refused + 1, "{label}: the forged image did not reach link installation");
                assert!(!warm.module_program.has_links() && !inlined.module_program.has_links(), "{label}: an importer linked the unit the process refused");
                assert_same_interface(label, &warm, &inlined);
                let relinked = prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(root.path().join("relinked")));
                forget_workspace(&roots);
                assert_eq!(relinked.module_program.link_requirements().unwrap(), cold.module_program.link_requirements().unwrap(), "{label}: a new workspace does not link again");
            }
        });
    }

    #[test]
    fn a_damaged_unit_image_is_rebuilt() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let (plugin, _, roots) = link_fixture(&root.path().join("modules"), LINK_HELPER);
            let cache_directory = root.path().join("cache");
            let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());
            let cold = prepare(&plugin, &roots, &cache);
            forget_workspace(&roots);
            let [unit] = &stored_units(&cache_directory)[..] else { panic!("one unit image") };
            let original = std::fs::read(unit).unwrap();
            let mut damaged = original.clone();
            let middle = damaged.len() / 2;
            damaged[middle] ^= 0x40;
            std::fs::write(unit, &damaged).unwrap();
            let before = units_verified();
            let warm = prepare(&plugin, &roots, &cache);
            forget_workspace(&roots);
            assert_eq!(units_verified(), before + 1, "the unit was not rebuilt once");
            assert!(warm.module_program.has_links());
            assert_same_interface("rebuilt", &warm, &cold);
            assert_eq!(std::fs::read(unit).unwrap(), original, "the damaged unit image was not replaced");
        });
    }

    const PROOF_HELPER: &str = "##! Counting helper.\n\n## Sums below a bound.\nexport pure below(n: Int) -> Int {\n  var total = 0\n  var i = 0\n  while i < n {\n    if i > 1 { total += i }\n    i += 1\n  }\n  total\n}\n";
    const PROOF_PLUGIN: &str = "##! Plugin.\nuse counting\n\n## Value.\nexport pure value(x: Int) -> Int {\n  var count = 0\n  while count < x { count += 1 }\n  counting.below(count) + count\n}\n";

    /// The files of a cache directory with one of the `tags`, and their inodes.
    fn tagged_files(cache: &std::path::Path, tags: [&str; 2]) -> BTreeMap<PathBuf, (u64, Vec<u8>)> {
        std::fs::read_dir(cache).expect("read the module cache").map(|entry| entry.expect("read a cache entry").path())
            .filter(|path| tags.iter().any(|tag| path.to_str().unwrap().ends_with(&format!(".{tag}.xshprep"))))
            .map(|path| { let file = (path.metadata().unwrap().ino(), std::fs::read(&path).unwrap()); (path, file) }).collect()
    }

    fn with_proof(sealed_proof: &[u8], edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let payload = sealed_payload(sealed_proof);
        let mut proof = sealed_proof[payload.clone()].to_vec();
        edit(&mut proof);
        let mut sealed = sealed_proof[..payload.start - 8].to_vec();
        sealed.extend_from_slice(&(proof.len() as u64).to_le_bytes());
        sealed.extend_from_slice(&proof);
        let checksum = *blake3::hash(&proof).as_bytes();
        sealed.extend_from_slice(&checksum);
        sealed
    }

    #[test]
    fn module_and_unit_hits_trust_the_proof_the_first_hit_derived() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let modules = root.path().join("modules");
            std::fs::create_dir(&modules).unwrap();
            std::fs::write(modules.join("counting.xsh"), PROOF_HELPER).unwrap();
            let plugin = modules.join("plugin.xsh");
            std::fs::write(&plugin, PROOF_PLUGIN).unwrap();
            let roots: Arc<[PathBuf]> = Arc::from(vec![modules.clone()]);
            let directory = root.path().join("cache");
            let cache = Arc::new(crate::prepared_cache::PreparedCache::proving_in_directory(directory.clone()));
            let run = |label: &str| {
                let text = LINK_HOST.replace("PLUGIN", plugin.to_str().unwrap());
                let entry = crate::loader::entry_source_from_bytes("host.xsh", text.into_bytes());
                let entry_id = entry.source_id;
                let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("host.xsh", entry, roots.to_vec());
                let output = Evaluator::new_with_sources(Vec::new(), sources).with_module_roots(roots.to_vec())
                    .with_module_cache(Some(Arc::clone(&cache))).eval(&parsed.arena, entry_id);
                forget_prepared(&modules, &roots);
                assert_eq!((output.status, output.stdout.as_slice()), (0, b"14\n".as_slice()), "{label}: {}", String::from_utf8_lossy(&output.stderr));
            };
            let images = || tagged_files(&directory, ["module", "unit"]);
            let proofs = || tagged_files(&directory, ["proof-module", "proof-unit"]);
            let contents = |files: BTreeMap<PathBuf, (u64, Vec<u8>)>| files.into_iter().map(|(path, (_, bytes))| (path, bytes)).collect::<BTreeMap<_, _>>();
            run("cold");
            let stored = images();
            assert_eq!((stored.len(), proofs().len()), (2, 0), "a cold run stores a module and a unit image without a proof");
            run("first hit");
            assert!(images() == stored, "the first hit rewrote a stored image");
            let written = proofs();
            assert_eq!(written.len(), 2, "the first hit stores both proofs");
            run("trusted hit");
            assert!(images() == stored && proofs() == written, "a trusted hit rewrote a stored file");

            let promoted = contents(written);
            let [first, second] = promoted.values().collect::<Vec<_>>()[..] else { unreachable!("two stored proofs") };
            let proof_of = |sealed: &[u8]| {
                let mut found = Vec::new();
                with_proof(sealed, |proof| found = proof.clone());
                found
            };
            let swapped = [(second, proof_of(second)), (first, proof_of(first))];
            for ((path, honest), (other, foreign)) in promoted.iter().zip(swapped) {
                let damaged: [(&str, Vec<u8>); 8] = [
                    ("the proof file of another image", other.clone()),
                    ("a torn proof file", honest[..honest.len() / 2].to_vec()),
                    ("the proof of another image", with_proof(honest, |proof| *proof = foreign)),
                    ("a truncated proof", with_proof(honest, |proof| { proof.pop(); })),
                    ("an extended proof", with_proof(honest, |proof| proof.push(0))),
                    ("an empty proof", with_proof(honest, Vec::clear)),
                    ("a proof of a changed image", with_proof(honest, |proof| proof[8 + 4 + 4 + 32] ^= 1)),
                    ("another proof magic", with_proof(honest, |proof| proof[0] ^= 1)),
                ];
                for (label, bytes) in damaged {
                    std::fs::write(path, &bytes).unwrap();
                    run(label);
                    assert!(contents(proofs()) == promoted, "{label}: the hit did not store the proof it derived");
                }
                std::fs::remove_file(path).unwrap();
                run("a missing proof");
                assert!(contents(proofs()) == promoted, "the hit did not store the missing proof again");
                let foreign_executable = with_proof(honest, |proof| proof[8 + 4 + 4] ^= 1);
                std::fs::write(path, &foreign_executable).unwrap();
                run("a proof of another executable");
                assert!(std::fs::read(path).unwrap() == foreign_executable, "the hit replaced another executable's proof");
                std::fs::write(path, honest).unwrap();
            }
            for (path, honest) in contents(stored).iter().chain(&promoted) {
                for at in (0..honest.len()).step_by(honest.len() / 24) {
                    let mut flipped = honest.clone();
                    flipped[at] ^= 0x10;
                    std::fs::write(path, &flipped).unwrap();
                    run("a flipped bit");
                    assert!(std::fs::read(path).unwrap() == *honest, "a damaged file at byte {at} was kept");
                }
            }
        });
    }

    #[test]
    fn a_trusted_module_offers_the_interface_a_fresh_one_does() {
        on_large_stack(|| {
            for source in [GROUND_PLUGIN, IDENT_PLUGIN, SCHEMA_PLUGIN, SCHEMA_EXPORT_PLUGIN] {
                let (root, plugin, roots, _) = interface_fixture_with(source);
                let cache = crate::prepared_cache::PreparedCache::proving_in_directory(root.path().join("proven"));
                let cold = prepare(&plugin, &roots, &cache);
                for label in ["first hit", "trusted hit"] {
                    forget_workspace(&roots);
                    let hits = checkless_hits();
                    let warm = prepare(&plugin, &roots, &cache);
                    assert_eq!(checkless_hits(), hits + 1, "{label}: {source}");
                    assert_same_interface(label, &warm, &cold);
                }
                forget_workspace(&roots);
            }
        });
    }

    const MEMO_HELPER: &str = "##! Memo.\nuse utils\n\nproc slow(x: Int) -> Int {\n  print \"computing ${x}\"\n  x * 2\n}\n\n## Memo.\nexport proc memo(x: Int) -> Result[Int, Error] {\n  utils.cache(slow, [x]).require(Int)\n}\n";
    const MEMO_WRAPPER: &str = "##! Wrapper.\nuse memo\n\n## Memo.\nexport proc memo(x: Int) -> Result[Int, Error] { memo.memo(x) }\n";

    #[test]
    fn importers_of_a_memoizing_closure_keep_their_own_memo() {
        on_large_stack(|| {
            for (label, import) in [("a memoizing import", "memo"), ("an import of a memoizing module", "wrap")] {
                let root = tempfile::tempdir().unwrap();
                let directory = root.path().join("modules");
                std::fs::create_dir_all(&directory).unwrap();
                std::fs::write(directory.join("memo.xsh"), MEMO_HELPER).unwrap();
                std::fs::write(directory.join("wrap.xsh"), MEMO_WRAPPER).unwrap();
                let importer = format!("##! Importer.\nuse {import}\n\n## Value.\nexport proc value(x: Int) -> Int {{ ({import}.memo(x) ?? 0) + 1 }}\n");
                let (first, second) = (directory.join("a.xsh"), directory.join("b.xsh"));
                std::fs::write(&first, &importer).unwrap();
                std::fs::write(&second, &importer).unwrap();
                let roots: Arc<[PathBuf]> = Arc::from(vec![directory.clone()]);
                let host = format!("type Plugin = module {{ export proc value(x: Int) -> Int }}\nlet a = module.load(p\"PLUGIN\")?.require(Plugin)?\nlet b = module.load(p\"{}\")?.require(Plugin)?\nprint (a.value(5))\nprint (b.value(5))\n", second.display());
                let cache = root.path().join("cache");
                for run in ["cold", "warm"] {
                    let output = run_host(&first, &roots, &host, &cache);
                    assert_eq!((output.status, String::from_utf8_lossy(&output.stdout).into_owned()), (0, "computing 5\n11\ncomputing 5\n11\n".to_owned()),
                        "{label}, {run}: {:?} {:?}", output.diagnostics, output.traceback);
                }
                assert!(stored_units(&cache).is_empty(), "{label}: a closure that calls utils.cache became a unit");
            }
        });
    }

    const PORT_LIB: &str = "##! Lib.\n\n## Port.\nexport type Port = Int range 1..=65535\n\n## Make.\nexport pure mk() -> Port { 12345 }\n";
    const PORT_PLUGIN: &str = "##! P.\nuse lib\n\npure show(p: lib.Port) -> Str { f\"port {p}\" }\n\n## Value.\nexport pure value() -> Str { show(lib.mk()) }\n";
    const PORT_HOST: &str = "type Plugin = module { export pure value() -> Str }\nlet a = module.load(p\"PLUGIN\")?.require(Plugin)?\nprint (a.value())\n";

    fn unit_key(path: &std::path::Path) -> [u8; 32] {
        let name = path.file_name().unwrap().to_str().unwrap();
        let hex = name.split('.').next().unwrap();
        std::array::from_fn(|index| u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).unwrap())
    }

    fn replace_all(bytes: &mut [u8], from: &[u8; 32], to: &[u8; 32]) -> usize {
        let mut replaced = 0;
        let mut index = 0;
        while index + 32 <= bytes.len() {
            if &bytes[index..index + 32] == from {
                bytes[index..index + 32].copy_from_slice(to);
                replaced += 1;
                index += 32;
            } else {
                index += 1;
            }
        }
        replaced
    }

    #[test]
    fn a_resealed_unit_with_other_declarations_is_rebuilt_from_source() {
        on_large_stack(|| {
            let forgeries = [
                ("another bound and body", "##! Lib.\n\n## Port.\nexport type Port = Int range 1..=99999\n\n## Make.\nexport pure mk() -> Port { 77777 }\n"),
                ("another bound", "##! Lib.\n\n## Port.\nexport type Port = Int range 1..=99999\n\n## Make.\nexport pure mk() -> Port { 12345 }\n"),
            ];
            for (label, forged) in forgeries {
                let root = tempfile::tempdir().unwrap();
                let directory = root.path().join("modules");
                std::fs::create_dir_all(&directory).unwrap();
                let (library, plugin) = (directory.join("lib.xsh"), directory.join("p.xsh"));
                std::fs::write(&library, PORT_LIB).unwrap();
                std::fs::write(&plugin, PORT_PLUGIN).unwrap();
                let roots: Arc<[PathBuf]> = Arc::from(vec![directory.clone()]);
                let (cache, other_cache) = (root.path().join("cache"), root.path().join("other-cache"));
                let cold = run_host(&plugin, &roots, PORT_HOST, &cache);
                assert_eq!((cold.status, cold.stdout.as_slice()), (0, b"port 12345\n".as_slice()), "{label}: {:?} {:?}", cold.diagnostics, cold.traceback);
                let [honest] = &stored_units(&cache)[..] else { panic!("{label}: one unit image") };
                let original = std::fs::read(honest).unwrap();
                std::fs::write(&library, forged).unwrap();
                drop(run_host(&plugin, &roots, PORT_HOST, &other_cache));
                let [other] = &stored_units(&other_cache)[..] else { panic!("{label}: one forged unit image") };
                std::fs::write(&library, PORT_LIB).unwrap();
                let raw = std::fs::read(other).unwrap();
                let payload = sealed_payload(&raw);
                let (body, seal) = raw.split_at(raw.len() - 32);
                assert_eq!(blake3::hash(&raw[payload.clone()]).as_bytes().as_slice(), seal, "{label}: the unit image ends with its checksum");
                let mut body = body.to_vec();
                assert!(replace_all(&mut body, blake3::hash(forged.as_bytes()).as_bytes(), blake3::hash(PORT_LIB.as_bytes()).as_bytes()) > 0, "{label}: the image names its source digest");
                assert_eq!(replace_all(&mut body, &unit_key(other), &unit_key(honest)), 1, "{label}: the image names its key once");
                let checksum = *blake3::hash(&body[payload]).as_bytes();
                body.extend_from_slice(&checksum);
                std::fs::write(honest, &body).unwrap();
                let warm = run_host(&plugin, &roots, PORT_HOST, &cache);
                assert_eq!((warm.status, warm.stdout.as_slice(), warm.diagnostics.len(), warm.traceback.is_none()), (0, b"port 12345\n".as_slice(), 0, true),
                    "{label}: the resealed unit ran: stdout {:?} {:?} {:?}", String::from_utf8_lossy(&warm.stdout), warm.diagnostics, warm.traceback);
                assert_eq!(&std::fs::read(honest).unwrap(), &original, "{label}: the resealed unit image was not replaced by the one its source builds");
            }
        });
    }

    #[test]
    fn a_unit_whose_contract_differs_from_the_checker_is_not_linked_again() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let directory = root.path().join("modules");
            let (plugin, roots) = schema_link_fixture(&directory);
            let (second, third) = (directory.join("second.xsh"), directory.join("third.xsh"));
            std::fs::write(&second, LINK_SCHEMA_PLUGIN).unwrap();
            std::fs::write(&third, LINK_SCHEMA_PLUGIN).unwrap();
            let cache = crate::prepared_cache::PreparedCache::in_directory(root.path().join("cache"));
            assert!(prepare(&plugin, &roots, &cache).module_program.has_links(), "the first importer links");
            units::forge_shared_contracts(&roots);
            let refused = links_refused();
            let forged = prepare(&second, &roots, &cache);
            assert!(!forged.module_program.has_links(), "an importer linked a unit whose contract differs from its checker's");
            assert_eq!(links_refused(), refused + 1, "the comparison did not refuse the unit");
            let after = prepare(&third, &roots, &cache);
            forget_workspace(&roots);
            assert!(!after.module_program.has_links(), "a later importer linked the refused unit");
            assert_eq!(links_refused(), refused + 1, "a later importer compared the refused unit again");
        });
    }

    #[test]
    fn link_rows_are_installed_or_refused_and_never_resolved_by_name() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let directory = root.path().join("modules");
            let (plugin, _, roots) = link_fixture(&directory, LINK_HELPER);
            let cache_directory = root.path().join("cache");
            let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());
            let cold = prepare(&plugin, &roots, &cache);
            forget_workspace(&roots);
            let entry = cold.module_program.symbol_owner().with_current(|| cold.module_program.verify_as_entry());
            assert!(entry.is_err_and(|error| format!("{error:?}").contains("an entry program carries link rows")), "an entry program verified with link rows");
            let (.., resolved) = with_stored_module_image(&plugin, LINK_PLUGIN, &roots, &cache_directory, |decoded, _, _| {
                let program = decoded.expect("decode the stored image");
                let [requirement] = &program.link_requirements().expect("decode the link requirements")[..] else { panic!("one link") };
                let twice = requirement.function;
                (program.linked_function(twice).is_err(), matches!(program.linked_function(QualifiedName::new(twice.namespace, Name::intern("absent"))), Ok(None)))
            });
            assert_eq!(resolved, (true, true), "a call through a link that is not installed resolved, or a name without a link failed");
        });
    }

    #[test]
    fn a_link_named_like_an_own_function_is_refused() {
        on_large_stack(|| {
            let root = tempfile::tempdir().unwrap();
            let directory = root.path().join("modules");
            let plugin_source = "##! Plugin.\nuse lhelper\nuse lcopy\n\n## Value.\nexport pure value(x: Int) -> Int {\n  let same = lcopy.same\n  let kept = same(x)\n  lhelper.twice(x) + lcopy.twice(x)\n}\n";
            let (plugin, _, roots) = link_fixture(&directory, LINK_HELPER);
            std::fs::write(directory.join("lcopy.xsh"), "##! Copy.\n\n## Twice.\nexport pure twice(x: Int) -> Int { x * 2 }\n\n## Same.\nexport pure same(x: Any) -> Any { x }\n").unwrap();
            std::fs::write(&plugin, plugin_source).unwrap();
            let cache_directory = root.path().join("cache");
            let cache = crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone());
            let cold = prepare(&plugin, &roots, &cache);
            forget_workspace(&roots);
            assert_eq!(cold.module_program.link_requirements().unwrap().len(), 1, "the importer links one stateless function");
            forge_module_image(&plugin, plugin_source, &roots, &cache_directory, |program| program.forge_links_named_like_own_function());
            let (.., refusal) = with_stored_module_image(&plugin, plugin_source, &roots, &cache_directory, |decoded, _, _| decoded.err().map(|error| format!("{error:?}")));
            assert!(refusal.as_deref().is_some_and(|error| error.contains("link names a function the program defines")), "the forged link verified: {refusal:?}");
            let (hits, refused) = (checkless_hits(), links_refused());
            let warm = prepare(&plugin, &roots, &cache);
            forget_workspace(&roots);
            assert_eq!((checkless_hits(), links_refused()), (hits, refused), "the forged link table was installed or compared");
            assert_same_interface("own-name link", &warm, &cold);
        });
    }

    #[test]
    fn a_forged_argument_of_a_linked_call_is_refused_by_the_link_parameter_contract() {
        on_large_stack(|| {
            const BOUND: &str = "##! Bounded helper.\n\n## Small.\nexport type Small = Int range 1..=9\n\n## Double.\nexport pure double(n: Small) -> Int { n * 2 }\n";
            const LITERALS: &str = "\n\n## Twelve.\nexport pure twelve() -> Int { 12 }\n\n## Label.\nexport pure label() -> Str { \"s\" }\n";
            // The second importer holds nothing else that needs the producer
            // proof, so the link call alone must demand it.
            let shapes = [
                ("an importer with a condition", "export pure value(scaled: Bool) -> Int {\n  if scaled { lbound.double(4) } else { 0 }\n}", "value(scaled: Bool)", "value(true)"),
                ("an importer with only the link call", "export pure value() -> Int { lbound.double(4) }", "value()", "value()"),
            ];
            for (shape, value, signature, call) in shapes {
                let plugin_source = format!("##! Plugin.\nuse lbound\n\n## Value.\n{value}{LITERALS}");
                let root = tempfile::tempdir().unwrap();
                let directory = root.path().join("modules");
                std::fs::create_dir_all(&directory).unwrap();
                std::fs::write(directory.join("lbound.xsh"), BOUND).unwrap();
                let plugin = directory.join("plugin.xsh");
                std::fs::write(&plugin, &plugin_source).unwrap();
                let roots: Arc<[PathBuf]> = Arc::from(vec![directory.clone()]);
                let cache_directory = root.path().join("cache");
                let cold = prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone()));
                forget_workspace(&roots);
                assert_eq!(cold.module_program.link_requirements().unwrap().len(), 1, "{shape}: the importer links the bounded helper");
                let host = format!("type Plugin = module {{ export pure {signature} -> Int }}\nlet a = module.load(p\"PLUGIN\")?.require(Plugin)?\nprint (a.{call})\n");
                let output = run_host(&plugin, &roots, &host, &cache_directory);
                assert_eq!((output.status, output.stdout.as_slice()), (0, b"8\n".as_slice()), "{shape}: {:?} {:?}", output.diagnostics, output.traceback);
                let forgeries: [(&str, fn(&mut super::super::indexed::full::FullProgram)); 2] = [
                    ("a literal outside the parameter's range", |program| program.forge_linked_call_arguments(|view| matches!(view, crate::runtime::eval::indexed::full::schema::ExprView::Int(12)))),
                    ("a literal of another type", |program| program.forge_linked_call_arguments(|view| matches!(view, crate::runtime::eval::indexed::full::schema::ExprView::Str(_)))),
                ];
                for (label, forge) in forgeries {
                    let (path, original) = forge_module_image(&plugin, &plugin_source, &roots, &cache_directory, forge);
                    let (.., refusal) = with_stored_module_image(&plugin, &plugin_source, &roots, &cache_directory, |decoded, _, _| decoded.err().map(|error| format!("{error:?}")));
                    assert!(refusal.as_deref().is_some_and(|error| error.contains("ground producer value disagrees with its checked contract")), "{shape}, {label}: the forged argument verified: {refusal:?}");
                    std::fs::write(path, original).unwrap();
                }
            }
        });
    }

    #[test]
    fn an_import_whose_exports_take_or_return_any_is_linked_and_runs_as_its_copy() {
        on_large_stack(|| {
            const ANY_LIB: &str = "##! Any helper.\n\n## Word error.\nexport error WordError = Bad : InvalidData\n\n## Speed.\nexport enum Speed { Slow, Fast }\n\n## Pass.\nexport pure pass(x: Any) -> Any { x }\n\n## Slow.\nexport pure slow() -> Any { Slow }\n\n## Kind.\nexport pure kind(x: Any) -> Str {\n  match x {\n    s is Speed => \"speed\"\n    t is Str => f\"str {t}\"\n    p is Path => f\"path {p}\"\n    else => \"other\"\n  }\n}\n\n## Count.\nexport pure count(xs: List[Any]) -> Int { xs.len() }\n\n## Words.\nexport pure words(xs: List[Any]) -> Result[List[Str], Error] {\n  [word(x)? for x in xs]\n}\n\npure word(x: Any) -> Result[Str] {\n  match x {\n    w is Str => Ok(w)\n    p is Path => Ok(f\"{p}\")\n    else => Err(WordError.Bad(\"bad word\"))\n  }\n}\n";
            const ANY_PLUGIN: &str = "##! Plugin.\nuse anylib\n\npure twice(x: Int) -> Int { x * 2 }\n\n## Value.\nexport pure value() -> Result[Str, Error] {\n  let f: pure(x: Int) -> Int = twice\n  let back = anylib.pass(f)\n  let s = anylib.slow()\n  let w = anylib.words([\"a\", p\"/b\"])?\n  let r = anylib.pass({a: 1, b: \"x\"})\n  let y = \"y\"\n  let x = p\"/x\"\n  let n = anylib.count([1, \"z\", p\"/q\"])\n  let same = r == {a: 1, b: \"x\"}\n  let k = [anylib.kind(s), anylib.kind(x), anylib.kind(y), anylib.kind(back)]\n  let ks = k.join(\",\")\n  let local = match s {\n    v is anylib.Speed => \"local speed\"\n    else => \"local other\"\n  }\n  let called = match back {\n    g is Pure => \"pure\"\n    else => \"not pure\"\n  }\n  let ws = w.join(\",\")\n  Ok(f\"{ks} {n} {ws} {same} {local} {called}\")\n}\n";
            const EXPECTED: &[u8] = b"speed,path /x,str y,other 3 a,/b true local speed pure\n";
            let host = "type Plugin = module { export pure value() -> Result[Str, Error] }\nlet p = module.load(p\"PLUGIN\")?.require(Plugin)?\nprint (p.value()?)\n";
            let copied_plugin = ANY_PLUGIN.replace("  let n = anylib.count(", "  let counter = anylib.count\n  let n = counter(");
            for (label, plugin_source, links) in [("linked", ANY_PLUGIN, true), ("copied", copied_plugin.as_str(), false)] {
                let root = tempfile::tempdir().unwrap();
                let directory = root.path().join("modules");
                std::fs::create_dir_all(&directory).unwrap();
                std::fs::write(directory.join("anylib.xsh"), ANY_LIB).unwrap();
                let plugin = directory.join("plugin.xsh");
                std::fs::write(&plugin, plugin_source).unwrap();
                let roots: Arc<[PathBuf]> = Arc::from(vec![directory.clone()]);
                let cache_directory = root.path().join("cache");
                let cold = prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone()));
                forget_workspace(&roots);
                let requirements = cold.module_program.link_requirements().unwrap();
                assert_eq!(!requirements.is_empty(), links, "{label}: the importer links the import whose exports take or return Any, or copies it where it names one as a value");
                if links {
                    assert!(requirements.iter().any(|requirement| *requirement.contract.sig.return_ty == crate::sema::types::Type::Any), "{label}: no link returns Any");
                }
                for run in ["cold", "warm"] {
                    let output = run_host(&plugin, &roots, host, &cache_directory);
                    assert_eq!((output.status, output.stdout.as_slice(), output.diagnostics.len(), output.traceback.is_none()), (0, EXPECTED, 0, true),
                        "{label} {run}: {:?} {:?} {:?}", String::from_utf8_lossy(&output.stdout), output.diagnostics, output.traceback);
                }
                if !links { continue; }
                forge_module_image(&plugin, plugin_source, &roots, &cache_directory, |program| program.forge_link_contracts(|_, sig| {
                    if *sig.return_ty == crate::sema::types::Type::Any { *sig.return_ty = crate::sema::types::Type::Str; }
                }));
                let hits = checkless_hits();
                drop(prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(cache_directory.clone())));
                forget_workspace(&roots);
                assert_eq!(checkless_hits(), hits, "{label}: an importer image whose link narrows an Any result was installed");
                let output = run_host(&plugin, &roots, host, &cache_directory);
                assert_eq!((output.status, output.stdout.as_slice()), (0, EXPECTED), "{label} forged: {:?} {:?}", output.diagnostics, output.traceback);
            }
        });
    }

    #[test]
    fn a_unit_is_obtained_only_for_an_import_the_importer_links() {
        on_large_stack(|| {
            const PAD: &str = "##! Lib.\n\n## Pad.\nexport pure pad(x: Int, by: Int = 1) -> Int { x + by }\n";
            const SPEED: &str = "##! Lib.\n\n## Speed.\nexport enum Speed { Slow, Fast }\n\n## Enc.\nexport pure enc(s: Speed) -> Int { match s { Slow => 1, Fast => 2 } }\n";
            let cases: [(&str, &[(&str, &str)], &str, &str, usize); 7] = [
                ("a named argument", &[("lib", PAD)],
                    "##! P.\nuse lib\n\n## Value.\nexport pure value() -> Int { lib.pad(1, by: 10) }\n", "11\n", 1),
                ("a qualified enum constructor argument", &[("lib", SPEED)],
                    "##! P.\nuse lib\n\n## Value.\nexport pure value() -> Int { lib.enc(lib.Slow) }\n", "1\n", 1),
                ("a function value", &[("lib", "##! Lib.\n\n## Twice.\nexport pure twice(x: Int) -> Int { x * 2 }\n")],
                    "##! P.\nuse lib\n\n## Value.\nexport pure value() -> Int {\n  let f = lib.twice\n  f(3)\n}\n", "6\n", 0),
                ("two linked imports with a qualified enum constructor", &[("lib", PAD), ("speed", SPEED)],
                    "##! P.\nuse lib\nuse speed\n\n## Value.\nexport pure value() -> Int { lib.pad(speed.enc(speed.Fast)) }\n", "3\n", 2),
                ("a linked import beside a function value", &[("lib", PAD), ("speed", SPEED)],
                    "##! P.\nuse lib\nuse speed\n\n## Value.\nexport pure value() -> Int { let f = speed.enc; lib.pad(f(speed.Fast)) }\n", "3\n", 1),
                ("a call only from an uncalled private function", &[("lib", PAD)],
                    "##! P.\nuse lib\n\npure idle() -> Int { lib.pad(1) }\n\n## Value.\nexport pure value() -> Int { 4 }\n", "4\n", 1),
                ("a call only after a return", &[("lib", PAD)],
                    "##! P.\nuse lib\n\n## Value.\nexport pure value() -> Int {\n  return 4\n  lib.pad(1)\n}\n", "4\n", 1),
            ];
            let host = "type Plugin = module { export pure value() -> Int }\nlet a = module.load(p\"PLUGIN\")?.require(Plugin)?\nprint (a.value())\n";
            for (label, libraries, importer, expected, units) in cases {
                let root = tempfile::tempdir().unwrap();
                let directory = root.path().join("modules");
                std::fs::create_dir_all(&directory).unwrap();
                for (name, library) in libraries {
                    std::fs::write(directory.join(format!("{name}.xsh")), library).unwrap();
                }
                let plugin = directory.join("p.xsh");
                std::fs::write(&plugin, importer).unwrap();
                let roots: Arc<[PathBuf]> = Arc::from(vec![directory.clone()]);
                let cache = root.path().join("cache");
                let before = units_verified();
                let prepared = prepare(&plugin, &roots, &crate::prepared_cache::PreparedCache::in_directory(cache.clone()));
                forget_prepared(&directory, &roots);
                assert_eq!(prepared.module_program.has_links(), units > 0, "{label}: the importer's linking");
                assert_eq!(prepared.module_program.link_requirements().unwrap().len(), units, "{label}: the functions the importer's program links");
                assert_eq!((units_verified() - before, stored_units(&cache).len()), (units, units),
                    "{label}: a unit was built or stored for an import the importer does not link");
                for run in ["cold", "warm"] {
                    let output = run_host(&plugin, &roots, host, &root.path().join("run-cache"));
                    assert_eq!((output.status, String::from_utf8_lossy(&output.stdout).into_owned()), (0, expected.to_owned()), "{label}, {run}: {:?} {:?}", output.diagnostics, output.traceback);
                }
            }
        });
    }
}
