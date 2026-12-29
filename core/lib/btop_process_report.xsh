##! Projects caller-provided process rows into a scoped, text-free view.
use btop_model as model
use btop_process_tree as tree
use btop_rates as rates

## Resource values and repaired ancestry for one process without command or UID.
export type Process = {
  pid: Int,
  parent_pid: Int?,
  start_ticks: Int,
  depth: Int,
  thread_count: Int?,
  cpu_percent: rates.Rate,
  cpu_percent_per_core: rates.Rate,
  cpu_average_percent: rates.Rate,
  rss_bytes: Int?,
  cpu_total: rates.Rate,
  cpu_total_per_core: rates.Rate,
  rss_total_bytes: Int?,
  orphan: Bool,
  cycle_break: Bool,
}

## A root and its descendants in preorder; totals include descendants.
export type View = {root_pid: Int, processes: List[Process]}

## Selects a PID lifetime and its descendants from caller-authorized rows.
## Rejects absent or duplicate identities; this projection does not authorize collection.
export pure subtree(rows: List[model.ProcessRow], root_pid: Int, root_start_ticks: Int) -> Result[View, Error] {
  var seen: Set[Int] = set.empty()
  var matched = false
  for row in rows {
    if row.pid <= 0 or row.pid in seen {
      return Err(error.failure("process report requires unique positive process IDs"))
    }
    seen = seen.add(row.pid)
    if row.pid == root_pid and row.start_ticks == root_start_ticks { matched = true }
  }
  return Err(error.failure("process report root identity is absent")) unless matched
  let graph = tree.build(rows, aggregate_children: true)
  let root = graph.nodes[root_pid]
  var active = false
  let result: List[Process] = collect {
    for pid in graph.preorder {
      let node = graph.nodes[pid]
      if pid == root_pid {
        active = true
      } else if active and node.depth <= root.depth {
        break
      }
      if active {
        yield {
          pid: pid,
          parent_pid: if pid == root_pid { null } else { node.parent_pid },
          start_ticks: node.row.start_ticks,
          depth: node.depth - root.depth,
          thread_count: node.row.thread_count,
          cpu_percent: node.row.cpu_percent,
          cpu_percent_per_core: node.row.cpu_percent_per_core,
          cpu_average_percent: node.row.cpu_average_percent,
          rss_bytes: node.row.rss_bytes,
          cpu_total: node.cpu_total,
          cpu_total_per_core: node.cpu_total_per_core,
          rss_total_bytes: node.rss_total_bytes,
          orphan: node.orphan,
          cycle_break: node.cycle_break,
        }
      }
    }
  }
  Ok({root_pid: root_pid, processes: result})
}
