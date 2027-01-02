mod checkout;

use super::{CoverageCollector, TestCase, TestOptions, TestOutcome, TestOutcomeKind, read_manifest, write_test_error};
use crate::xsht::cli::{lexical_normalize, sha256_reader};
use checkout::Checkout;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use xsh::frontend::syntax::node::Effect;

#[derive(Clone)]
pub(super) struct Inputs {
    imports: Arc<Vec<String>>,
    filesystem: bool,
    opaque: Option<&'static str>,
}

impl Inputs {
    pub(super) fn needs_trace(&self) -> bool {
        self.opaque.is_none()
    }

    pub(super) fn new(imports: Arc<Vec<String>>, effects: Option<&[Effect]>) -> Self {
        let opaque = match effects {
            None => Some("unknown effects"),
            Some(effects) => effects.iter().find_map(|effect| match effect {
                Effect::Error | Effect::Fs => None,
                Effect::Process => Some("unobserved child inputs"),
                Effect::Env => Some("environment"),
                Effect::Net => Some("network"),
                Effect::Io => Some("external I/O"),
                Effect::Time => Some("clock"),
            }),
        };
        Self { imports, filesystem: effects.is_some_and(|list| list.contains(&Effect::Fs)), opaque }
    }
}

pub(super) fn validate(options: &TestOptions) -> Result<(), String> {
    if options.affected.is_none() && (options.shadow || options.explain
        || options.affected_since.is_some() || options.impact_json.is_some())
    {
        return Err("impact analysis options require `--affected PATH`".into());
    }
    if options.record_impact.is_none() && options.affected.is_none() { return Ok(()); }
    if options.record_impact.is_some() && (options.affected.is_some() || options.isolate_files) {
        return Err("`--record-impact` cannot combine with `--affected` or `--isolate-files`".into());
    }
    if options.exact || !options.exact_ids.is_empty() || options.exact_ids_file.is_some()
        || options.list || options.list_json || options.fail_fast
    {
        return Err("impact analysis requires a complete suite without exact selection, listing or fail-fast".into());
    }
    let mut targets = BTreeSet::new();
    for path in [options.record_impact.as_deref(), options.affected.as_deref(),
        options.impact_json.as_deref(), options.events_jsonl.as_deref(), options.coverage_json_out.as_deref().map(Path::new)]
        .into_iter().flatten()
    {
        let absolute = std::path::absolute(path).map_err(|error| error.to_string())?;
        let key = fs::canonicalize(path).unwrap_or_else(|_| {
            match (absolute.parent().and_then(|p| p.canonicalize().ok()), absolute.file_name()) {
                (Some(dir), Some(name)) => dir.join(name),
                _ => lexical_normalize(&absolute),
            }
        });
        if !targets.insert(key) { return Err("impact, coverage and event paths must be distinct".into()); }
    }
    Ok(())
}

#[derive(PartialEq, Eq, deser::Serialize, deser::Deserialize)]
enum Observation {
    Source,
    Absent,
    File {
        device: u64, inode: u64, mode: u32, size: u64,
        accessed: i64, accessed_ns: i64,
        modified: i64, modified_ns: i64, changed: i64, changed_ns: i64,
    },
}

impl From<&xsh::execution::evaluator::ImpactPathState> for Observation {
    fn from(state: &xsh::execution::evaluator::ImpactPathState) -> Self {
        use xsh::execution::evaluator::ImpactPathState;
        match *state {
            ImpactPathState::Absent => Self::Absent,
            ImpactPathState::File { device, inode, mode, size, accessed, accessed_ns, modified, modified_ns, changed, changed_ns } =>
                Self::File { device, inode, mode, size, accessed, accessed_ns, modified, modified_ns, changed, changed_ns },
        }
    }
}

impl Observation {
    // Git does not track read permissions or timestamps and may ignore executable bits.
    fn filesystem(root: &Path, name: &str) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        if name.is_empty() || !Path::new(name).components().all(|p| matches!(p, Component::Normal(_))) {
            return None;
        }
        let path = root.join(name);
        if path.ancestors().skip(1).take_while(|p| *p != root).any(Path::is_symlink) {
            return None;
        }
        match fs::symlink_metadata(path) {
            Ok(m) if m.is_file() => Some(Self::File {
                device: m.dev(), inode: m.ino(), mode: m.mode(), size: m.len(),
                accessed: m.atime(), accessed_ns: m.atime_nsec(),
                modified: m.mtime(), modified_ns: m.mtime_nsec(), changed: m.ctime(), changed_ns: m.ctime_nsec(),
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Self::Absent),
            _ => None,
        }
    }

    fn unchanged(&self, root: &Path, name: &str) -> bool {
        matches!(self, Self::Source) || Self::filesystem(root, name).as_ref() == Some(self)
    }
}

#[derive(deser::Serialize, deser::Deserialize)]
struct Entry {
    id: String,
    sources: Vec<String>,
    observed: BTreeMap<String, Observation>,
    always: Option<String>,
}

#[derive(deser::Serialize, deser::Deserialize)]
struct Index {
    schema: u32,
    revision: String,
    checkout: String,
    project: String,
    filters: Vec<String>,
    runner: String,
    force_frames: bool,
    tests: Vec<Entry>,
}

#[derive(Clone, Copy, PartialEq, Eq, deser::Serialize)]
enum SelectionMode {
    #[deser(rename = "affected")]
    Affected,
    #[deser(rename = "shadow")]
    Shadow,
}

#[derive(Default, deser::Serialize)]
pub(super) struct Phases {
    pub(super) discovery_us: u64,
    pub(super) load_us: u64,
    pub(super) check_prepare_us: u64,
    pub(super) check_worker_us: u64,
    pub(super) prepare_worker_us: u64,
    pub(super) execution_us: u64,
    pub(super) elapsed_us: u64,
}

#[derive(deser::Serialize)]
struct Report {
    schema: u32,
    mode: SelectionMode,
    selected_ids: Vec<String>,
    omitted_ids: Vec<String>,
    missed_failures: Vec<String>,
    fallback: Option<String>,
    selected_us: u64,
    total_us: u64,
    selection_us: u64,
    recheck_us: u64,
    phases: Phases,
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let path = path.strip_prefix(root).ok()?;
    if path.components().any(|part| !matches!(part, Component::Normal(_))) { return None; }
    path.to_str().map(str::to_owned)
}

fn runner() -> Result<String, String> {
    let path = if cfg!(target_os = "linux") { PathBuf::from("/proc/self/exe") }
        else { std::env::current_exe().map_err(|error| error.to_string())? };
    fs::File::open(path).and_then(sha256_reader).map_err(|error| format!("cannot identify xsht: {error}"))
}

fn inventory(repo: &Checkout, cases: &[TestCase], options: &TestOptions) -> Result<Index, String> {
    let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
    let project = relative(&repo.root, &cwd).ok_or("unsupported project path")?;
    let checkout = sha256_reader(repo.root.as_os_str().as_encoded_bytes()).map_err(|error| error.to_string())?;
    let mut tests = Vec::with_capacity(cases.len());
    let mut resolved = BTreeMap::<&str, String>::new();
    for case in cases {
        let inputs = match case {
            TestCase::Native(native) => &native.inputs,
            TestCase::Listed { inputs, .. } => inputs,
            TestCase::Invalid { id, message, .. } => return Err(format!("invalid module {id}: {message}")),
        }.as_ref().ok_or("missing discovery evidence")?;
        let mut sources = BTreeSet::new();
        for source in std::iter::once(case.file()).chain(inputs.imports.iter().map(String::as_str)) {
            if let Some(name) = resolved.get(source) {
                sources.insert(name.clone());
                continue;
            }
            let path = cwd.join(source);
            let normalized = lexical_normalize(&path);
            if source.contains('\u{fffd}') || path.canonicalize().ok().as_deref() != Some(&normalized) {
                return Err(format!("unresolved or aliased source for {}", case.id()));
            }
            let name = relative(&repo.root, &normalized).ok_or("non-project source")?;
            resolved.insert(source, name.clone());
            sources.insert(name);
        }
        tests.push(Entry {
            id: case.id().to_owned(),
            sources: sources.into_iter().collect(),
            observed: BTreeMap::new(),
            always: inputs.opaque.or(inputs.filesystem.then_some("unobserved filesystem")).map(String::from),
        });
    }
    Ok(Index { schema: 3, revision: repo.revision.clone(), checkout, project, filters: options.filters.clone(), runner: runner()?,
        force_frames: options.force_frames, tests })
}

fn write(path: &Path, contents: &str) -> Result<(), String> {
    let publish = || -> std::io::Result<()> {
        let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        temp.write_all(contents.as_bytes())?;
        if xsh::process::cancellation_requested_signal().is_some() {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        temp.persist(path)?;
        Ok(())
    };
    publish().map_err(|error| format!("cannot publish {}: {error}", path.display()))
}

fn digest(text: &str) -> Result<String, String> {
    sha256_reader(text.as_bytes()).map_err(|error| error.to_string())
}

impl Index {
    fn publish(&self, path: &Path) -> Result<(), String> {
        let body = deser_json::to_string(self).map_err(|err| err.to_string())?;
        let contents = format!("{}\n{body}", digest(&body)?);
        if contents.len() as u64 > super::EXACT_IDS_FILE_MAX_BYTES {
            return Err("impact index exceeds 16 MiB".into());
        }
        write(path, &contents)
    }

    fn load(path: &Path) -> Result<Self, String> {
        let bytes = read_manifest(path, "impact index")?;
        let (checksum, body) = bytes.split_once('\n').ok_or("malformed impact index")?;
        if checksum != digest(body)? { return Err("impact index checksum mismatch".into()); }
        let index: Self = deser_json::from_str(body).map_err(|_| "invalid impact data")?;
        if index.schema != 3 { return Err("unsupported impact index".into()); }
        Ok(index)
    }
}

fn full_required(path: &Path) -> bool {
    path.starts_with(".github") || path.file_name().and_then(|name| name.to_str()).is_none_or(|name|
        matches!(name, "xsht-config.ini" | "Makefile" | ".gitignore" | ".ignore" | ".fdignore"
            | ".gitattributes" | "Cargo.toml" | "Dockerfile" | "rust-toolchain.toml")
        || name.ends_with(".lock") || name.ends_with("-lock.json"))
}

struct Snapshot {
    repo: Checkout,
    base: String,
    changes: checkout::Changes,
    omitted_inputs: BTreeMap<String, Observation>,
}

fn select(path: &Path, cases: &[TestCase], options: &TestOptions) -> Result<(BTreeMap<String, String>, Snapshot), String> {
    let saved = Index::load(path)?;
    let repo = checkout::current()?;
    let current = inventory(&repo, cases, options)?;
    if saved.checkout != current.checkout || saved.project != current.project
        || saved.runner != current.runner || saved.force_frames != current.force_frames {
        return Err("runner or project changed".into());
    }
    if saved.filters != current.filters || saved.tests.len() != current.tests.len() {
        return Err("test inventory changed".into());
    }
    let checkout::Changes { paths: changed, tracked } = repo.changes(&saved.revision, options.affected_since.as_deref())?;
    if changed.is_empty() { return Err("no observed changes".into()); }
    if changed.iter().any(|path| full_required(path)) { return Err("global inputs changed".into()); }
    let mut unexplained = changed.clone();
    let mut omitted_inputs = BTreeMap::new();
    let mut selected = BTreeMap::new();
    for (prior, now) in saved.tests.into_iter().zip(current.tests) {
        if prior.id != now.id || prior.sources != now.sources {
            return Err("test inventory or import resolution changed".into());
        }
        let mut reason = prior.always;
        for source in &prior.sources {
            if changed.contains(Path::new(source)) {
                unexplained.remove(Path::new(source));
                reason.get_or_insert_with(|| format!("source {source}"));
            }
        }
        for (input, observation) in &prior.observed {
            if reason.is_none() && !observation.unchanged(&repo.root, input) {
                reason = Some(format!("filesystem input {input} changed"));
            }
            for path in &changed {
                if path.starts_with(input) || Path::new(input).starts_with(path) {
                    unexplained.remove(path);
                    reason.get_or_insert_with(|| format!("observed input {input}"));
                }
            }
        }
        if let Some(reason) = reason {
            selected.insert(prior.id, reason);
        } else {
            omitted_inputs.extend(prior.observed.into_iter().filter(|(_, state)| *state != Observation::Source));
        }
    }
    if !unexplained.is_empty() { return Err("unattributed changed paths".into()); }
    if selected.is_empty() { return Err("no affected tests".into()); }
    Ok((selected, Snapshot {
        repo, base: saved.revision, changes: checkout::Changes { paths: changed, tracked }, omitted_inputs,
    }))
}

pub(super) struct Run(Mode);

enum Mode {
    Record { repo: Checkout, index: Index },
    Compare(Report, Option<Snapshot>),
}

pub(super) fn start(options: &TestOptions, cases: &mut Vec<TestCase>) -> Result<Option<Run>, String> {
    if options.record_impact.is_none() && options.affected.is_none() { return Ok(None); }
    if cases.is_empty() { return Err("no native tests for impact analysis".into()); }
    for filter in &options.filters {
        if !cases.iter().any(|case| case.file().contains(filter))
            || cases.iter().any(|case| case.id().contains(filter) && !case.file().contains(filter))
        {
            return Err("impact filters must match whole test files".into());
        }
    }
    if let Some(path) = &options.affected {
        let timer = Instant::now();
        if let Some(report) = &options.impact_json {
            match fs::symlink_metadata(report) {
                Ok(meta) if meta.is_file() => fs::remove_file(report)
                    .map_err(|error| format!("cannot clear {}: {error}", report.display()))?,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err(format!("invalid impact report path: {}", report.display())),
            }
        }
        let (selected, snapshot, fallback) = match select(path, cases, options) {
            Ok((selected, snapshot)) => (selected, Some(snapshot), None),
            Err(error) if xsh::process::cancellation_requested_signal().is_some() => return Err(error),
            Err(error) => (BTreeMap::new(), None, Some(error)),
        };
        let mut selected_ids = Vec::new();
        let mut omitted_ids = Vec::new();
        cases.retain(|case| {
            let id = case.id();
            let reason = fallback.as_ref().or_else(|| selected.get(id));
            if reason.is_some() { selected_ids.push(id.to_owned()); }
            else { omitted_ids.push(id.to_owned()); }
            if options.explain {
                let why = reason.map(String::as_str).unwrap_or("unchanged");
                let action = if reason.is_none() { "omit" } else { "select" };
                write_test_error(&format!("xsht: {action} {id}: {why}\n"));
            }
            options.shadow || reason.is_some()
        });
        let (mode, label) = if options.shadow { (SelectionMode::Shadow, "shadow") } else { (SelectionMode::Affected, "affected") };
        write_test_error(&format!("xsht: {label} selects {} tests, omits {}{}\n", selected_ids.len(), omitted_ids.len(),
            fallback.as_deref().map_or(String::new(), |reason| format!(" (full run: {reason})"))));
        Ok(Some(Run(Mode::Compare(Report {
            schema: 1, mode, selected_ids, omitted_ids, missed_failures: Vec::new(), fallback,
            selected_us: 0, total_us: 0, selection_us: timer.elapsed().as_micros() as u64,
            recheck_us: 0, phases: Phases::default(),
        }, snapshot))))
    } else {
        let repo = checkout::current()?;
        if !repo.changes(&repo.revision, None)?.paths.is_empty() {
            return Err("recording test impact needs a clean Git checkout".into());
        }
        let index = inventory(&repo, cases, options)?;
        Ok(Some(Run(Mode::Record { repo, index })))
    }
}

impl Run {
    pub(super) fn recheck(&mut self, coverage: Option<&CoverageCollector>) -> Result<(), String> {
        if let Mode::Record { repo, index } = &mut self.0 {
            let sources = coverage.ok_or("missing test coverage")?.impact_sources();
            let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
            let snapshot = repo.changes(&repo.revision, None)?;
            if !snapshot.paths.is_empty() {
                return Err("workspace changed during recording".into());
            }
            for test in &mut index.tests {
                if test.always.is_some() { continue; }
                let Some(Some(paths)) = sources.get(&test.id) else {
                    test.always = Some("incomplete line attribution".into());
                    continue;
                };
                for path in paths {
                    if let Some(source) = relative(&repo.root, &lexical_normalize(&cwd.join(path))) {
                        test.observed.entry(source).or_insert(Observation::Source);
                    } else { test.always = Some("external source".into()); }
                }
                if test.sources.iter().any(|name| !snapshot.tracked.contains(Path::new(name)))
                    || test.observed.iter().any(|(name, state)|
                        (*state != Observation::Absent && !snapshot.tracked.contains(Path::new(name)))
                            || !state.unchanged(&repo.root, name))
                {
                    test.always = Some("unstable or untracked input".into());
                }
            }
        }
        if let Mode::Compare(report, Some(snapshot)) = &mut self.0
            && !report.omitted_ids.is_empty()
        {
            let timer = Instant::now();
            let current = snapshot.repo.changes(&snapshot.base, None)?;
            if current != snapshot.changes
                || snapshot.omitted_inputs.iter().any(|(name, state)| !state.unchanged(&snapshot.repo.root, name))
            {
                return Err("workspace changed during impact selection".into());
            }
            report.recheck_us = timer.elapsed().as_micros() as u64;
            report.selection_us += report.recheck_us;
        }
        Ok(())
    }

    pub(super) fn selected_only(&self) -> bool {
        matches!(&self.0, Mode::Compare(report, _) if report.mode == SelectionMode::Affected && report.fallback.is_none())
    }

    pub(super) fn observe(&mut self, id: &str, outcome: &TestOutcome) {
        match &mut self.0 {
            Mode::Compare(report, _) => {
                let micros = outcome.duration.as_micros() as u64;
                report.total_us += micros;
                if report.selected_ids.binary_search_by(|case| case.as_str().cmp(id)).is_ok() {
                    report.selected_us += micros;
                } else if matches!(outcome.kind, TestOutcomeKind::Failed(_) | TestOutcomeKind::TimedOut { .. }) {
                    report.missed_failures.push(id.to_owned());
                }
            }
            Mode::Record { repo, index } => {
                let Ok(i) = index.tests.binary_search_by(|case| case.id.as_str().cmp(id)) else { return };
                let test = &mut index.tests[i];
                if !matches!(outcome.kind, TestOutcomeKind::Passed) {
                    test.always = Some("test did not pass".into());
                    return;
                }
                let Some(paths) = outcome.coverage_trace.as_ref().and_then(|trace| trace.paths.as_ref()) else {
                    test.always.get_or_insert_with(|| "incomplete host trace".into());
                    return;
                };
                if test.always.as_deref() == Some("unobserved filesystem") && !paths.is_empty() {
                    test.always = None;
                }
                if test.always.is_some() { return; }
                for (path, sampled) in paths {
                    let Some(relative) = relative(&repo.root, path) else {
                        test.always = Some("external input".into());
                        break;
                    };
                    let state = Observation::from(sampled);
                    if Observation::filesystem(&repo.root, &relative).as_ref() != Some(&state) {
                        test.always = Some("unstable filesystem dependency".into());
                        break;
                    }
                    test.observed.insert(relative, state);
                }
            }
        }
    }

    pub(super) fn finish(self, options: &TestOptions, success: bool, phases: Phases) -> Result<(), String> {
        match self.0 {
            Mode::Compare(mut report, _) => {
                report.missed_failures.sort();
                for id in &report.missed_failures {
                    write_test_error(&format!("xsht: shadow selection missed failure {id}\n"));
                }
                if let Some(path) = &options.impact_json {
                    report.phases = phases;
                    write(path, &deser_json::to_string(&report).map_err(|error| error.to_string())?)?;
                }
            }
            Mode::Record { index, .. } if success => {
                index.publish(options.record_impact.as_deref().expect("recording destination"))?;
            }
            Mode::Record { .. } => {}
        }
        Ok(())
    }
}
