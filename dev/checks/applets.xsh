##! Source ratchets over the top-level compatibility applets (`core/*.xsh`).
##!
##! Each ratchet compares what the applet sources hold now with a committed
##! baseline. A new offender fails, a grown one fails, and a baseline entry that
##! no longer matches fails too, so a baseline can only shrink, and it shrinks in
##! the change that removes the offender.
##!
##!     xsh dev/checks/applets.xsh -- ignored-options [--root DIR] [--write-baseline]
##!     xsh dev/checks/applets.xsh -- kernel-reads [--root DIR]

## The baseline of option-record discard buckets, relative to the repository root.
export const IGNORED_OPTIONS_BASELINE = "dev/checks/ignored-options-baseline.json"

## The baseline of applets with direct kernel path literals, relative to the repository root.
export const KERNEL_READS_BASELINE = "dev/checks/kernel-reads-baseline.json"

## One top-level applet source file.
export type Applet = {name: Str, text: Str}
type BucketBaseline = {buckets: Map[Str]}
type KernelBaseline = {applets: Map[Int]}

# An option-record field named like a discard bucket, at the start of a line.
const BUCKET = rx"(?m)^\s*(ignored|unused|compat|noop)[A-Za-z0-9_]*\s*:\s*\{"
const FORM = rx"form:\s*\x22([^\x22]*)\x22"
const KERNEL_PATH = rx"/(?:proc|sys)/"
# How many characters after a bucket's opening brace can hold its `form:`.
const FORM_WINDOW = 400

## The top-level applet sources, sorted by file name.
export proc applet_sources(root: Path) [fs, error] -> Result[List[Applet], Error] {
  let core = fp"{root}/core"
  let names = fs.children(core)? |> where .kind != "dir" and .name.ends_with(".xsh") |> map .name |> sort()
  [Applet(name:, text: fp"{core}/{name}".read_text()?) for name in names]
}

## Discard buckets in the applet sources, as `FILE:BUCKET` mapped to the
## options the bucket's `form:` accepts ("" when it has none).
export pure discard_buckets(applets: List[Applet]) -> Map[Str] {
  var found: Map[Str] = {}
  for source in applets {
    for bucket in BUCKET.find(source.text) {
      let kind = BUCKET.captures(bucket.text)[1]
      let tail = source.text.byte_slice(bucket.end).split("") |> take(FORM_WINDOW) |> collect
      let form = FORM.captures(tail.join(""))
      found[f"{source.name}:{kind}"] = form.get(1) ?? ""
    }
  }
  found
}

pure quoted(words: List[Str]) -> Str {
  let items = [f"'{word}'" for word in words]
  f"[{items.join(", ")}]"
}

## Compares discard buckets with their baseline and returns one problem per difference.
export pure bucket_problems(found: Map[Str], baseline: Map[Str]) -> List[Str] {
  collect {
    for {key, value: form} in found {
      if key not in baseline {
        yield f"new discard bucket {key} accepts `{form}`: implement or reject these options"
      } else if form != baseline[key] {
        let old_words = baseline[key].fields()
        let new_words = form.fields() |> where { |word| word not in old_words } |> collect
        let grew = set.from(new_words).to_list() |> sort()
        if grew.is_empty() {
          yield f"{key} shrank; update {IGNORED_OPTIONS_BASELINE} in this change"
        } else {
          yield f"{key} gained discarded options {quoted(grew)}"
        }
      }
    }
    for {key, ..} in baseline {
      yield f"{key} is gone; remove it from {IGNORED_OPTIONS_BASELINE} in this change" when key not in found
    }
  }
}

proc read_bucket_baseline(root: Path) [fs, error] -> Result[Map[Str]] {
  let file = fp"{root}/{IGNORED_OPTIONS_BASELINE}"
  return {} unless file.exists()
  json.read(file)?.require(BucketBaseline)?.buckets
}

## Ratchet: no compatibility applet may accept and discard options.
##
## An option-record field named like a discard bucket (`ignored`, `unused`,
## `compat`, `noop`) must appear in the baseline with the same options. An
## option that is ignored because ignoring it is itself the compatible behavior
## (GNU documents `cat -u` as ignored) gets a named field and a comment that
## cites the upstream behavior, not a bucket.
export proc ignored_options(root: Path) [fs, error] -> Result[Str, Error] {
  let found = discard_buckets(applet_sources(root)?)
  let problems = bucket_problems(found, read_bucket_baseline(root)?)
  guard problems.is_empty() else { fail problems.join("\n") }
  f"ignored-options ratchet: {found.len()} legacy buckets remain, none new"
}

## Records the current discard buckets as the baseline.
export proc write_ignored_options_baseline(root: Path) [fs, error] {
  let found = discard_buckets(applet_sources(root)?)
  fp"{root}/{IGNORED_OPTIONS_BASELINE}".write(json.encode(BucketBaseline(found), pretty: true)? + "\n")
}

## Direct `/proc/` and `/sys/` literals per applet, keyed by `core/FILE`.
export pure kernel_literals(applets: List[Applet]) -> Map[Int] {
  var found: Map[Int] = {}
  for source in applets {
    let count = KERNEL_PATH.find(source.text).len()
    found[f"core/{source.name}"] = count when count > 0
  }
  found
}

## Compares kernel path literal counts with their baseline and returns one problem per difference.
export pure kernel_problems(found: Map[Int], baseline: Map[Int]) -> List[Str] {
  let name = fp"{KERNEL_READS_BASELINE}".name()
  collect {
    for {key: file, value: count} in found {
      if file not in baseline {
        yield f"{file}: {count} direct /proc or /sys literal(s); use the domain API (or add it to the domain)"
      } else if count > baseline[file] {
        yield f"{file}: direct kernel reads grew from {baseline[file]} to {count}"
      } else if count < baseline[file] {
        yield f"{file}: baseline lists {baseline[file]} but only {count} remain; update {name}"
      }
    }
    for {key: file, ..} in baseline {
      yield f"{file}: no direct kernel reads remain; remove it from {name}" when file not in found
    }
  }
}

## Ratchet: compatibility applets read kernel state only through typed domain APIs.
##
## Each kernel ABI (procfs, sysfs, netlink, ioctl) has exactly one typed
## collector or controller, and commands render over it. A `/proc/` or `/sys/`
## path literal in a top-level applet means that the applet grew a private
## reader. Collectors live in native modules and in `core/lib/`, which this
## check does not scan.
export proc kernel_reads(root: Path) [fs, error] -> Result[Str, Error] {
  let file = fp"{root}/{KERNEL_READS_BASELINE}"
  let baseline: Map[Int] = if file.exists() { json.read(file)?.require(KernelBaseline)?.applets } else { {} }
  let found = kernel_literals(applet_sources(root)?)
  let problems = kernel_problems(found, baseline)
  guard problems.is_empty() else { fail ["kernel-reads ratchet failed:", @[f"  {line}" for line in problems]].join("\n") }
  f"kernel-reads ratchet: {found.len()} legacy applet(s) with direct reads, none new"
}

type Options = {ratchet: Str, root: Str, write_baseline: Bool}

proc main(...argv: List[Str]) [fs, error, io] {
  let options: Options = cli.parse(argv, {
    ratchet: {positional: true, form: "ignored-options|kernel-reads"},
    root: {form: "--root PATH", default: "."},
    write_baseline: {form: "--write-baseline", default: false},
  })?
  let root = fp"{options.root}"
  let outcome = match options.ratchet {
    "ignored-options" => {
      if options.write_baseline {
        write_ignored_options_baseline(root)
        return
      }
      ignored_options(root)
    }
    "kernel-reads" => kernel_reads(root)
    else => { eprint "expected ignored-options or kernel-reads"; exit 2 }
  }
  match outcome {
    Ok(summary) => print $summary
    Err(error) => { eprint $error.message; exit 1 }
  }
}
