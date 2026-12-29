##! Typed Git operations, for programs that read or maintain repositories. They run the git
##! executable's plumbing commands and read only its machine formats.
##!
##! Each call names its repository. Inherited variables that would select another one, such as
##! GIT_DIR, are removed first; Git's configuration variables still apply. Git never prompts, reads
##! nothing from the caller's standard input and does not fetch what a partial clone lacks unless
##! asked to. A stream of more than 16 MiB from Git is an error, as for any captured command.
##! `untrusted` differs in its environment and limits, for repositories that others can write to.
##!
##! A name that is not UTF-8 is never dropped: a listing returns it apart from the others, as bytes.

## What Git refused, or what it printed that cannot be right.
export error GitError =
  Failed(message: Str, code: Int) |
  Missing(message: Str, object: Str) |
  Malformed |
  InvalidObject(message: Str, object: Str)

## What a tree entry names. A regular file is a blob, executable or not.
export enum Kind { Blob, Symlink, Gitlink }

## One entry of a recursive tree listing.
export type TreeEntry = {path: Str, object_id: Str, kind: Kind, executable: Bool}

## A recursive tree listing in path order, and the names in it that are not UTF-8.
export type Tree = {entries: List[TreeEntry], undecodable: List[Bytes]}

## Paths that Git listed, and those among them that are not UTF-8.
export type Names = {paths: List[Str], undecodable: List[Bytes]}

## A working tree of a repository. The branch is a full ref name, null when HEAD is detached or the
## repository is bare; head is null in a bare repository. Locked and prunable hold Git's reason, which
## can be empty, and are null for a working tree that is not.
export type Worktree = {
  path: Path,
  head: Str?,
  branch: Str?,
  detached: Bool,
  bare: Bool,
  locked: Str?,
  prunable: Str?,
}

const OBJECT_ID = rx"^(?:[0-9a-f]{40}|[0-9a-f]{64})$"
const DIGITS = rx"^[0-9]+$"
const LOCAL = ["GIT_TERMINAL_PROMPT=0", "GIT_NO_LAZY_FETCH=1", "GIT_OPTIONAL_LOCKS=0"]
# Git allocates an object as a whole, by the size that the object claims, so a small pack can ask for any
# amount. One allocation is limited everywhere, the address space only where process.capture can.
const UNTRUSTED_ADDRESS_SPACE = 4GiB
const UNTRUSTED_OUTPUT = 64MiB
const UNTRUSTED_VARIABLES = [
  @LOCAL,
  "LC_ALL=C",
  "GIT_ALLOC_LIMIT=128m",
  "GIT_CONFIG_NOSYSTEM=1",
  "GIT_CONFIG_GLOBAL=/dev/null",
]
const UNTRUSTED_SETTINGS = [
  "-c",
  "core.fsmonitor=false",
  "-c",
  "fetch.fsckObjects=true",
  "-c",
  "pack.threads=1",
  "-c",
  "core.deltaBaseCacheLimit=16m",
  "-c",
  "gc.auto=0",
  "-c",
  "maintenance.auto=false",
]
const ANOTHER_REPOSITORY = [
  "-u",
  "GIT_DIR",
  "-u",
  "GIT_WORK_TREE",
  "-u",
  "GIT_COMMON_DIR",
  "-u",
  "GIT_INDEX_FILE",
  "-u",
  "GIT_OBJECT_DIRECTORY",
  "-u",
  "GIT_ALTERNATE_OBJECT_DIRECTORIES",
  "-u",
  "GIT_NAMESPACE",
  "-u",
  "GIT_SHALLOW_FILE",
  "-u",
  "GIT_GRAFT_FILE",
  "-u",
  "GIT_REPLACE_REF_BASE",
  "-u",
  "GIT_PREFIX",
]

type Ended = {status: Status, stdout: Bytes, stderr: Bytes}

pure refused(what: Str, ended: Ended) -> GitError {
  let complaint = ended.stderr.decode_lossy().trim()
  let said = if complaint == "" { ended.stdout.decode_lossy().trim() } else { complaint }
  let code = if ended.status.signaled() {
    0 - (ended.status.signal_number() ?? 0)
  } else {
    ended.status.exit_code() ?? 1
  }
  GitError.Failed(f"{what}: {if said == "" { f"exit {code}" } else { said }}", code:)
}

pure failed(command: Str, ended: Ended) -> GitError { refused(f"git {command} failed", ended) }

proc ran(
  root: Path,
  args: List[Str],
  variables: List[Str],
  input: Bytes,
  timeout: Duration,
) [process, error] -> Result[Ended, Error] {
  let out = run.capture --bytes --timeout=timeout /usr/bin/env @ANOTHER_REPOSITORY @variables git -C $root @args < $input
  Ok(Ended(...out))
}

proc local(root: Path, args: List[Str], input = b"") [process, error] -> Result[Bytes, Error] {
  let ended = ran(root, ["-c", "core.fsmonitor=false", @args], LOCAL, input, 120s)?
  return Err(failed(args[0], ended)) unless ended.status.ok
  Ok(ended.stdout)
}

## Run Git in a repository and return what it printed. Variables are NAME=VALUE words for Git alone,
## and can select an index or an object directory.
export proc output(
  root: Path,
  args: List[Str],
  variables: List[Str] = [],
  input = b"",
) [process, error] -> Result[Bytes, Error] {
  let ended = ran(root, args, ["GIT_TERMINAL_PROMPT=0", @variables], input, 120s)?
  return Err(failed(args[..2].join(" "), ended)) unless ended.status.ok
  Ok(ended.stdout)
}

## Run Git in a repository and return what it printed, which has to be UTF-8.
export proc text(
  root: Path,
  args: List[Str],
  variables: List[Str] = [],
  input = b"",
) [process, error] -> Result[Str, Error] {
  output(root, args, variables, input)?.utf8()
}

## Run Git in a repository that others can write to, and return what it printed. Git gets PATH, HOME and
## the given NAME=VALUE variables from the caller and nothing else, reads no settings of the user or the
## system unless a variable names them, and may print 64 MiB. One allocation is limited to 128 MiB and, on
## Linux, the address space of each process to 4 GiB. The repository's own settings still apply, so ask
## only for commands that run no hook, filter or other program they can name.
export proc untrusted(
  root: Path,
  args: List[Str],
  variables: List[Str] = [],
  input = b"",
  timeout = 120s,
) [env, process, error] -> Result[Bytes, Error] {
  var environment: Map[Bytes] = {}
  for name in ["PATH", "HOME"] {
    if let Ok(value) = env.get(name) { environment[name] = bytes.from_text(value) }
  }

  for variable in [@UNTRUSTED_VARIABLES, @variables] {
    let words = variable.split("=", 1)
    return Err(GitError.Malformed(f"not a NAME=VALUE variable: {variable}")) unless words.len() == 2
    environment[words[0]] = bytes.from_text(words[1])
  }

  let command = process.command_argv(
    "git",
    ["git", @UNTRUSTED_SETTINGS, @args],
    cwd: root,
    env: environment,
    env_clear: true,
    stdin: input,
    timeout:,
  )
  let address_space: Int? = if system.uname()?.sysname == "Linux" { UNTRUSTED_ADDRESS_SPACE } else { null }
  let ended = Ended(...process.capture(command, max_output: UNTRUSTED_OUTPUT, address_space:)?)
  return Err(failed(args[..2].join(" "), ended)) unless ended.status.ok
  Ok(ended.stdout)
}

## The full ID of the commit that a revision names.
export proc commit_id(root: Path, revision: Str) [process, error] -> Result[Str, Error] {
  let args = ["rev-parse", "--verify", "--end-of-options", revision + "^{commit}"]
  let ended = ran(root, args, LOCAL, b"", 120s)?
  return Err(refused(f"git cannot resolve {revision} to a commit", ended)) unless ended.status.ok
  let id = ended.stdout.decode_lossy().trim()
  return Err(GitError.Malformed("git returned an invalid object id")) unless OBJECT_ID.matches(id)
  Ok(id)
}

## Whether a commit is another one or an ancestor of it.
export proc is_ancestor(root: Path, older: Str, newer: Str) [process, error] -> Result[Bool, Error] {
  let args = ["merge-base", "--is-ancestor", "--end-of-options", older, newer]
  let ended = ran(root, args, LOCAL, b"", 120s)?
  return Ok(false) when ended.status.exited_with(1)
  return Err(failed("merge-base", ended)) unless ended.status.ok
  Ok(true)
}

pure records(data: Bytes) -> Result[List[Bytes], Error] {
  return Ok([]) when data.is_empty()
  let found = data.split(b"\0")
  return Err(GitError.Malformed("git returned a truncated listing")) unless found[-1].is_empty()
  Ok(found[..-1])
}

pure path_key(entry: TreeEntry) -> Str { entry.path }

pure parse_tree(data: Bytes) -> Result[Tree, Error] {
  var undecodable = []
  var entries: List[TreeEntry] = []
  for record in records(data)? {
    guard let tab = record.find(b"\t") else {
      return Err(GitError.Malformed("git ls-tree returned a record without a path"))
    }
    let fields = record[..tab].decode_lossy().split(" ")
    return Err(GitError.Malformed("git ls-tree returned invalid metadata")) unless fields.len() == 3
    return Err(GitError.Malformed("git ls-tree returned an invalid object id")) unless OBJECT_ID.matches(fields[2])
    let kind: Kind = match fields[0] {
      "100644" | "100755" | "100664" => .Blob,
      "120000" => .Symlink,
      "160000" => .Gitlink,
      else => { return Err(GitError.Malformed(f"git ls-tree returned an unknown mode {fields[0]}")) },
    }
    if let Ok(path) = record[tab + 1..].utf8() {
      entries += [TreeEntry(path:, object_id: fields[2], kind:, executable: fields[0] == "100755")]
    } else {
      undecodable += [record[tab + 1..]]
    }
  }

  Ok(Tree(entries: entries |> sort-by(path_key) |> collect(), undecodable:))
}

pure checked_ids(ids: List[Str]) -> Result[List[Str], Error] {
  for id in ids {
    return Err(GitError.InvalidObject(f"invalid Git object id: {json.encode(id)?}", object: id)) unless OBJECT_ID.matches(
      id,
    )
  }

  Ok(ids.to_set() |> sort |> collect())
}

pure lines(ids: List[Str]) -> Bytes { bytes.from_text([id + "\n" for id in ids].join("")) }

## Every file, symlink and gitlink in the tree of a commit or tree ID, without reading the working tree.
export proc tree(root: Path, object_id: Str) [process, error] -> Result[Tree, Error] {
  let _ = checked_ids([object_id])?
  parse_tree(local(root, ["ls-tree", "-r", "-z", "--full-tree", object_id])?)
}

pure header(data: Bytes, id: Str) -> Result[Int?, Error] {
  let shown = data.decode_lossy()
  let fields = shown.split(" ")
  return Ok(null) when fields == [id, "missing"]
  return Err(GitError.Malformed(f"git cat-file returned an unexpected header: {shown}")) unless fields.len() == 3 and fields[0] == id and fields[1] == "blob"
  return Err(GitError.Malformed(f"git cat-file returned an invalid size: {shown}")) unless DIGITS.matches(fields[2])
  Ok(fields[2] as Int)
}

pure parse_blobs(data: Bytes, ids: List[Str]) -> Result[Map[Bytes], Error] {
  var contents: Map[Bytes] = {}
  var at = 0
  for id in ids {
    guard let newline = data.find(b"\n", start: at) else {
      return Err(GitError.Malformed("git cat-file returned a truncated header"))
    }
    guard let size = header(data[at..newline], id)? else {
      return Err(GitError.Missing(f"missing Git object: {id}", object: id))
    }
    let start = newline + 1
    return Err(GitError.Malformed(f"git cat-file returned a truncated object: {id}")) when size >= data.len() - start
    let end = start + size
    return Err(GitError.Malformed(f"git cat-file returned a malformed object: {id}")) unless data.byte_at(end) == 10
    contents[id] = data[start..end]
    at = end + 1
  }

  return Err(GitError.Malformed("git cat-file returned more than was asked for")) unless at == data.len()
  Ok(contents)
}

pure parse_sizes(data: Bytes, ids: List[Str]) -> Result[Map[Int], Error] {
  let found = data.split(b"\n")
  return Err(GitError.Malformed("git cat-file returned a truncated size listing")) unless found.len() == ids.len() + 1
  var sizes: Map[Int] = {}
  for index, id in ids {
    if let size = header(found[index], id)? { sizes[id] = size }
  }

  Ok(sizes)
}

## The contents of blobs by ID, all from one Git process. An object the repository lacks is GitError.Missing.
export proc read_blobs(root: Path, object_ids: List[Str]) [process, error] -> Result[Map[Bytes], Error] {
  let ids = checked_ids(object_ids)?
  return Ok({}) when ids.is_empty()
  parse_blobs(local(root, ["cat-file", "--batch"], input: lines(ids))?, ids)
}

## The sizes of blobs by ID, all from one Git process. An object the repository lacks has no entry.
export proc blob_sizes(root: Path, object_ids: List[Str]) [process, error] -> Result[Map[Int], Error] {
  let ids = checked_ids(object_ids)?
  return Ok({}) when ids.is_empty()
  parse_sizes(local(root, ["cat-file", "--batch-check"], input: lines(ids))?, ids)
}

## Fetch blobs that a partial clone left on origin, in one request that changes no ref. False when Git
## reports that the fetch failed; Git that cannot run or takes over five minutes is an error.
export proc fetch_blobs(root: Path, object_ids: List[Str]) [process, error] -> Result[Bool, Error] {
  let ids = checked_ids(object_ids)?
  return Ok(true) when ids.is_empty()
  let args = [
    "fetch",
    "--quiet",
    "--no-tags",
    "--no-write-fetch-head",
    "--no-auto-gc",
    "--filter=blob:none",
    "--stdin",
    "origin",
  ]
  Ok(ran(root, args, ["GIT_TERMINAL_PROMPT=0"], lines(ids), 300s)?.status.ok)
}

## The names that git ls-files prints for these arguments, such as pathspecs after "--". All of them
## are relative to the root.
export proc files(root: Path, args: List[Str] = []) [process, error] -> Result[Names, Error] {
  var paths = []
  var undecodable = []
  for record in records(local(root, ["ls-files", "-z", @args])?)? {
    if let Ok(path) = record.utf8() { paths += [path] } else { undecodable += [record] }
  }

  Ok(Names(paths:, undecodable:))
}

pure parse_worktrees(data: Bytes) -> Result[List[Worktree], Error] {
  var current: Worktree? = null
  let found: List[Worktree] = collect {
    for field in records(data)? {
      if field.is_empty() {
        if let done = current { yield done }
        current = null
        continue
      }

      let space = field.find(b" ") ?? field.len()
      let name = field[..space].decode_lossy()
      let value = if space == field.len() { b"" } else { field[space + 1..] }
      if name == "worktree" {
        current = Worktree(
          path: value as Path,
          head: null,
          branch: null,
          detached: false,
          bare: false,
          locked: null,
          prunable: null,
        )
        continue
      }

      guard let known = current else {
        return Err(GitError.Malformed("git worktree returned a field without a worktree"))
      }
      current = match name {
        "HEAD" => {...known, head: value.decode_lossy()},
        "branch" => {...known, branch: value.decode_lossy()},
        "detached" => {...known, detached: true},
        "bare" => {...known, bare: true},
        "locked" => {...known, locked: value.decode_lossy()},
        "prunable" => {...known, prunable: value.decode_lossy()},
        else => known,
      }
    }
  }
  return Err(GitError.Malformed("git worktree returned a truncated listing")) when current != null
  Ok(found)
}

## The working trees registered with a repository, the main one first.
export proc worktrees(root: Path) [process, error] -> Result[List[Worktree], Error] {
  parse_worktrees(local(root, ["worktree", "list", "--porcelain", "-z"])?)
}
