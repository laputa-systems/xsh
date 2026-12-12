##! Helpers of the core command benchmark that other performance harnesses
##! share: the interrupt help line, the CPU pin of measured children and the
##! performance window lock.
##!
##! The benchmark's own driver stays in `core_bench.py` while the case and
##! workload modules it builds on are Python. A thread's CPU mask is inherited
##! by every child that it starts, so a harness pins itself around a measured
##! child and restores the previous mask afterwards.

## The help line of a harness entry script that handles interruption.
export const INTERRUPT_HELP = "Ctrl-C cancels the run and cleans temporary work. SIGINT exits 130; other handled signals exit 128 plus the signal number."

## The CPUs that this thread may run on. Fails when `core` is given and is not
## one of them.
export proc available_cpus(core: Int? = null) -> Result[List[Int], Error] {
  let available = process.affinity()?
  if core != null {
    guard core in available else { fail f"CPU {core} is outside the available affinity mask" }
  }

  Ok(available)
}

## Pins this thread, and so every child that it starts, to `core`, and returns
## the mask that `unpin` restores. A null `core` changes nothing.
export proc pin_cpu(core: Int?) -> Result[List[Int]?, Error] {
  return Ok(null) when core == null
  let previous = available_cpus(core)?
  process.set_affinity(0, [core])
  Ok(previous)
}

## Restores the mask that `pin_cpu` returned.
export proc unpin(previous: List[Int]?) -> Result[Unit, Error] {
  if previous != null {
    process.set_affinity(0, previous)
  }
}

## Takes the performance window lock at `lock`, creating the file, and holds
## it while the caller keeps the value. A null `lock` takes no lock.
export proc window(lock: Path?) -> Result[FsLock?, Error] {
  return Ok(null) when lock == null
  Ok(fs.lock(lock)?)
}
