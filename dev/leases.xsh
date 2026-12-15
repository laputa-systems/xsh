##! The shared native lease of the repository's campaign tools.
##!
##! The lease files live in `.work/consolidation/infra` of the original
##! checkout, so every worktree of one repository shares them. A native run
##! holds `final-performance.lock` shared and `native-suite.lock` exclusive with
##! `flock`. When the owner of a lease cannot
##! prove that a container or process it started is gone, it writes a cleanup
##! marker beside the lease file and the marker text into the lease file. Both
##! stop the next run until a person resolves the cleanup.

## The lease directory, relative to the original checkout.
export const LEASE_DIRECTORY = ".work/consolidation/infra"

## The lease files the campaign tools share.
export const LEASE_NAMES = ["final-performance.lock", "native-suite.lock", "cargo.lock"]

## The first bytes of a lease file whose owner left a cleanup unresolved.
export const UNRESOLVED_PREFIX = "cleanup-unresolved:"

# `flock` reports contention with EWOULDBLOCK, which is EAGAIN on Linux and
# 35 on macOS.
const BUSY_ERRNOS = [11, 35]

# The errnos for which Python's `Path.is_dir` and its relatives answer false
# instead of failing: ENOENT, EBADF, ENOTDIR and ELOOP.
const ABSENT_ERRNOS = [2, 9, 20, 40]

## The kind of the entry at `entry` (`file`, `dir`, `symlink`, ...), following
## a symlink when `follow`, or null when there is none. Unlike `Path.is_dir`,
## a missing entry is an answer, not an error.
export proc entry_kind(entry: Path, follow = false) [fs, error] -> Result[Str?, Error] {
  match fs.stat(entry, follow_symlinks: follow) {
    Ok(info) => Ok(info.kind)
    Err(failure) => {
      return Ok(null) when (failure.errno ?? 0) in ABSENT_ERRNOS
      Err(failure)
    }
  }
}

## Why a lease could not be taken. `Busy` is contention: another run holds a
## lease. `Unsafe` is a state that a person must look at.
export error LeaseError = Busy(message: Str) | Unsafe(message: Str)

## A held native lease. The locks stay held while the owner keeps the value.
export type NativeLease = {native: Path, locks: List[FsLock]}

## The checkout that owns the `.git` directory: `root` itself, or for a linked
## worktree the parent of its common Git directory.
export proc original_root(root: Path) [fs, error] -> Result[Path, Error] {
  let git = fp"{root}/.git"
  return Ok(root.resolve()?) when entry_kind(git, follow: true)? == "dir"

  let marker = git.read_text()?.trim()
  guard marker.starts_with("gitdir: ") else { fail f"invalid worktree marker: {git}" }
  let directory = joined(root, marker["gitdir: ".count_chars()..]).resolve()?
  let common = joined(directory, fp"{directory}/commondir".read_text()?.trim()).resolve()?
  Ok(common.parent())
}

# `base` joined with `relative` as Python's `Path /` joins them: an absolute
# `relative` replaces `base`.
pure joined(base: Path, relative: Str) -> Path {
  if relative.starts_with("/") { fp"{relative}" } else { fp"{base}/{relative}" }
}

## Creates the lease directory and the lease files under `base` without
## following a symlink, and returns the directory. Existing files keep their
## contents.
export proc ensure_lease_files(base: Path) [fs, error] -> Result[Path, Error] {
  let directory = fp"{base}/{LEASE_DIRECTORY}"
  var current = base
  for part in LEASE_DIRECTORY.split("/") {
    current = fp"{current}/{part}"
    if entry_kind(current)? == null {
      match current.mkdir() {
        Ok(_) => {}
        Err(error) => fail f"shared lease directory is unreachable: {directory}: {error.message}"
      }
    }

    guard entry_kind(current)? == "dir" else {
      fail f"shared lease directory is unreachable: {directory}: not a directory: {current}"
    }
  }

  for name in LEASE_NAMES {
    let lease = fp"{directory}/{name}"
    if entry_kind(lease)? == null {
      match lease.write(b"", mode: 0o600) {
        Ok(_) => {}
        Err(error) => fail f"shared lease file is unreachable: {lease}: {error.message}"
      }
    }

    guard fs.stat(lease, follow_symlinks: false)?.kind == "file" else {
      fail f"shared lease file is unreachable: {lease}: not a regular file"
    }
  }

  Ok(directory)
}

## The cleanup marker that sits beside a lease file.
export pure marker_path(lease: Path) -> Path {
  lease.with_ext("cleanup-unresolved")
}

## Takes one lease without waiting. Refuses a symlink, a file replaced while
## it was locked, and a lease whose cleanup is unresolved.
export proc acquire(lease: Path, shared: Bool) [fs, error] -> Result[FsLock, Error] {
  let named = fs.stat(lease, follow_symlinks: false)?
  guard named.kind == "file" else { return Err(LeaseError.Unsafe(f"unsafe lease path: {lease}")) }
  let held = fs.lock(lease, shared:, nonblocking: true) ?? { |failure|
    if (failure.errno ?? 0) in BUSY_ERRNOS {
      return Err(LeaseError.Busy(f"lease busy: {lease.name()}"))
    }

    return Err(failure)
  }
  let after = fs.stat(lease, follow_symlinks: false)?
  guard after.kind == "file" and after.dev == named.dev and after.ino == named.ino else {
    return Err(LeaseError.Unsafe(f"unsafe lease path: {lease}"))
  }
  let prefix = bytes.from_text(UNRESOLVED_PREFIX)
  if after.size >= prefix.len() and bytes.read_at(lease, 0, prefix.len(), regular: true)? == prefix {
    return Err(LeaseError.Unsafe(f"owned cleanup remains unresolved: {lease}"))
  }

  let marker = marker_path(lease)
  if entry_kind(marker)? != null {
    return Err(LeaseError.Unsafe(f"owned cleanup marker exists: {lease}"))
  }

  Ok(held)
}

## Takes the native campaign lease of the checkout that holds `root`:
## `final-performance.lock` shared, then `native-suite.lock` exclusive.
export proc native_lease(root: Path) [fs, error] -> Result[NativeLease, Error] {
  let infra = original_root(root)? |> ensure_lease_files(_)?
  let performance = acquire(fp"{infra}/final-performance.lock", true)?
  let native = fp"{infra}/native-suite.lock"
  let suite = acquire(native, false)?
  Ok(NativeLease(native:, locks: [performance, suite]))
}

## Fences the next run after an unproven cleanup: publishes the marker beside
## the native lease file, then writes the same text into the lease file.
export proc mark_cleanup_unresolved(lease: NativeLease, detail: Str) [fs, error] {
  write_cleanup_fence(lease.native, bytes.from_text(cleanup_message(detail)))
}

pure cleanup_message(detail: Str) -> Str {
  f"{UNRESOLVED_PREFIX} util-linux {detail}\n"
}

proc write_cleanup_fence(lease: Path, message: Bytes) [fs, error] {
  write_marker(lease, message)
  let _ = bytes.write_at(lease, 0, message, regular: true)?
  lease.truncate(message.len())
  fs.sync_path(lease)
}

## The existing identity and restoration contracts of the launch adapters.
export enum QuarantineMode { BoundLease, FrontendGroup, LaputaContainer }

## The fence written before a launch; BoundLease also records the original
## lease inode. Strings and integers allow the focused callback to pass it
## through its existing JSON environment handoff.
export type Quarantine = {lease: Str, marker_dev: Int, marker_ino: Int, lease_dev: Int, lease_ino: Int, message: Str}

## Bound-lease adapters translate identity failures to their public error family.
export error QuarantineError = IdentityChanged(message: Str)

## Write the durable fence before the launch and remember its marker identity.
export proc prepare_quarantine(lease: Path, detail: Str, mode: QuarantineMode) [fs, error] -> Result[Quarantine, Error] {
  let before = if mode == .BoundLease { fs.stat(lease, follow_symlinks: false)? } else { null }
  let message = cleanup_message(detail)
  write_cleanup_fence(lease, bytes.from_text(message))
  let marker = fs.stat(marker_path(lease), follow_symlinks: false)?
  Ok(Quarantine(
    lease: lease.display(),
    marker_dev: marker.dev,
    marker_ino: marker.ino,
    lease_dev: if let info = before { info.dev } else { 0 },
    lease_ino: if let info = before { info.ino } else { 0 },
    message:,
  ))
}

## Clear the fence only after the caller proved cleanup. Preserve each launch
## adapter's identity checks and recovery on marker removal failure.
export proc resolve_quarantine(lease: Path, quarantine: Quarantine, mode: QuarantineMode) [fs, error] {
  let marker = marker_path(lease)
  let current = fs.stat(marker, follow_symlinks: false)?
  if current.kind != "file" or current.dev != quarantine.marker_dev or current.ino != quarantine.marker_ino {
    let detail = "cleanup marker identity changed before resolution"
    return Err(QuarantineError.IdentityChanged(detail)) when mode == .BoundLease
    fail detail
  }
  if mode != .LaputaContainer {
    let native = fs.stat(lease, follow_symlinks: false)?
    if mode == .BoundLease {
      guard native.kind == "file" and native.dev == quarantine.lease_dev and native.ino == quarantine.lease_ino else {
        return Err(QuarantineError.IdentityChanged("native lease identity changed before resolution"))
      }
    } else {
      guard native.kind == "file" else { fail f"unsafe lease path: {lease}" }
    }
  }
  lease.truncate(0)
  fs.sync_path(lease)
  let removal = if mode == .LaputaContainer { marker.unlink() } else { marker.remove(missing_ok: false) }
  match removal {
    Ok(_) => fs.sync_path(marker.parent())
    Err(failure) => {
      let message = bytes.from_text(quarantine.message)
      match mode {
        .BoundLease => {
          let _ = try {
            let _ = bytes.write_at(lease, 0, message, regular: true)?
            lease.truncate(message.len())
          }
        },
        .FrontendGroup => { let _ = try { bytes.write_at(lease, 0, message, regular: true)? } },
        .LaputaContainer => {
          let _ = bytes.write_at(lease, 0, message, regular: true)
          let _ = fs.sync_path(lease)
        },
      }
      return Err(failure)
    }
  }
}

# Writes the marker durably without replacing one that exists: the text goes
# to a staged sibling, which is renamed into place only if no marker is there.
proc write_marker(lease: Path, message: Bytes) [fs, error] {
  let marker = marker_path(lease)
  let staged = fs.temp_sibling(marker)?
  staged.write(message, mode: 0o600)
  fs.sync_path(staged)
  match fs.rename_noreplace(staged, marker) {
    Ok(_) => {}
    Err(failure) => {
      let _ = staged.remove()
      return Err(failure)
    }
  }

  fs.sync_path(lease.parent())
}
