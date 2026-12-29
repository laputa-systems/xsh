//! On-disk XSH snippets attached to the public API reference.
//!
//! The registry owns which API item receives an example; the example source
//! remains ordinary XSH text so it can be read, edited, and reused rather than
//! being hidden in Rust string literals.

pub(crate) fn source(id: &str) -> Option<String> {
    if id.starts_with("method.FsRoot.") {
        return Some(include_str!("../../../docs/snippets/api/fs-root-methods.xsh").to_string());
    }
    let source = match id {
        "language.core.absence-lookups" => {
            include_str!("../../../docs/snippets/api/absence-lookups.xsh")
        }
        "language.core.causes" => include_str!("../../../docs/snippets/api/core-causes.xsh"),
        "language.core.duration-arithmetic" => {
            include_str!("../../../docs/snippets/api/duration-arithmetic.xsh")
        }
        "module.archive" | "module.archive.list" => {
            include_str!("../../../docs/snippets/api/archive-list.xsh")
        }
        "language.core.regex-literals" | "module.regex.compile" => {
            include_str!("../../../docs/snippets/api/regex-literals.xsh")
        }
        "language.core.compatibility-vocabulary" => {
            include_str!("../../../docs/snippets/api/compatibility-vocabulary.xsh")
        }
        "language.core.native-tests" | "module.test" => {
            include_str!("../../../docs/snippets/api/native-tests.xsh")
        }
        "language.core.bare-blocks" => include_str!("../../../docs/snippets/api/bare-blocks.xsh"),
        "language.core.bindings" => include_str!("../../../docs/snippets/api/record-bindings.xsh"),
        "module.bytes" => include_str!("../../../docs/snippets/api/bytes-base64.xsh"),
        "module.sqlite" | "module.sqlite.rows" | "module.sqlite.migrate" | "module.sqlite.check" => {
            include_str!("../../../docs/snippets/api/sqlite-rows.xsh")
        }
        "module.ssh" | "module.ssh.connect" | "module.ssh.exec" | "module.ssh.close" => {
            include_str!("../../../docs/snippets/api/ssh-connect.xsh")
        }
        "module.unix.listen_stream" | "module.unix.accept_stream" => {
            include_str!("../../../docs/snippets/api/unix-listen-stream.xsh")
        }
        "module.net.validate_root_bundle" => {
            include_str!("../../../docs/snippets/api/net-validate-root-bundle.xsh")
        }
        "module.net.parse_url" => include_str!("../../../docs/snippets/api/net-parse-url.xsh"),
        "module.crypto.ed25519_verify" => {
            include_str!("../../../docs/snippets/api/crypto-ed25519-verify.xsh")
        },
        "module.fs" | "method.Path.read_text" => {
            include_str!("../../../docs/snippets/api/fs-read-text.xsh")
        }
        "module.json" | "module.json.read" => {
            include_str!("../../../docs/snippets/api/json-read.xsh")
        }
        "module.process" | "module.process.run" => {
            include_str!("../../../docs/snippets/api/process-run.xsh")
        }
        "module.json.decode" => include_str!("../../../docs/snippets/api/json-decode.xsh"),
        "module.json.write" => include_str!("../../../docs/snippets/api/json-write.xsh"),
        "method.Path.write" => {
            include_str!("../../../docs/snippets/api/fs-write.xsh")
        }
        "module.template" | "module.template.render" => {
            include_str!("../../../docs/snippets/api/template-render.xsh")
        }
        "module.fs.tempdir" => include_str!("../../../docs/snippets/api/fs-tempdir.xsh"),
        "module.fs.tempdir_in" => include_str!("../../../docs/snippets/api/fs-tempdir-in.xsh"),
        "module.path.absolute" => include_str!("../../../docs/snippets/api/path-absolute.xsh"),
        "module.process.command_argv" => {
            include_str!("../../../docs/snippets/api/process-command-argv.xsh")
        }
        "module.process.spawn" => include_str!("../../../docs/snippets/api/process-spawn.xsh"),
        "module.module.load" => include_str!("../../../docs/snippets/api/module-load.xsh"),
        "module.patch.apply" => include_str!("../../../docs/snippets/api/patch-apply.xsh"),
        "method.Path.resolve" => include_str!("../../../docs/snippets/api/path-resolve.xsh"),
        "method.Path.bytes" => include_str!("../../../docs/snippets/api/path-bytes.xsh"),
        "method.Path.glob" | "method.Path.rglob" => {
            include_str!("../../../docs/snippets/api/path-glob.xsh")
        }
        "method.Path.kind" | "method.Path.is_dir" | "method.Path.is_file" | "method.Path.is_symlink" => {
            include_str!("../../../docs/snippets/api/path-kind.xsh")
        }
        "method.Path.copy"
        | "method.Path.rename"
        | "method.Path.hardlink"
        | "method.Path.symlink"
        | "method.Str.replace"
        | "method.Regex.replace" => include_str!("../../../docs/snippets/api/argument-labels.xsh"),
        "method.Path.read_lines" => {
            include_str!("../../../docs/snippets/api/path-read-lines.xsh")
        }
        "method.Path.write_lines" => {
            include_str!("../../../docs/snippets/api/path-write-lines.xsh")
        }
        "method.Bytes.base64" => {
            include_str!("../../../docs/snippets/api/bytes-base64.xsh")
        }
        "method.Bytes.slice" | "language.core.slicing" => {
            include_str!("../../../docs/snippets/api/slicing.xsh")
        }
        "method.Bytes.utf8" => include_str!("../../../docs/snippets/api/bytes-utf8.xsh"),
        "method.Stream.collect" => {
            include_str!("../../../docs/snippets/api/stream-collect.xsh")
        }
        "method.Str.trim" => include_str!("../../../docs/snippets/api/str-trim.xsh"),
        "language.core.list-element-assignment" => {
            include_str!("../../../docs/snippets/api/list-element-assignment.xsh")
        }
        "language.core.list-splicing" => {
            include_str!("../../../docs/snippets/api/list-splicing.xsh")
        }
        "language.core.list-concatenation" | "method.List.push" | "method.List.extend" => {
            include_str!("../../../docs/snippets/api/list-concatenation.xsh")
        }
        "method.List.join" => include_str!("../../../docs/snippets/api/list-join.xsh"),
        "method.Result.context" => {
            include_str!("../../../docs/snippets/api/result-context.xsh")
        }
        "record.ArchiveEntry" => {
            include_str!("../../../docs/snippets/api/record-archive-entry.xsh")
        }
        "record.FsEntry" => include_str!("../../../docs/snippets/api/record-fs-entry.xsh"),
        "record.NetResponse" => {
            include_str!("../../../docs/snippets/api/record-net-response.xsh")
        }
        "language.run.statement-position" => {
            include_str!("../../../docs/snippets/api/run-statement.xsh")
        }
        "language.run.value-position" => include_str!("../../../docs/snippets/api/run-value.xsh"),
        "language.run.status" => include_str!("../../../docs/snippets/api/run-status.xsh"),
        "language.run.text" => include_str!("../../../docs/snippets/api/run-text.xsh"),
        "language.run.capture---text" => {
            include_str!("../../../docs/snippets/api/run-capture-text.xsh")
        }
        "language.effect.fs" => include_str!("../../../docs/snippets/api/effect-fs.xsh"),
        "language.effect.error" => include_str!("../../../docs/snippets/api/effect-error.xsh"),
        "language.stream.par-map" => {
            include_str!("../../../docs/snippets/api/stream-par-map.xsh")
        }
        "language.stream.where" => include_str!("../../../docs/snippets/api/stream-where.xsh"),
        "language.stream.sort-by" => {
            include_str!("../../../docs/snippets/api/stream-sort-by.xsh")
        }
        "language.stream.fold" => include_str!("../../../docs/snippets/api/stream-fold.xsh"),
        "language.stream.reduce" => include_str!("../../../docs/snippets/api/stream-reduce.xsh"),
        "language.core.context-scopes" => {
            include_str!("../../../docs/snippets/api/core-context-scopes.xsh")
        }
        "language.core.procs" => include_str!("../../../docs/snippets/api/core-procs.xsh"),
        "language.core.pure-functions" => {
            include_str!("../../../docs/snippets/api/core-pure-functions.xsh")
        }
        "language.core.error-context" => {
            include_str!("../../../docs/snippets/api/error-context.xsh")
        }
        "language.core.constants" => include_str!("../../../docs/snippets/api/core-constants.xsh"),
        "language.core.value-pipelines" => {
            include_str!("../../../docs/snippets/api/value-pipelines.xsh")
        }
        "language.core.local-inference" => {
            include_str!("../../../docs/snippets/api/local-inference.xsh")
        }
        "language.core.results" => include_str!("../../../docs/snippets/api/core-results.xsh"),
        "language.core.postfix-question" => {
            include_str!("../../../docs/snippets/api/core-postfix-question.xsh")
        }
        "language.core.streams" => include_str!("../../../docs/snippets/api/core-streams.xsh"),
        "language.core.scalar-iteration" => {
            include_str!("../../../docs/snippets/api/scalar-iteration.xsh")
        }
        "language.core.comprehensions" => {
            include_str!("../../../docs/snippets/api/core-comprehensions.xsh")
        }
        "language.core.optional-postfix" => {
            include_str!("../../../docs/snippets/api/core-optional-postfix.xsh")
        }
        "language.core.block-strings" => {
            include_str!("../../../docs/snippets/api/block-strings.xsh")
        }
        "language.core.field-labels" => include_str!("../../../docs/snippets/api/field-labels.xsh"),
        "language.core.map-literals" => include_str!("../../../docs/snippets/api/map-literals.xsh"),
        "language.core.records" => include_str!("../../../docs/snippets/api/core-records.xsh"),
        "language.core.assert" => include_str!("../../../docs/snippets/api/core-assert.xsh"),

        "language.core.enums" => include_str!("../../../docs/snippets/api/core-enums.xsh"),
        "language.core.statements" => {
            include_str!("../../../docs/snippets/api/core-statements.xsh")
        }
        "language.core.command-interpolation" => {
            include_str!("../../../docs/snippets/api/core-command-interpolation.xsh")
        }
        "language.core.path-literals" => {
            include_str!("../../../docs/snippets/api/core-path-literals.xsh")
        }
        "language.core.display-strings" => {
            include_str!("../../../docs/snippets/api/core-display-strings.xsh")
        }
        "language.core.print" => {
            include_str!("../../../docs/snippets/api/core-print.xsh")
        }
        "language.core.exit" => include_str!("../../../docs/snippets/api/core-exit.xsh"),
        "language.core.fail" => include_str!("../../../docs/snippets/api/core-fail.xsh"),
        _ => return None,
    };
    Some(source.trim_end().to_string())
}
