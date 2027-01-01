#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RunFormReference {
    pub form: &'static str,
    pub context: Option<&'static str>,
    pub returns: &'static str,
    pub nonzero_exit: &'static str,
    pub failure: &'static str,
}

pub const RUN_FORM_REFERENCES: &[RunFormReference] = &[
    RunFormReference {
        form: "run",
        context: Some("statement position"),
        returns: "Unit",
        nonzero_exit: "propagates ProcessError",
        failure: "propagates ProcessError",
    },
    RunFormReference {
        form: "run",
        context: Some("value position"),
        returns: "Status",
        nonzero_exit: "status data",
        failure: "propagates ProcessError",
    },
    RunFormReference {
        form: "run.status",
        context: None,
        returns: "Status",
        nonzero_exit: "status data",
        failure: "propagates ProcessError",
    },
    RunFormReference {
        form: "run.text",
        context: None,
        returns: "Str",
        nonzero_exit: "propagates ProcessError",
        failure: "propagates ProcessError",
    },
    RunFormReference {
        form: "run.bytes",
        context: None,
        returns: "Bytes",
        nonzero_exit: "propagates ProcessError",
        failure: "propagates ProcessError",
    },
    RunFormReference {
        form: "run.capture --text",
        context: None,
        returns: "{status, stdout: Str, stderr: Str}",
        nonzero_exit: "record with status",
        failure: "propagates ProcessError",
    },
    RunFormReference {
        form: "run.capture --bytes",
        context: None,
        returns: "{status, stdout: Bytes, stderr: Bytes}",
        nonzero_exit: "record with status",
        failure: "propagates ProcessError",
    },
    RunFormReference {
        form: "run.stream --text",
        context: None,
        returns: "Stream[Str]",
        nonzero_exit: "propagates ProcessError",
        failure: "propagates ProcessError",
    },
    RunFormReference {
        form: "run.stream --bytes",
        context: None,
        returns: "Stream[Bytes]",
        nonzero_exit: "propagates ProcessError",
        failure: "propagates ProcessError",
    },
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EffectReference {
    pub name: &'static str,
    pub covers: &'static [&'static str],
}

pub const EFFECT_REFERENCES: &[EffectReference] = &[
    EffectReference {
        name: "fs",
        covers: &[
            "fs.*",
            "archive.*",
            "diff.*",
            "patch.*",
            "user.*",
            "group.*",
            "module.*",
        ],
    },
    EffectReference {
        name: "io",
        covers: &[
            "io.*",
            "superset of fs",
            "superset of net",
            "superset of process",
            "superset of env",
        ],
    },
    EffectReference {
        name: "net",
        covers: &["net.*", "NetJob.wait", "NetJob.cancel", "TcpListener.*", "TcpConnection.*", "UdpSocket.*", "HttpStream.*", "Http2Connection.*", "dns.*"],
    },
    EffectReference {
        name: "process",
        covers: &[
            "run",
            "spawn",
            "wait",
            "ProcessHandle.cancel",
            "effectful process.*",
            "unix.*",
            "linux.*",
            "darwin.*",
            "applet.*",
        ],
    },
    EffectReference {
        name: "env",
        covers: &["env.*", "e\"NAME\" reads and assignments", "cd", "system.*"],
    },
    EffectReference {
        name: "time",
        covers: &["time.*", "delayed retry blocks"],
    },
    EffectReference {
        name: "error",
        covers: &["? propagation outside try/retry blocks"],
    },
];

pub const STREAM_STAGES: &[&str] = &[
    "where",
    "map",
    "par-map",
    "each",
    "batch",
    "sort",
    "sort-by",
    "take",
    "drop",
    "first",
    "last",
    "unique-by",
    "enumerate",
    "zip",
    "range",
    "repeat",
    "tee",
    "sum",
    "min",
    "max",
    "group-by",
    "fold",
    "reduce",
    "reduce-by",
    "flat-map",
    "any",
    "all",
    "shuffle",
    "table.print",
    "text.lines",
    "bytes.chunks",
    "json.lines",
    "json.stream",
    "count",
    "collect",
];

pub const TRACE_EVENTS: &[&str] = &[
    "script.enter",
    "script.exit",
    "proc.enter",
    "proc.exit",
    "pure.enter",
    "pure.exit",
    "core.call",
    "core.result",
    "module.call",
    "module.result",
    "method.call",
    "method.result",
    "run.start",
    "run.end",
    "stream.stage.enter",
    "stream.stage.exit",
];

pub const CLI_FORMS: &[&str] = &[
    "xsh SCRIPT [ARGS...]",
    "xsh -- SCRIPT ARGS...",
    "xshi",
    "xsht check [--summary] [--annotate] [PATH...]",
    "xsht fmt [--check] [FILE...]",
    "xsht lint [--fix] [--runless] [FILE...]",
    "xsht ast SCRIPT",
    "xsht trace [--raw] [--trace-format text|jsonl|flamegraph] [--trace-file FILE] [--syscalls] [--trace-top-syscalls N] SCRIPT [ARGS...]",
    "xsht test [--cov] [--api] [OPTIONS] [FILTER...]",
    "xsht api [OPTIONS] [QUERY...]",
];

pub const CORE_LANGUAGE_ITEMS: &[&str] = &[
    "source-files",
    "comments",
    "statements",
    "parentheses",
    "assertions",
    "membership",
    "assert",
    "bare-blocks",
    "compatibility-vocabulary",
    "guarded-control",
    "block-parameters",
    "defer",
    "error-context",
    "bindings",
    "constants",
    "schema-validation",
    "procs",
    "cli-main",
    "context-scopes",
    "pure-functions",
    "records",
    "field-labels",
    "map-literals",
    "enums",
    "list-concatenation",
    "list-splicing",
    "list-element-assignment",
    "duration-arithmetic",
    "absence-lookups",
    "slicing",
    "results",
    "causes",
    "pattern-tests",
    "pattern-conditionals",
    "boolean-guards",
    "try",
    "postfix-question",
    "optional-postfix",
    "fallback",
    "run",
    "captures",
    "streams",
    "value-pipelines",
    "local-inference",
    "comprehensions",
    "scalar-iteration",
    "native-tests",
    "command-interpolation",
    "regex-literals",
    "path-literals",
    "glob-literals",
    "display-strings",
    "block-strings",
    "print",
    "exit",
    "fail",
];
use crate::api_docs::ApiDocs;
use crate::errors::{ErrorFacet, builtin_error_families};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LanguageReference {
    pub id: String,
    pub docs: ApiDocs,
    /// Command or rule signature shown in the reference; empty when the
    /// language rule has no callable signature of its own.
    pub signature: String,
    /// Host effects the rule requires; empty when the rule is not effectful.
    pub effects: Vec<String>,
}

pub fn language_references() -> Vec<LanguageReference> {
    let mut references = Vec::new();
    for row in RUN_FORM_REFERENCES {
        let id = if row.form == "run" {
            format!("run.{}", row.context.unwrap_or("default").replace(' ', "-"))
        } else {
            row.form.replace(' ', "-")
        };
        let doc = run_doc(row);
        references.push(language_reference(id, doc));
    }
    for row in EFFECT_REFERENCES {
        let doc = effect_doc(row.name);
        references.push(language_reference(format!("effect.{}", row.name), doc));
    }
    for stage in STREAM_STAGES {
        let doc = stream_doc(stage);
        references.push(language_reference(
            format!("stream.{}", stage.replace('.', "-")),
            doc,
        ));
    }
    for event in TRACE_EVENTS {
        let doc = trace_doc(event);
        references.push(language_reference(format!("trace.{event}"), doc));
    }
    for form in CLI_FORMS {
        let id = form
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join("-")
            .replace(['[', ']', '.', '/'], "-")
            .replace("--", "-");
        let doc = cli_doc(form);
        references.push(language_reference(format!("cli.{id}"), doc));
    }
    for item in CORE_LANGUAGE_ITEMS {
        let doc = core_doc(item);
        references.push(language_reference(format!("core.{item}"), doc));
    }
    for facet in ErrorFacet::ALL {
        references.push(language_reference(
            format!("facet.{}", facet.name()),
            facet_doc(*facet),
        ));
    }
    references
}

/// A facet's contract lists every built-in source that implements it: the
/// built-in family variants that declare it and the host OS errors mapped onto it.
fn facet_doc(facet: ErrorFacet) -> ReferenceDoc {
    let mut sources = builtin_error_families()
        .iter()
        .flat_map(|family| {
            family
                .variants
                .iter()
                .filter(|variant| variant.facets.contains(&facet))
                .map(|variant| format!("`{}.{}`", family.name, variant.name))
        })
        .collect::<Vec<_>>();
    let host_kinds = facet
        .host_io_kinds()
        .map(|kind| format!("`{kind:?}`"))
        .collect::<Vec<_>>();
    if facet == ErrorFacet::HostIo {
        sources.push("host OS errors of every kind without a more specific facet".to_string());
    } else if !host_kinds.is_empty() {
        sources.push(format!("host OS errors of kind {}", host_kinds.join(", ")));
    }
    if let Some(source) = facet.contract_check_source() {
        sources.push(source.to_string());
    }
    if let Some(source) = facet.host_operation_source() {
        sources.push(source.to_string());
    }
    let name = facet.name();
    reference_doc_full(
        facet.summary(),
        &format!("Implemented by {}.", sources.join(", ")),
        &["error", "facet", name],
        &format!("is {name}"),
        &[],
    )
}

struct ReferenceDoc {
    summary: String,
    contract: String,
    tags: Vec<String>,
    signature: String,
    effects: Vec<String>,
}

fn reference_doc(summary: &str, contract: &str, tags: &[&str]) -> ReferenceDoc {
    reference_doc_full(summary, contract, tags, "", &[])
}

fn reference_doc_full(
    summary: &str,
    contract: &str,
    tags: &[&str],
    signature: &str,
    effects: &[&str],
) -> ReferenceDoc {
    ReferenceDoc {
        summary: summary.to_string(),
        contract: contract.to_string(),
        tags: tags.iter().map(|tag| (*tag).to_string()).collect(),
        signature: signature.to_string(),
        effects: effects.iter().map(|effect| (*effect).to_string()).collect(),
    }
}

fn run_doc(row: &RunFormReference) -> ReferenceDoc {
    let mut doc = match (row.form, row.context) {
        ("run", Some("statement position")) => reference_doc(
            "Runs a command as a statement and requires successful completion.",
            "The statement form returns Unit; a nonzero child exit or setup failure propagates as ProcessError.",
            &["run", "process", "status-assertion"],
        ),
        ("run", Some("value position")) => reference_doc(
            "Runs a command in value position and returns its Status.",
            "A nonzero child exit is inspectable status data in value position; setup and spawn failures still propagate.",
            &["run", "process", "status-data"],
        ),
        ("run.status", None) => reference_doc(
            "Runs a command and returns structured process status.",
            "Nonzero exits are status data; only setup, spawn, or other process failures propagate as errors.",
            &["run", "process", "status-data"],
        ),
        ("run.text", None) => reference_doc(
            "Runs a command and captures stdout as UTF-8 text.",
            "A nonzero exit and invalid UTF-8 fail the enclosing function with ProcessError; `try run.text` keeps the failure as a value.",
            &["run", "process", "capture", "utf8"],
        ),
        ("run.bytes", None) => reference_doc(
            "Runs a command and captures stdout as Bytes.",
            "The capture preserves arbitrary output bytes; nonzero exits and process setup failures remain errors.",
            &["run", "process", "capture", "bytes"],
        ),
        ("run.capture --text", None) => reference_doc(
            "Captures command status, stdout, and stderr as text.",
            "The record preserves a nonzero status as data while setup failures propagate ProcessError; text streams must be UTF-8.",
            &["run", "process", "capture", "utf8"],
        ),
        ("run.capture --bytes", None) => reference_doc(
            "Captures command status, stdout, and stderr as Bytes.",
            "The record preserves arbitrary output bytes and child status; setup failures remain ProcessError.",
            &["run", "process", "capture", "bytes"],
        ),
        ("run.stream --text", None) => reference_doc(
            "Streams command stdout as UTF-8 lines.",
            "Consumption is lazy, invalid UTF-8 is an error, and a nonzero child exit is reported through the stream/process boundary.",
            &["run", "process", "streaming", "utf8"],
        ),
        ("run.stream --bytes", None) => reference_doc(
            "Streams command stdout as byte chunks.",
            "Consumption remains lazy and preserves arbitrary bytes while process setup and exit failures stay explicit.",
            &["run", "process", "streaming", "bytes"],
        ),
        _ => panic!("missing run-form documentation for {}", row.form),
    };
    doc.contract.push_str(" All forms accept --accept=EXPR before the executable. The value is a nonempty List[Int] of unique ordinary exit codes in 0..255, evaluated once before spawn. Rejected single-command completion returns ProcessError.UnexpectedExit through the form's existing failure boundary; pipeline rejection retains ProcessError.PipelineFailure. The actual Status and .ok are unchanged. Signals, setup, timeout, cancellation, output limits, and decoding failures are never accepted. Explicit validation requires error. Malformed dynamic configuration remains an earlier pre-spawn RuntimeError. Policy-bearing streams can fail at EOF after yielding rows; each pipeline segment owns its own set.");
    doc.tags.push("exit-policy".to_string());
    doc
}

fn effect_doc(name: &str) -> ReferenceDoc {
    match name {
        "fs" => reference_doc(
            "Declares filesystem and rooted host access.",
            "The effect covers fs, archive, diff, patch, user, group, and module loading operations; it does not imply process or time access.",
            &["effect", "filesystem", "rooted"],
        ),
        "io" => reference_doc(
            "Declares broad input/output access.",
            "io covers its own streams plus fs, net, process, and env effects; it still does not cover time unless declared.",
            &["effect", "io", "superset"],
        ),
        "net" => reference_doc(
            "Declares network and DNS access.",
            "The effect covers net and dns module operations but does not authorize filesystem or process work.",
            &["effect", "net", "dns"],
        ),
        "process" => reference_doc(
            "Declares process creation and lifecycle access.",
            "The effect covers run, spawn, wait, process handles, Unix process groups, Linux process boundaries, and applet process work.",
            &["effect", "process", "ownership"],
        ),
        "env" => reference_doc(
            "Declares environment and host identity access.",
            "The effect covers env operations, cd, and system identity queries; lexical env overlays still follow their own scope rules.",
            &["effect", "env", "host-state"],
        ),
        "time" => reference_doc(
            "Declares clock, sleep, and timing access.",
            "The effect covers time APIs and delayed retry work without granting unrelated filesystem or process effects.",
            &["effect", "time", "clock"],
        ),
        "error" => reference_doc(
            "Declares explicit error propagation with postfix ?.",
            "The error effect is required when ? can propagate outside a try/retry block; it does not describe a host capability.",
            &["effect", "error", "propagation"],
        ),
        _ => panic!("missing effect documentation for {name}"),
    }
}

fn stream_doc(stage: &str) -> ReferenceDoc {
    let (summary, contract, tags, signature): (
        &'static str,
        &'static str,
        &'static [&'static str],
        &'static str,
    ) = match stage {
        "where" => (
            "Filters stream items with a predicate block.",
            "Items remain in source order and only values whose predicate succeeds continue. The predicate block may contain multiple statements, including local `let` bindings.",
            &["stream", "filter"],
            "where(block) -> Stream[T]",
        ),
        "map" => (
            "Transforms each stream item with a block.",
            "Mapping preserves source order unless a later stage explicitly changes ordering. The transform block may contain multiple statements, including local `let` bindings.",
            &["stream", "transform"],
            "map(block) -> Stream[U]",
        ),
        "par-map" => (
            "Transforms stream items with bounded parallel workers.",
            "The worker bound is explicit, output order is deterministic for the ordered form, and cancellation still runs stream cleanup.",
            &["stream", "parallel", "bounded", "ordered"],
            "par-map(jobs: Int = default, settle: Bool = false, block) -> Stream[U]",
        ),
        "each" => (
            "Runs a side-effecting block for each stream item.",
            "The stage consumes the stream and yields Unit; bind its result when it ends a procedure. Block failures stop the stream explicitly.",
            &["stream", "effect", "terminal"],
            "each(block) -> Unit",
        ),
        "batch" => (
            "Groups stream items into bounded lists.",
            "The final short batch is retained. At least one limit must be enabled; count and max_bytes must be positive, max_argv is a Boolean platform argv budget switch, and all enabled limits apply together.",
            &["stream", "batch", "bounded"],
            "batch(count: Int = absent, max_bytes: Int = absent, max_argv: Bool = false) -> Stream[List[T]]",
        ),
        "sort" => (
            "Sorts all stream items.",
            "Sorting materializes the input and therefore requires a finite source and a defined item ordering. Supported items are Int, Float, Str, Bool, Path, and Records whose fields are themselves supported items; records compare field by field in sorted field-name order. Float sorting uses IEEE 754 total order, distinguishing signed zeros and ordering NaNs. The sort is stable, so equal items keep their source order.",
            &["stream", "sorting", "materialization", "stable"],
            "sort(desc: Bool = false) -> Stream[T]",
        ),
        "sort-by" => (
            "Sorts stream items by a projected key.",
            "The key projection controls ordering and the stage materializes the input before emitting results. Supported key types are Int, Float, Str, Bool, Path, and Records whose fields are themselves supported keys; records compare field by field in sorted field-name order. Float keys use IEEE 754 total order, distinguishing signed zeros and ordering NaNs. The default order is ascending and desc: true reverses it. The sort is stable, so items with equal keys keep their source order and the two-pass idiom (sort by the secondary key first, then by the primary key) produces a reliable compound ordering. Other key types are rejected at check time and fail with a runtime diagnostic that names the stage and key type. Configuration uses ordinary named arguments before the projection block: `|> sort-by(desc: true) { |e| e.size }`.",
            &["stream", "sorting", "projection", "stable"],
            "sort-by(desc: Bool = false, block) -> Stream[T]",
        ),
        "take" => (
            "Keeps at most a requested number of stream items.",
            "Taking zero stops the source promptly and runs source defers before downstream completion.",
            &["stream", "limit", "cleanup"],
            "take(count: Int) -> Stream[T]",
        ),
        "drop" => (
            "Skips an initial number of stream items.",
            "Dropped items are consumed from the source and the remainder preserves source order.",
            &["stream", "skip"],
            "drop(count: Int) -> Stream[T]",
        ),
        "first" => (
            "Returns the first stream item.",
            "The source is consumed only as far as needed and absence remains distinguishable from a stored null-like value.",
            &["stream", "terminal", "short-circuit"],
            "first() -> Result[T, Error]",
        ),
        "last" => (
            "Returns the last stream item.",
            "The source must be exhausted to determine the last value.",
            &["stream", "terminal"],
            "last() -> Result[T, Error]",
        ),
        "unique-by" => (
            "Suppresses duplicate stream keys.",
            "The first item for each key is retained in source order and key storage grows with distinct inputs.",
            &["stream", "deduplication", "projection"],
            "unique-by(block) -> Stream[T]",
        ),
        "enumerate" => (
            "Adds a zero-based index to each stream item.",
            "Indices follow consumed source order and are not recomputed after later filtering.",
            &["stream", "indexing"],
            "enumerate() -> Stream[{index: Int, value: T}]",
        ),
        "zip" => (
            "Pairs items from two streams.",
            "The output stops at the shorter source and both sources retain explicit cleanup ownership.",
            &["stream", "zip", "ownership"],
            "zip(other) -> Stream[{left: T, right: U}]",
        ),
        "range" => (
            "Produces an integer range as a stream.",
            "Start, end, and step define the half-open traversal and a zero step is invalid.",
            &["stream", "producer", "range"],
            "range(start: Int, end: Int) -> Stream[Int]",
        ),
        "repeat" => (
            "Repeats the input sequence a fixed number of times.",
            "The count must be nonnegative. Positive counts materialize the input before repeating it; a zero count cancels the source without pulling items.",
            &["stream", "repetition", "materialization"],
            "repeat(count: Int) -> Stream[T]",
        ),
        "tee" => (
            "Copies stream items to an explicit side-effect sink.",
            "The sink observes consumed items and does not make a live stream replayable.",
            &["stream", "side-effect", "ownership"],
            "tee(block) -> Stream[T]",
        ),
        "sum" => (
            "Reduces a numeric stream to one aggregate value.",
            "The source is consumed to completion and the item type must satisfy the terminal's numeric contract.",
            &["stream", "terminal", "reduction"],
            "sum() -> Int",
        ),
        "min" => (
            "Selects the minimum ordered item.",
            "Items must be ordered scalars or recursively ordered records. NaN and comparisons of different scalar kinds produce an unordered-extrema error; equal items retain the first. Empty input returns Err.",
            &["stream", "terminal", "reduction"],
            "min() -> Result[T, Error]",
        ),
        "max" => (
            "Selects the maximum ordered item.",
            "Items must be ordered scalars or recursively ordered records. NaN and comparisons of different scalar kinds produce an unordered-extrema error; equal items retain the first. Empty input returns Err.",
            &["stream", "terminal", "reduction"],
            "max() -> Result[T, Error]",
        ),
        "group-by" => (
            "Groups stream items by a projected key.",
            "The terminal materializes groups and preserves each group's source order. Each emitted record has a `key` field holding the projected key and an `items` field holding the list of source items in that group; it is a record, not a Map.",
            &["stream", "terminal", "grouping"],
            "group-by(block) -> Stream[{key, items: List[T]}]",
        ),
        "fold" => (
            "Reduces stream items with an explicit accumulator block.",
            "The block takes up to two parameters: the accumulator (typed by the initial value) first, then the stream item, and its tail must produce the accumulator type. Argument order is `fold(init) { |acc, item| ... }`. The initial value fixes the accumulator type and the stage returns that accumulator in source order (a sequential user combine with no merge function).",
            &["stream", "reduction", "accumulator"],
            "fold(init, block) -> A",
        ),
        "reduce" => (
            "Reduces stream items with an explicit accumulator block.",
            "The block takes up to two parameters: the accumulator (typed by the initial value) first, then the stream item, and its tail must produce the accumulator type. Argument order is `reduce(init) { |acc, item| ... }`. The initial value fixes the accumulator type and the stage returns that accumulator in source order (a sequential user combine with no merge function).",
            &["stream", "reduction", "accumulator"],
            "reduce(init, block) -> A",
        ),
        "reduce-by" => (
            "Reduces keyed values in source order.",
            "Exactly one of sum, min, or max must be enabled. The projection produces {key, value}; sums combine numeric values or compatible records field by field; extrema use the min/max ordering and retain the first equal value. The jobs parameter must be positive when supplied and keeps the ordinary serial reduction boundary, disabling adjacent worker aggregation fusion. Configuration arguments run once in written order before pulling the reduction input.",
            &["stream", "reduction", "grouping"],
            "reduce-by(sum: Bool = false, min: Bool = false, max: Bool = false, jobs: Int = serial, block) -> Map[V]",
        ),
        "flat-map" => (
            "Replaces each item with and flattens a child stream.",
            "Child streams are consumed under the parent stream's cleanup scope and their order is preserved.",
            &["stream", "transform", "flattening"],
            "flat-map(block) -> Stream[U]",
        ),
        "any" => (
            "Short-circuits a predicate over stream items.",
            "The terminal stops as soon as the truth value is determined and runs source cleanup on early stop. The predicate block may contain multiple statements, including local `let` bindings.",
            &["stream", "terminal", "short-circuit"],
            "any(block) -> Bool",
        ),
        "all" => (
            "Short-circuits a predicate over stream items.",
            "The terminal stops as soon as the truth value is determined and runs source cleanup on early stop. The predicate block may contain multiple statements, including local `let` bindings.",
            &["stream", "terminal", "short-circuit"],
            "all(block) -> Bool",
        ),
        "shuffle" => (
            "Randomizes the order of all stream items.",
            "The input is materialized before shuffling. The seed controls a deterministic shuffle; omitting it uses seed 0.",
            &["stream", "terminal", "random"],
            "shuffle(seed?: Int) -> Stream[T]",
        ),
        "table.print" => (
            "Renders stream records as a terminal table.",
            "Rendering is a terminal presentation boundary and uses terminal width policy rather than raw byte length.",
            &["stream", "terminal", "tui", "display"],
            "table.print(columns: List[Str] = default) -> Unit",
        ),
        "text.lines" => (
            "Splits text into lines for a pipeline.",
            "The input must be Str. The adapter materializes all lines before downstream stages run, including take(0).",
            &["stream", "text", "utf8", "adapter"],
            "text.lines(text: Str) -> Stream[Str]",
        ),
        "bytes.chunks" => (
            "Adapts bytes into fixed-size chunks.",
            "Chunking is byte-oriented and retains a final short chunk when input remains.",
            &["stream", "bytes", "adapter"],
            "bytes.chunks(text: Bytes, size: Int) -> Stream[Bytes]",
        ),
        "json.lines" => (
            "Adapts newline-delimited JSON into a stream of values.",
            "Each line is parsed independently and one malformed document stops the adapter with an error.",
            &["stream", "json", "adapter"],
            "json.lines(text: Str) -> Stream[Any]",
        ),
        "json.stream" => (
            "Adapts a JSON array or document stream into values.",
            "Parsing remains structured and dynamic; callers must validate records before treating fields as typed.",
            &["stream", "json", "dynamic"],
            "json.stream(text: Str) -> Stream[Any]",
        ),
        "count" => (
            "Counts all items in a stream.",
            "The source is consumed to completion and the count is status/data, not a retained stream handle.",
            &["stream", "terminal", "count"],
            "count() -> Int",
        ),
        "collect" => (
            "Materializes all stream items into a list.",
            "Collecting consumes the source and transfers its values into owned list storage.",
            &["stream", "terminal", "materialization"],
            "collect() -> List[T]",
        ),
        _ => panic!("missing stream-stage documentation for {stage}"),
    };
    let mut doc = reference_doc_full(summary, contract, tags, signature, &[]);
    if crate::stream_parameters::stage_accepts_callable(stage) {
        doc.contract.push_str(" The block role also accepts a statically resolved named one-item callable, positionally or as block: name. Ordinary conversions, supported defaults, effects, and the stage's error policy apply per actual call; erased callable values and bound methods require an explicit block.");
    }
    doc
}

fn trace_doc(event: &str) -> ReferenceDoc {
    let (summary, contract) = match event {
        "script.enter" => (
            "Records entry into a script trace scope.",
            "The event starts the source-anchored script containment node used by later child events.",
        ),
        "script.exit" => (
            "Records exit from a script trace scope.",
            "The event closes the matching script node after child calls and cleanup have completed.",
        ),
        "proc.enter" => (
            "Records entry into a user procedure trace scope.",
            "The event carries dynamic containment for the procedure invocation rather than only its source declaration.",
        ),
        "proc.exit" => (
            "Records exit from a user procedure trace scope.",
            "The event closes the matching procedure node after return or propagated failure.",
        ),
        "pure.enter" => (
            "Records entry into a pure-function trace scope.",
            "The event preserves pure-call nesting while the checker still enforces its no-effect boundary.",
        ),
        "pure.exit" => (
            "Records exit from a pure-function trace scope.",
            "The event closes the matching pure call and preserves failure containment.",
        ),
        "core.call" => (
            "Records a call into a core language operation.",
            "The event identifies the operation boundary that produced the corresponding core.result event.",
        ),
        "core.result" => (
            "Records the result of a core language operation.",
            "The event retains success or failure relation to its core.call parent.",
        ),
        "module.call" => (
            "Records entry into a standard module operation.",
            "The event carries the module operation identity and host-effect containment for its call.",
        ),
        "module.result" => (
            "Records the result of a standard module operation.",
            "The event preserves the module call's returned value or structured failure relation.",
        ),
        "method.call" => (
            "Records entry into a value method operation.",
            "The event identifies the receiver and method boundary rather than flattening it into a generic evaluator node.",
        ),
        "method.result" => (
            "Records the result of a value method operation.",
            "The event closes the matching method call with its status or value relation.",
        ),
        "run.start" => (
            "Records the start of a process run boundary.",
            "The event anchors command, argv, redirection, and ambient process context before host execution.",
        ),
        "run.end" => (
            "Records completion of a process run boundary.",
            "The event preserves status-as-data separately from setup or propagated process failure.",
        ),
        "stream.stage.enter" => (
            "Records entry into a structured stream stage.",
            "The event identifies stage ordering and source containment for lazy stream execution.",
        ),
        "stream.stage.exit" => (
            "Records completion of a structured stream stage.",
            "The event closes stage containment after values, cancellation, or failure have propagated.",
        ),
        _ => panic!("missing trace-event documentation for {event}"),
    };
    reference_doc(summary, contract, &["trace", event])
}

fn cli_doc(form: &str) -> ReferenceDoc {
    let (summary, contract) = match form {
        "xsh SCRIPT [ARGS...]" => (
            "Runs an XSH script with explicit positional arguments.",
            "Script arguments remain argv values and the runner reports the script's final status without shell expansion.",
        ),
        "xsh -- SCRIPT ARGS..." => (
            "Runs an XSH script after an explicit option terminator.",
            "The double dash separates runner options from script argv and is preserved for shebang-style invocation compatibility.",
        ),
        "xshi" => (
            "Starts the interactive XSH-compatible session frontend.",
            "Normal startup requires a terminal; session state such as cwd and aliases belongs to the interactive process.",
        ),
        "xsht check [--summary] [--annotate] [PATH...]" => (
            "Checks XSH sources and reports semantic diagnostics.",
            "check uses the shared parser/checker pipeline; dynamic boundaries use the execution checking contract; summaries and source annotation are explicit command options.",
        ),
        "xsht fmt [--check] [FILE...]" => (
            "Formats or checks XSH source files.",
            "For a person laying out their own files; agents, checks and builds do not run it. fmt validates the checked program before writing and --check reports drift without rewriting files.",
        ),
        "xsht lint [--fix] [--runless] [FILE...]" => (
            "Reports XSH lint diagnostics and optional safe fixes.",
            "Lint fixes are CST-guarded source edits and require validation after application; runless changes effect policy only.",
        ),
        "xsht ast SCRIPT" => (
            "Finds declarations and enclosing syntax without executing the script.",
            "Use --name or --kind to filter the declaration outline, --at BYTE for enclosing ranges, and --format json for typed findings and diagnostics. Spans are zero-based UTF-8 byte ranges in the inspected source.",
        ),
        "xsht trace [--raw] [--trace-format text|jsonl|flamegraph] [--trace-file FILE] [--syscalls] [--trace-top-syscalls N] SCRIPT [ARGS...]" => {
            (
                "Runs a script and renders its runtime trace.",
                "Trace output and syscall collection are explicit diagnostics; the traced script still receives its own argv and status contract.",
            )
        }
        "xsht test [--cov] [--api] [OPTIONS] [FILTER...]" => (
            "Discovers and runs native XSH tests.",
            "Test filtering, coverage, parallelism, and retained temporary roots are harness policy rather than script runtime behavior.",
        ),
        "xsht api [OPTIONS] [QUERY...]" => (
            "Queries the standalone XSH language and API reference.",
            "With no selector it prints a getting-started guide; selectors can inspect language rules, modules, exact operations, records, or search terms, with text and JSONL output available.",
        ),
        _ => panic!("missing CLI-form documentation for {form}"),
    };
    reference_doc(summary, contract, &["cli", form])
}

fn core_doc(item: &str) -> ReferenceDoc {
    let (summary, contract) = match item {
        "cli-main" => (
            "Declares typed command-line entries and group fallbacks.",
            "cli main PATH(parameters) [effects] -> Return with {name, help, parameters: {parameter: {form, min}}} declares an entry. Metadata is optional and must be compile-time literal data. Types and defaults come only from the signature; explicit forms supply operands, required named options, aliases and singular repeated names. Explicit forms show their declared spelling without inferred type/default descriptions. Unknown fields, invalid forms, alias collisions and invalid constant defaults fail checking. Parent entries take no parameters or one rest List[Str]; the longest matching path selects the entry and a nearest parent rest fallback receives unmatched raw words. Exact groups run their bodies. Custom group help accepts -h, --help or help; custom leaf help applies only to a sole help argument. Other leaf help uses strict generated usage. Parse failures exit 2; body failures retain ordinary error/status behavior. A command tree consumes one leading --; a flat entry retains ordinary end-of-options parsing. Help and argument parsing failures do not evaluate computed defaults. Minimum constraints also check all resolved scalar and list default values before the entry body; a violation prints usage and exits 2 after any computed-default effects.",
        ),
        "source-files" => (
            "Defines source-file and module loading boundaries.",
            "Source files are parsed and checked as modules; imports retain their source boundaries for diagnostics and runtime loading.",
        ),
        "comments" => (
            "Defines XSH comments and documentation comments.",
            "Documentation comments participate in exported-module contracts while ordinary comments remain source trivia.",
        ),
        "statements" => (
            "Defines statement sequencing and result propagation.",
            "Checked statement position asserts Bool values and propagates Result[Unit] failures. Value position preserves Bool values; exhaustive if/match tails and their lexical multi-statement branches can supply function and callback values.",
        ),
        "parentheses" => (
            "Groups expressions where parentheses change how the program parses.",
            "Write `total += size + 1`. `total += (size + 1)` means the same, and `xsht fmt` and `lint.redundant-parens` remove its parentheses. `total += (size + 1) * 2` keeps them because they change precedence.",
        ),
        "compatibility-vocabulary" => (
            "Exposes one canonical spelling for exact compatibility aliases.",
            "args, run forms, fs.children and Str.byte_len replace the removed predeclared ARGV, run.builtin qualifier, fs.ls and Str.count_bytes. Removed names reject preparation; lint.compatibility-vocabulary offers resolved CST edits and rechecks the complete import graph. User bindings, fields, strings, external argv, comments, wire keys and distinct filesystem/text operations retain their contracts. Historical operation-name attribution becomes canonical; error kinds remain unchanged.",
        ),
        "bare-blocks" => (
            "Delimits lexical bindings and cleanup without a new call or Result boundary.",
            "Bare braces consume Unit in statement position and preserve their final value in value position. Bool statements assert; Bool values may be false. Defers run before an outgoing value becomes visible, and return, break, continue, and propagation retain enclosing targets. Record and Map literals keep syntactic field shapes: `{value}` is a record; `{ (value) }` is a block value. The checked lint.lexical-block rule replaces safe statement-only literal true conditionals while retaining the block scope.",
        ),
        "guarded-control" => (
            "Defines condition-first guarded return, break, continue, and yield.",
            "`return value when condition`, `break value unless condition`, and `yield value when condition` evaluate the Bool/Status condition first and evaluate the payload only in the selected branch. Branch-local narrowing, existing lexical targets, effects, return wrapping, and deferred cleanup are preserved. Group command payloads, for example `return (run.status /usr/bin/true) when ready`; ungrouped run argv retain literal when/unless words. Valueless return/break/continue remain available, and guarded return can fall through.",
        ),
        "boolean-guards" => (
            "Continues only when an explicit Boolean or Status condition succeeds.",
            "guard condition else { ... } uses ordinary Bool/Status conditions, evaluates once, and requires every reachable failure path to leave the enclosing continuation. Return, applicable break/continue, and checked terminating operations qualify; an arbitrary fallible call does not. The failure block has no input parameter or new Result boundary. Success and failure retain checked refinements, mutation invalidation, lexical targets, effects, error identity, and defer cleanup. lint.boolean-guard preserves the complete exiting failure body; Float ordering retains negation for NaN safety. guard let remains the separate Result-binding form.",
        ),
        "block-parameters" => (
            "Defines one lexical block-header convention.",
            "Parameterized blocks use { |parameters| ... }, after optional whitespace and comments. Guard-let error handlers accept zero or one immutable error parameter; _ discards it, and the parameter retains the exact Result error type. Plain conditional, boolean-guard and defer blocks receive no input. Headers retain lexical return, loop and cleanup targets without a callable frame. Outside-brace handler headers are migration errors; lint.block-header moves safe headers and rechecks source.",
        ),
        "defer" => (
            "Registers lexical cleanup actions without executing them.",
            "`defer { statements }` reads captures at cleanup time; use immutable let snapshots for earlier values. Actions run LIFO at their registering scope exit, including return, failure, loop control and cancellation. Bool statements assert and Result[Unit] failures stop that action; remaining actions still run. An existing failure stays primary and secondary cleanup failures are source-attributed. Cleanup cannot return, yield, or transfer to an outer loop; local loops and nested defers are allowed. Effects are checked normally. Expression and run forms remain supported; forced abort skips cleanup. `errdefer` registers the same way, in the same order, and its action runs only when the scope leaves with an error: a propagating failure, a function returning an Err, a non-forced abort or cancellation, or a failed later cleanup.",
        ),
        "error-context" => (
            "Adds operation descriptions to outbound lexical failures.",
            "`ctx description { ... }` evaluates its Str description once on entry and preserves ordinary statement/value consumption. Outbound propagation, evaluator failures, and cleanup failures retain their identity, payload, and primary source span while contexts append inner to outer after defers. Stored or directly returned Err data stays unchanged, and handled failures do not cross the region. Return, loop control, suspension, and cancellation retain their lexical targets. Ordinary bindings, fields, modules, and attached calls named ctx remain legal.",
        ),
        "assertions" => {
            return reference_doc_full(
                "Asserts a checked Bool in statement position.",
                "A Bool statement evaluates once: true produces Unit; false propagates AssertionError.Failed(message: Str). Unit and Result[Unit] tails also assert. Bool, Any, Result[Bool], inferred retry tails, predicates, conditions, explicit returns, and `let _ = predicate()` remain value consumers. Assertions obey Result error-family compatibility, declared error effects, retry handling, and defer cleanup, and remain enabled without native tests.",
                &["language", "assertion", "Bool", "AssertionError"],
                "actual == expected; needle in output",
                &[
                    "actual == expected",
                    "needle in output",
                    "let _ = predicate()",
                ],
            );
        }
        "membership" => {
            return reference_doc_full(
                "Tests membership with in and not in.",
                "Membership evaluates the left operand before the right. It uses literal substrings for Str, contiguous subsequences for Bytes, value equality for List, and Str key/field presence for Map and Record, including present null values. Path retains display-text containment; env.PATH retains exact entry membership. Streams are not consumed. Bind operands in their original order when replacing a receiver-first method call whose evaluations cannot safely be reordered.",
                &["language", "membership", "in", "not in"],
                "item in container; item not in container",
                &["\"key\" in mapping", "\"field\" not in fields"],
            );
        }
        "bindings" => (
            "Defines typed bindings and assignment scope.",
            "Bindings are immutable with `let`; declare a reassignable binding with `var` (`var x = 0; x = x + 1`). Record targets support shorthand, renaming, nesting, and `_` discards: `let {root, build: {jobs, target: target_name, ..}, ..} = config`. All required fields are selected before names become visible. Selected types are retained; Any requires an explicit schema check. `let mut` is not valid syntax. Reassignment cannot create an invalid inferred state.",
        ),
        "schema-validation" => {
            return reference_doc_full(
                "Validates untrusted input against a concrete checked schema.",
                "value.require(Type) returns Result[Type, Error] after recursive validation or schema-directed conversion and preserves unknown record fields. value.require_exact(Type) rejects unknown fields with a schema error at their path; value.require_stripped(Type) removes them. Each policy recurses through declared structural record slots, lists, map values, optional slots, union alternatives in order, and validated bases. Any and erased Record slots remain opaque; maps retain their keys. Stripping precedes the final refinement check; failed validation never mutates the source. No policy supplies constructor defaults, and encoding observes actual retained fields. Static record typing stays width-compatible. All three operations support omitted targets. value.require() retains that operation when an explicit annotation or uniquely selected checked parameter or return contract independently supplies the concrete target. Expected types flow through value blocks, branches, Ok, and individual question propagation layers. Any, erased Record or callable contracts, unresolved type arguments, future field uses, fallback values, and ambiguous overloads cannot supply a target. An annotation alone never validates input. Safe argument omission compares concrete generic instances and conversion identities, preserving validation and Result handling. An unchecked Any receiver must be validated before any method call.",
                &["language", "schema", "record", "unknown-fields"],
                "value.require(Type) -> Result[Type, Error]; value.require_exact(Type) -> Result[Type, Error]; value.require_stripped(Type) -> Result[Type, Error]",
                &[],
            );
        }
        "constants" => (
            "Defines prepared immutable data with a bounded lexical dependency graph.",
            "const values are checked and prepared without executing user code. Constants may use scalar, path, regex and homogeneous container data, checked primitive operations, other constants, and static record or tag constructors. Runtime bindings, parameters, ambient names, arbitrary calls and methods, blocks, comprehensions and propagation are rejected. Cycles, invalid arithmetic and preparation limits are diagnosed before execution. Empty collections require concrete type context; Any and resources are excluded. Indexed reads share immutable backing under ordinary value semantics, so mutating a derived var preserves the constant. let retains runtime initialization.",
        ),
        "value-pipelines" => (
            "Places an ordinary pipeline input in a checked call.",
            "A bare method call uses the input as its receiver; a qualified function call inserts it as the first argument. Exactly one whole positional or named argument may be _ to select the input position instead. Nested, embedded, spread and multiple holes are rejected. Input evaluates once before the callee or receiver and other arguments, which retain ordinary source order. Optional calls skip their other arguments when absent, after input evaluation. Explicit ? retains its Result propagation boundary. Structured stream stages retain their existing dispatch and do not accept holes as per-item mapping.",
        ),
        "context-scopes" => (
            "Produces values while temporarily selecting cwd or environment.",
            "`cd (path) { tail }` and `env (overlay) { tail }` return Result[T, Error] after restoration. Result tails remain nested; body ? propagates to its enclosing boundary. Defers run inside the selected context, and lexical transfers and cancellation restore it. Environment overlays accept finite Records or string-keyed Maps with scalar argv-convertible values; null does not unset a name. Live producers and host handles cannot escape.",
        ),
        "local-inference" => (
            "Solves one fixed local collection or optional type from checked source constraints.",
            "Unannotated empty Lists, explicit empty Maps, and mutable local `set.empty()` initializers inside functions keep one monomorphic type hole. Writes and independently determined parameter or return expectations resolve the hole. Mutable locals initialized to null acquire one fixed Optional type. Immutable null remains Null, and an unannotated empty record remains a record. Every branch and loop body contributes static constraints, including zero-iteration loops. Aliases share one type identity. Incompatible contributions fail without widening to Any or a union. Material unresolved types need annotations before checked contracts or indexed execution can be published. Wholly discarded inert literals need no annotation. Runtime values never determine types.",
        ),
        "procs" => (
            "Defines procedure declarations and calls.",
            "Procedure calls preserve lexical scope, declared effects, return types, and runtime trace containment. In expression calls, `name:` before a comma or closing parenthesis passes the ordinary lexical value `name`, with the same named-argument checks as `name: name`. `...options` supplies exactly the checked finite Record fields to static parameter slots; hidden runtime fields are excluded. Unknown or duplicate names are errors, null is supplied, and entries evaluate once in written order before ordinary defaults fill omitted parameters. A parameter of a function declared in XSH may be passed by position or by name; only standard methods declare labels that must be written. with is a keyword, so it can label an argument of a standard method but cannot name a declared parameter.",
        ),
        "pure-functions" => (
            "Defines effect-free function declarations.",
            "Pure functions cannot cross host-effect boundaries. Defaulted parameters infer concrete checked types from their defaults, including constants, field projections and permitted calls; null and unconstrained empty collections require annotations. Defaults resolve outside the parameter scope and evaluate once only for omitted slots, in parameter order after supplied arguments. Private helpers and exported pure declarations may omit annotations when their definitions establish one closed type or rank-1 scheme. Recursive components share provisional types until every body is solved; independent calls then instantiate the published schemes freshly. Explicit annotations retain their checked bounds; empty or dynamic shapes without an independent type anchor require annotations. Inference never creates a Result boundary merely from ?. xsht check --annotate=returns can render source-representable inferred returns.",
        ),
        "list-concatenation" => (
            "Concatenates lists while preserving value semantics.",
            "`left + right` concatenates compatible List values in encounter order. `items += more` updates a mutable target; append one item with `items += [item]`. Empty lists use the expected element type, selectors and operands evaluate once, and earlier aliases retain their contents. The push and extend methods remain available for expression chains.",
        ),
        "list-element-assignment" => (
            "Updates existing List elements below mutable local bindings.",
            "`values[index] = replacement` and `rows[index].count += 1` retain contextual element types and collection value semantics. Paths can mix List elements, existing record fields, and Map keys. Int indices use ordinary indexing: negative and out-of-range indices fail without clipping, appending, or padding. Selectors run once in path order, then RHS once, then the current root and old selected value are read. Operand mutations survive; an invalid update exposes no partial ancestor rebuild. Immutable roots, temporary receivers, slice writes, and Str/Bytes mutation are rejected. Assignment produces Unit.",
        ),
        "absence-lookups" => (
            "Represents ordinary search and byte absence as null.",
            "Str.find returns an Int byte offset or null; successful zero remains a hit. Str.byte_at and Bytes.byte_at return a byte Int or null for negative/out-of-range indices. List.get and Map.get retain their single-argument Result forms, including Ok(null); missing entries remain typed errors. Use ?? for explicit fallback. Removed fallback arguments may have evaluated eagerly: migration tooling fixes only proven inert alternatives, and effectful alternatives require ordered receiver/index/fallback snapshots before lookup. Sentinel-comparison rewrites require a checked lookup origin.",
        ),
        "duration-arithmetic" => (
            "Combines Duration values with checked millisecond arithmetic.",
            "Duration +/- Duration and Duration * nonnegative Int produce Duration; multiplication works in either order. Duration / positive Int truncates sub-millisecond remainders; Duration / positive Duration produces an Int interval count. Ordering compares milliseconds. Overflow, underflow, negative multipliers, nonpositive divisors, and interval-count overflow are source-attributed runtime errors. Operands evaluate once left to right and arithmetic is pure. Float scaling and modulo are invalid. time.millis/time.seconds retain clamping and saturation rather than checked arithmetic.",
        ),
        "list-splicing" => (
            "Builds lists from ordinary elements and explicit List splices.",
            "`[head, @middle, tail, @more]` inserts each spliced List in encounter order; an ordinary List-valued element remains nested. Elements and splice operands evaluate once from left to right, and propagation stops before later elements. Empty lists retain contextual element types and earlier aliases remain independent. Results require explicit handling such as `@(flags()?)`; Streams require explicit collect. Str, Bytes, Map, Any, comprehension clauses, and call argument unpacking are not splice operands.",
        ),
        "block-strings" => (
            "Prepares indentation-aware ordinary, raw, and formatted multiline Str blocks.",
            "An opening triple delimiter followed immediately by LF, CRLF, or CR and a closing delimiter alone after spaces/tabs selects block layout. The closing delimiter's exact prefix is the margin; missing prefixes on nonblank source lines are errors. Structural opening and closing breaks are removed once, with no implicit trailing newline. Blank lines lose only the longest matching initial margin prefix. Internal line endings remain exact. Layout runs before escapes and interpolation, retaining original source spans and leaving interpolation code and inserted values untouched. Bytes, Path, glob, regex, and non-block triple literals retain exact layout.",
        ),
        "regex-literals" => (
            "Prepares reusable regular expressions during checked program loading.",
            "`rx\"...\"` and `rx\"\"\"...\"\"\"` produce Regex with raw contents: no escapes or interpolation. The existing regex engine validates every occurrence, including unreachable code, before execution; repeated calls share the prepared engine. Dynamic `regex.compile(pattern)` retains Result-valued runtime errors.",
        ),
        "slicing" => (
            "Selects half-open List, Str, and Bytes ranges.",
            "`value[start..end]` evaluates receiver and explicit Int bounds once in order. Omitted bounds use zero/length, negative bounds count from the end, bounds clamp to length, and reversed ranges are empty. Str counts Unicode scalars; Bytes counts bytes. List results retain value semantics; immutable text/bytes may share backing storage. Offset/count methods retain their distinct error rules.",
        ),
        "field-labels" => (
            "Uses exact wire names as explicit labels without declaring variables.",
            "Keyword spellings such as type, in, and match are legal explicit labels in schemas, literals, member and update paths, patterns, renamed destructuring, and named record/error constructor arguments. Keywords remain reserved binding and import names; keyword labels cannot be shorthand or puns. Quoted literal keys retain arbitrary bytes, including a dot as one key. Known fields keep their checked types; dynamic values retain require validation.",
        ),
        "map-literals" => (
            "Constructs typed Maps with explicit computed keys and Map spreads.",
            "`{[key]: value, fixed: other, ...more}` selects Map literal mode when any computed key exists or the expected type is Map[K, V]. Computed keys use one checked scalar domain: Str, Int, UInt, Bool, Bytes, Path, or Duration. Keys are never implicitly displayed or converted between domains; constant labels remain Str keys; constant-key braces otherwise remain Records, and spread-only Maps require context. Spread operands must be Maps. Every key runs before its value, entries run once in source order, and failure skips subsequent entries. Later duplicates replace earlier values; iteration keeps canonical key order and aliases retain earlier contents. Quoted dots are one key, and incompatible concrete values do not widen to Any.",
        ),
        "assert" => (
            "Asserts a Bool condition with failure-only context.",
            "`assert condition, message` requires concrete Bool and Str and always produces Unit. Evaluate the condition once; evaluate the required message once only on false. Context supplements bounded reached-operand diagnostics without evaluating skipped operands. Messages retain ordinary static effects and propagation, and their failure takes precedence. Successful assertions skip messages. Failures retain the bare Bool assertion's Error family and assertion-failed kind, ordinary capture and cleanup, and work without native-test support. Use a bare Bool statement for a message-free assertion; Result-valued test APIs retain their separate result boundary.",
        ),
        "records" => (
            "Defines structural and named record values.",
            "User record schemas and aliases support explicit lexical type applications, including qualified applications; substituted fields retain concrete types. Static constructors take named fields, or leading positional fields in declaration order when no single value fits two of the fields they fill (equal types after aliases, `T` and `T?`, `Int` and `UInt`, `Str` and `Path`, any two lists, records, or maps, `Any`, or a type parameter); overlapping fields must be named so swapped arguments are always type errors. They infer fresh arguments from supplied fields and independently annotated expected applications, including qualified imports. Arguments must agree exactly without numeric widening or guessed Any. Null, empty containers, and unused parameters alone leave inference ambiguous and require an annotation. Universal defaults must work for every argument type and never select inferred arguments. Concrete aliases remain available. Schema-owned defaults are bounded literal constants from the defining module; they apply only to constructors. Supplied arguments run once in source order, and each constructed value has independent value semantics. Named records are checked at their boundary; dynamic record access must be narrowed before typed field use. Functional updates use one leading record snapshot and disjoint existing field paths, such as `{...config, build.jobs: jobs}`. Replacements run once in source order before publishing the rebuilt value, retain the schema, and do not reapply defaults.",
        ),
        "enums" => (
            "Declares nominal tagged unions with explicit enum bodies.",
            "An enum has at least one variant, including a single payload variant. Constructors retain their declaration module namespace, payload typing, value equality, and exhaustive constructor patterns; they are not qualified by the enum name. Where the expected type is the enum (an annotation, parameter, declared return, schema field, collection element, value branch, or the other `==`/`!=` operand), `.Variant` and `.Variant(args)` select its variant outside stream stage blocks, where `.name` reads the item; no or ambiguous expected type is check.inferred-variant. A type alias preserves nominal identity without adding constructors. Str-backed payload-free enums declare unique constant wire strings, including empty strings. Explicit require(Schema) converts nested enum slots atomically; type patterns and ordinary assignment never convert Str. JSON encoding and writing emit declared strings while raw decoding remains untyped. Exports, multiline bodies, and trailing commas are supported. Legacy type-union declarations produce parse.enum-migration and cannot execute; safe migration edits preserve variant order, payload annotations, and comments.",
        ),
        "results" => (
            "Defines Result values and error families.",
            "Expected host failures remain Result data until ? or another explicit boundary propagates them. A failure of a standard module function or method is a structured error located at its call site.",
        ),
        "causes" => (
            "Retains typed causes when deliberately translating errors.",
            "`Err(error, cause: failure)` attaches an Error cause to an outer Error without changing its nominal family, facets, payload, or Result error type. Operands evaluate once in written order, including named spreads; construction remains Result data and propagation stays explicit. Shared immutable metadata leaves other aliases unchanged and retains the cause chain, spans, contexts, and process status. Matching inspects only the outer error; a payload field named cause remains ordinary data. Use ctx to contextualize the same failure and cause to record a translation. Human and structured traces render bounded chains and mark truncation; no script introspection API is introduced.",
        ),
        "try" => (
            "Captures local Result propagation in a value block.",
            "try executes once and wraps normal completion in Ok. Result tails remain nested data unless explicitly propagated. The nearest region captures question propagation and assertions after cleanup; lexical return and loop transfers retain their destinations. An expected Unit success consumes assertions as statements. Local capture requires host effects but no error effect solely for caught propagation, and emits no retry attempts.",
        ),
        "postfix-question" => (
            "Defines postfix ? error propagation.",
            "? unwraps a Result or returns its error and requires the declared error effect outside try/retry blocks.",
        ),
        "optional-postfix" => (
            "Guards Optional field, method, index, and slice operations.",
            "?. and adjacent ?[ skip the whole operation on null, including arguments and bounds. Result receivers propagate one outer Result with ordinary error checks. Optional methods returning Result retain both layers; ?? removes only the checked outer Optional layer. An Any receiver must be validated before field, index, slice, or method access, including guarded access.",
        ),
        "fallback" => (
            "Defines fallback expressions for recoverable values.",
            "?? lazily unwraps Result success or Optional presence and is right-associative. A Result may use { |failure| statements; tail_value } with exactly one immutable parameter containing the exact error. Handler tails match the success type and retain lexical return, loop, propagation, and cleanup targets. Optional fallback has no error parameter. lint.error-fallback-block preserves a complete unguarded Err handler when replacing a checked identity-Ok expression match.",
        ),
        "run" => (
            "Defines process run forms and status boundaries.",
            "Statement, value, status, capture, and stream forms differ in whether a nonzero child exit is asserted, returned, or wrapped as Result data.",
        ),
        "captures" => (
            "Defines lexical captures for blocks and procedures.",
            "Captured bindings retain lexical ownership and cannot be used to smuggle ambient mutable state across a declared boundary.",
        ),
        "streams" => (
            "Defines lazy structured stream values.",
            "A stream owns source cleanup until a terminal, cancellation, or failure consumes that lifecycle. Inside stream producers, yield @source delegates List or Stream elements lazily, resumes after exhaustion, and closes children before parent cleanup on early termination. Results require explicit handling.",
        ),
        "scalar-iteration" => (
            "Iterates directly over retained Unicode scalars and raw bytes.",
            "Direct for loops and comprehension clauses accept Str and Bytes, including their supported outer Results. Str yields one-scalar Str values without normalization; Bytes yields Int values in 0..255 without decoding. The source evaluates once per reached clause and retains its snapshot and view bounds across reassignment. Empty sources have no items. Cursors construct only the next element, preserving immutable bindings, checkpoints, lexical transfers, suspension, cleanup, and error identity. This rule adds no pipeline, List splice, or yield-delegation source. lint.prefer-scalar-iteration removes equivalent direct empty splits or proved full stable byte ranges with unused offsets.",
        ),
        "comprehensions" => (
            "Builds lists and maps through ordered nested iteration and filtering.",
            "List and map comprehensions share interleaved for/if clauses. Direct Map[K, V] iteration supplies {key: K, value: V} entries in key order from retained snapshot storage; source Result[Map[K, V], E] failures propagate with E and the ordinary error effect. Str iteration supplies one-scalar Str values in Unicode scalar order; Bytes iteration supplies Int byte values from 0 through 255. Both retain the immutable source and have no line/word splitting or implicit decoding. Later clauses see earlier bindings; each inner iterable is evaluated anew for each reached outer item. False filters skip subsequent clauses and the projection. Streams are pulled lazily and closed on exhaustion, propagation, or early return. Maps evaluate each key before its value and later duplicate keys win.",
        ),
        "native-tests" => (
            "Defines native XSH test declarations and harness context.",
            "Top-level test NAME [effects]? { |ctx| ... } declarations check as Result[Unit], accept zero or one immutable TestContext parameter, and register without execution. The parameter may be `_` or omitted. Without an effect clause a test is unrestricted. A test file is shaped like a module: its top level may hold only use, const, let, type, enum, error, proc, pure, stream, test and export declarations, and commands, var, assignment, control flow, assert, defer and exit are rejected (check.test-top-level). Test names share the top-level namespace, so a clash with another declaration is an error, but a test is not callable, exportable (check.test-export) or nestable (parse.test-nested), and importing or running a file never executes its tests. The native-tests feature enables declarations and test-only host helpers.",
        ),
        "command-interpolation" => (
            "Defines explicit command and argv interpolation.",
            "Interpolated values remain typed argv boundaries; XSH does not perform implicit shell evaluation or word splitting. Compound process words retain interpolated Path bytes, including native non-UTF-8 names, without changing argument boundaries.",
        ),
        "path-literals" => (
            "Defines typed path literals.",
            "Formatted Path literals append Path fragments as native bytes and other displayable fragments as UTF-8. Concatenation does not join, normalize, access, or confine paths. NUL is rejected. F-strings, print, and explicit .display() remain human text.",
        ),
        "glob-literals" => (
            "Defines filesystem glob literals.",
            "Glob expansion is an explicit filesystem operation with deterministic path values rather than shell word splitting.",
        ),
        "pattern-conditionals" => (
            "Selects branches and loop iterations with literal patterns.",
            "`if let Pattern = subject` evaluates the subject once; `while let Pattern = subject` reevaluates it once per check, including after continue. Ordinary constructor, record, literal, type, facet, and sequence patterns retain their matching rules. Successful captures are immutable and atomic branch or iteration locals; mismatch selects the else branch or ends the loop without unwrapping Result or Optional values. Explicit propagation and lexical control targets retain their meaning. Irrefutable binding conditions are rejected. Value-producing if-let requires an else and compatible branch values. Pattern scopes clean temporary resources and captures on every exit. `lint.pattern-conditional` preserves meaningful complements, guards, and comments.",
        ),
        "pattern-tests" => (
            "Tests a value against a non-binding pattern.",
            "`value is Pattern` evaluates the subject once and returns Bool without unwrapping or propagating a Result. RHS names resolve to types, nominal error facets, or constructors; unknown and ambiguous names are rejected. Constructor and record payloads may contain wildcards, literals, and nested non-binding patterns. Binding patterns and RHS alternation are rejected. Type tests retain the dynamic subject boundary; stable immutable subjects narrow the selected true branch. Use `!(value is Pattern)` for negation and `or` between complete tests. `is` shares equality precedence. `lint.boolean-pattern-test` safely replaces trivial boolean matches only when their complement, evaluation count, and comment retention are proved.",
        ),
        "display-strings" => (
            "Defines display-string interpolation.",
            "Display strings are presentation text: they interpolate with `{expr}` and do not become command argv or filesystem paths implicitly. `{{` and `}}` write literal braces, `{expr:>N}`, `{expr:<N}`, and `{expr:0N}` pad to a width, and `$` is ordinary text except that `${` and `$name` naming an in-scope binding are errors. Ordinary expression string literals never interpolate, so `$name` and `{name}` inside `\"...\"` are literal text; `lint.dollar-in-expression-string` and `lint.missing-f-prefix` warn when they name an in-scope binding, and raw strings keep `$` literal.",
        ),
        "print" => {
            return reference_doc_full(
                "Prints values to standard output.",
                "`print` writes its arguments separated by a single space and appends a newline to stdout; `eprint` does the same on stderr. `--flush` is recognized only as the first argument and writes to the inherited stream immediately instead of the captured script-output buffer. Both return Unit and require no declared effect. Accepted values are human-facing scalars: Str, Int, Bool, and Path; Path uses display conversion without canonicalizing. Command-word position interpolates with `$name` or `${expr}`, while expression string literals such as `\"$name\"` never interpolate; use `f\"{expr}\"` for expression-string interpolation.",
                &["language", "print", "output", "builtin"],
                "print [--flush] ARG...",
                &[],
            );
        }
        "exit" => {
            return reference_doc_full(
                "Terminates the script with an explicit exit status.",
                "`exit STATUS` is a deliberate process exit, not Result error propagation: it produces the requested status, an Int from 0 to 255, without a runtime traceback on stderr, and `try` does not capture it. Deferred cleanup runs while the script unwinds. The statement never completes, so a block that ends with it leaves its continuation, and it accepts a postfix `when` or `unless`. `exit` is a contextual word that begins the statement where a command would be read.",
                &["language", "exit", "exit-status", "validation", "statement"],
                "exit STATUS",
                &[],
            );
        }
        "fail" => {
            return reference_doc_full(
                "Returns an error that carries a message from the enclosing function.",
                "`fail MESSAGE` means `return Err(error.failure(MESSAGE))`: it leaves the function, not an enclosing `try`, runs deferred cleanup, ends its block like `return`, and accepts a postfix `when` or `unless`. The message is a Str and the error a plain Error, so the function returns a Result whose error type is Error. In a function that declares an error family, `fail .Variant(...)` means `return Err(.Variant(...))`; the variant comes only from the declared return type. `because CAUSE` after either form adds `cause: CAUSE` to the `Err`, keeping the replaced error as the cause. `fail` is a contextual word that begins the statement where a command would be read, and `because` is a word only after its first operand.",
                &["language", "fail", "error", "result", "cause", "statement"],
                "fail MESSAGE|.Variant(...) [because CAUSE]",
                &[],
            );
        }
        _ => panic!("missing core-language documentation for {item}"),
    };
    reference_doc(summary, contract, &["language", item])
}

fn language_reference(id: String, doc: ReferenceDoc) -> LanguageReference {
    LanguageReference {
        id: id.clone(),
        docs: ApiDocs {
            summary: doc.summary,
            contract: doc.contract,
            example: crate::examples::source(&format!("language.{id}")),
            tags: doc.tags,
        },
        signature: doc.signature,
        effects: doc.effects,
    }
}
