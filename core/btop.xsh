#!/bin/xsh
##! Read-only Linux monitor for CPU, memory, network, processes, mounted storage,
##! and available sensor readings, after the upstream btop layout. `--help`
##! (`help_text`) is the user guide: options, key bindings from
##! `btop_ui.KEY_BINDINGS`, the minimum size, and the refresh periods.
##!
##! There is no settings file and no configuration interface. The monitor does
##! not read process environments and has no process actions (no signals, no
##! detail views); GPU collection and non-Linux live collectors are out of
##! scope. Process command lines are read locally for the live display and the
##! filter only, and are never in observations or dumps.
##!
##! Interactive mode uses `tui_terminal`: it enters raw input and the alternate
##! screen, and a normal exit or a handled error restores both. If the process
##! dies before cleanup or the terminal cannot receive output, nothing can
##! restore the terminal.
##!
##! Replay reads a schema 3 bundle (`btop_replay`). XSH has no bundle writer;
##! bundles come from an external capture tool and from test fixtures.
use core.lib.btop_graphs as graph_series
use core.lib.btop_input as input
use core.lib.btop_loop as scheduler
use core.lib.btop_model as model
use core.lib.btop_render as renderer
use core.lib.btop_replay as replay
use core.lib.btop_schedule as collection_schedule
use core.lib.btop_source as source
use core.lib.btop_surface as surface
use core.lib.btop_terminal as terminal
use core.lib.btop_ui as ui
use core.lib.monotonic
use core.lib.sys_proc as sysproc
use core.lib.sys_source as src
use lib.gnu

type Options = {
  replay: Str?,
  headless: Bool,
  dump_model: Str?,
  dump_screen: Str?,
  frames: Str?,
  help: Bool,
  operands: List[Str],
}

const WAIT_SLICE_MS = 100

type WaitResult = {
  quit: Bool,
  input: input.State,
  ui: ui.State,
  committed: surface.Committed,
  graphs: graph_series.Histories,
}

proc draw(
  value: model.Model,
  view: ui.State,
  rows: Int,
  cols: Int,
  committed: surface.Committed,
  histories: graph_series.Histories,
  capabilities: terminal.Capabilities,
  local_display: List[sysproc.LocalProcessDisplay] = [],
) [io, error] -> Result[surface.Committed, Error] {
  let screen = renderer.render_view_with_graphs(value, view, cols, rows, local_display, histories, capabilities)?
  let desired = surface.from_lines_with_roles(cols, rows, screen.lines, screen.row_roles)?
  let update = surface.prepare(committed, desired, capabilities.color_depth)
  terminal.present(update.bytes)
  Ok(surface.complete(update, bytes.from_text(update.bytes).len()))
}

type InputResult = {quit: Bool, ui: ui.State}

pure apply_events(
  value: model.Model,
  initial_ui: ui.State,
  events: List[input.Event],
  local_display: List[sysproc.LocalProcessDisplay] = [],
) -> InputResult {
  var view = initial_ui
  for event in events {
    return {quit: true, ui: view} when ui.quits(view, event)
    view = ui.reduce(view, event, value, local_display)
  }
  {quit: false, ui: view}
}

proc wait_until(
  deadline: monotonic.Stamp,
  value: model.Model,
  rows: Int,
  cols: Int,
  initial_input: input.State,
  initial_ui: ui.State,
  initial_committed: surface.Committed,
  histories: graph_series.Histories,
  capabilities: terminal.Capabilities,
  local_display: List[sysproc.LocalProcessDisplay] = [],
) [process, time, io, error] -> Result[WaitResult, Error] {
  var current_rows = rows
  var current_cols = cols
  var decoder = initial_input
  var view = initial_ui
  var last_drawn_ui = initial_ui
  var committed = initial_committed
  var current_histories = histories
  while true {
    let now = monotonic.stamp()?
    let now_ms = monotonic.reading_of(now).ms
    let timed = input.timeout(decoder, now_ms)
    decoder = timed.state
    let timed_input = apply_events(value, view, timed.events, local_display)
    view = timed_input.ui
    if timed_input.quit {
      return Ok({quit: true, input: decoder, ui: view, committed: committed, graphs: current_histories})
    }
    if view != last_drawn_ui {
      if view.network_interface != last_drawn_ui.network_interface {
        current_histories = graph_series.observe(current_histories, value, view.network_interface)?
      }
      committed = draw(value, view, current_rows, current_cols, committed, current_histories, capabilities, local_display)?
      last_drawn_ui = view
    }
    if now.ns >= deadline.ns {
      return Ok({quit: false, input: decoder, ui: view, committed: committed, graphs: current_histories})
    }
    let wait_ms = input.wait_ms(decoder, now_ms, monotonic.wait_ms(deadline, now, WAIT_SLICE_MS))
    let events = unix.poll_fd(0, ["readable"], timeout_ms: wait_ms)?
    if "readable" in events {
      let chunk = unix.read_fd(0, 256)?
      let read_now_ms = monotonic.now()?.ms
      let decoded = if chunk.is_empty() { input.finish(decoder) } else { input.push(decoder, chunk, read_now_ms) }
      decoder = decoded.state
      let received = apply_events(value, view, decoded.events, local_display)
      view = received.ui
      if received.quit {
        return Ok({quit: true, input: decoder, ui: view, committed: committed, graphs: current_histories})
      }
      if view != last_drawn_ui {
        if view.network_interface != last_drawn_ui.network_interface {
          current_histories = graph_series.observe(current_histories, value, view.network_interface)?
        }
        committed = draw(value, view, current_rows, current_cols, committed, current_histories, capabilities, local_display)?
        last_drawn_ui = view
      }
    }
    let size = unix.window_size(1)?
    if size.rows != current_rows or size.cols != current_cols {
      current_rows = size.rows
      current_cols = size.cols
      view = ui.resize(view, value, renderer.process_capacity(current_rows))
      committed = draw(value, view, current_rows, current_cols, committed, current_histories, capabilities, local_display)?
    }
  }
  Ok({quit: false, input: decoder, ui: view, committed: committed, graphs: current_histories})
}

pure limited_observations(observations: List[model.Observation], count: Int?) -> List[model.Observation] {
  return observations when count == null or count >= observations.len()
  observations |> take(count)
}

pure limited_models(frames: List[model.Model], count: Int?) -> List[model.Model] {
  return frames when count == null or count >= frames.len()
  frames |> take(count)
}

proc parse_frame_limit(value: Str?) -> Result[Int?, Error] {
  return Ok(null) when value == null
  let parsed = src.parse_integer(value)
  if parsed == null or parsed <= 0 {
    return Err(error.failure("--frames requires a positive integer"))
  }
  Ok(parsed)
}

proc dump_frames(
  frames: List[model.Model],
  model_path: Str?,
  screen_path: Str?,
  display: terminal.Inputs,
) [fs, error] {
  if let output_path = model_path {
    let lines = collect {
      for frame in frames {
        yield model.encode_wire_json(frame)?
      }
    }
    fp"{output_path}".write(bytes.from_text(lines.join("\n") + (if lines.is_empty() { "" } else { "\n" })))
  }
  if let output_path = screen_path {
    var histories = graph_series.empty()
    let capabilities = terminal.detect(display)
    var lines = []
    for frame in frames {
      let view = ui.initial(frame, renderer.process_capacity(display.rows))
      histories = graph_series.observe(histories, frame, view.network_interface)?
      let screen = renderer.render_view_with_graphs(
        frame,
        view,
        display.cols,
        display.rows,
        [],
        histories,
        capabilities,
      )?
      lines += [json.encode({at_ns: frame.at_ns, width: screen.width, height: screen.height, too_small: screen.too_small, lines: screen.lines}, pretty: false)?]
    }
    fp"{output_path}".write(bytes.from_text(lines.join("\n") + (if lines.is_empty() { "" } else { "\n" })))
  }
}

proc headless_replay(bundle: replay.Bundle, count: Int?, dump_model_path: Str?, dump_screen_path: Str?) [fs, error] {
  let observations = limited_observations(bundle.observations, count)
  let frames = limited_models(replay.models(observations), count)
  dump_frames(frames, dump_model_path, dump_screen_path, bundle.display)
}

proc interactive_replay(bundle: replay.Bundle, count: Int?) [process, time, io, error] {
  let selected_observations = limited_observations(bundle.observations, count)
  let frames = replay.models(selected_observations)
  let session = terminal.begin_with(bundle.display)?
  defer { terminal.finish(session) }
  return when frames.is_empty()

  let started_at = monotonic.stamp()?
  let first_at = selected_observations[0].at_ns
  var rows = session.capabilities.rows
  var cols = session.capabilities.cols
  var histories = graph_series.empty()
  var decoder = input.initial()
  var view = ui.initial(frames[0], renderer.process_capacity(rows))
  histories = graph_series.observe(histories, frames[0], view.network_interface)?
  var committed = surface.initial()
  committed = draw(frames[0], view, rows, cols, committed, histories, session.capabilities)?
  for index in range(1, frames.len()) {
    let deadline = monotonic.stamp_after(started_at, selected_observations[index].at_ns - first_at)
    let waited = wait_until(
      deadline,
      frames[index - 1],
      rows,
      cols,
      decoder,
      view,
      committed,
      histories,
      session.capabilities,
    )?
    decoder = waited.input
    view = waited.ui
    committed = waited.committed
    return when waited.quit
    let size = unix.window_size(1)?
    rows = size.rows
    cols = size.cols
    view = ui.refresh(view, frames[index])
    view = ui.resize(view, frames[index], renderer.process_capacity(rows))
    histories = graph_series.observe(histories, frames[index], view.network_interface)?
    committed = draw(frames[index], view, rows, cols, committed, histories, session.capabilities)?
  }
}

proc interactive_live(count: Int?) [fs, process, time, io, error] {
  let session = terminal.begin()?
  defer { terminal.finish(session) }

  let root = fs.open_root(p"/")?
  defer root.close()
  let units = system.execution_units()?
  var previous: model.Observation? = null
  var sampled = 0
  let first_started_ns = time.monotonic()?
  let first = scheduler.first(first_started_ns, scheduler.SAMPLE_INTERVAL_NS)?
  var schedule = first.state
  let first_collection = collection_schedule.take_due(
    collection_schedule.initial(first_started_ns)?,
    first_started_ns,
  )?
  var collection_state = first_collection.state
  let first_refresh = collection_schedule.refresh(first_collection)
  if ! first_refresh.counters or ! first_refresh.gauges or ! first_refresh.storage {
    return Err(error.failure("first monitor observation is missing due source classes"))
  }
  var observation = source.capture(
    root,
    "live:/",
    first_started_ns,
    units.page_size_bytes,
    units.clock_ticks_per_second,
  )?
  var cached_mounts = observation.storage.mounts
  var cached_mounts_at_ns = observation.storage.mounts_observed_at_ns
  let _ = scheduler.complete(first.ticket, time.monotonic()?)?
  var rows = session.capabilities.rows
  var cols = session.capabilities.cols
  var decoder = input.initial()
  let first_model = model.step_cached(observation, previous, model.empty_metadata_cache("live:/"))
  var metadata_cache = first_model.metadata
  var current = first_model.value
  var local_display = sysproc.collect_local_display(root, observation.processes.processes)
  var view = ui.initial(current, renderer.process_capacity(rows))
  var histories = graph_series.observe(graph_series.empty(), current, view.network_interface)?
  var committed = surface.initial()
  while true {
    committed = draw(current, view, rows, cols, committed, histories, session.capabilities, local_display)?
    sampled += 1
    break when count != null and sampled >= count
    let waited = wait_until(
      monotonic.Stamp(ns: schedule.next_due_ns),
      current,
      rows,
      cols,
      decoder,
      view,
      committed,
      histories,
      session.capabilities,
      local_display,
    )?
    decoder = waited.input
    view = waited.ui
    committed = waited.committed
    break when waited.quit
    let due = scheduler.take_due(schedule, time.monotonic()?)?
    schedule = due.state
    if let ticket = due.ticket {
      let collection_plan = collection_schedule.take_due(collection_state, ticket.started_ns)?
      collection_state = collection_plan.state
      let sample_refresh = collection_schedule.refresh(collection_plan)
      if ! sample_refresh.counters {
        return Err(error.failure("sample deadline expired without due counter sources"))
      }
      let next_observation = source.capture(
        root,
        "live:/",
        ticket.started_ns,
        units.page_size_bytes,
        units.clock_ticks_per_second,
        if sample_refresh.gauges { null } else { observation.telemetry },
        cached_mounts: if sample_refresh.storage { null } else { cached_mounts },
        cached_mounts_at_ns: if sample_refresh.storage { null } else { cached_mounts_at_ns },
      )?
      let _ = scheduler.complete(ticket, time.monotonic()?)?
      previous = observation
      observation = next_observation
      cached_mounts = observation.storage.mounts
      cached_mounts_at_ns = observation.storage.mounts_observed_at_ns
      local_display = sysproc.collect_local_display(root, observation.processes.processes)
      let next_model = model.step_cached(observation, previous, metadata_cache, gap: ticket.coalesced > 0)
      metadata_cache = next_model.metadata
      current = next_model.value
      view = ui.refresh(view, current, local_display)
      histories = graph_series.observe(histories, current, view.network_interface)?
    } else {
      return Err(error.failure("sample deadline expired without a due ticket"))
    }
    let size = unix.window_size(1)?
    rows = size.rows
    cols = size.cols
    view = ui.resize(view, current, renderer.process_capacity(rows), local_display)
  }
}

## Describes the command line, the keys, and the display rules for `--help`.
## The key lines come from `ui.KEY_BINDINGS`; the size from the renderer and
## the refresh periods from the collection schedule.
pure help_text() -> Str {
  let counters_s = collection_schedule.interval(.Counters) / 1000000000
  let gauges_s = collection_schedule.interval(.Gauges) / 1000000000
  let storage_s = collection_schedule.interval(.Inventory) / 1000000000
  f"""usage: btop [--frames N] [--replay BUNDLE [--headless [--dump-model FILE] [--dump-screen FILE]]]
Run it as `xsh core/btop.xsh -- OPTION...`: options follow the xsh `--` separator.

options:
  --frames N          process at most N samples; N is a positive integer
  --replay BUNDLE     render a schema 3 replay bundle instead of live Linux sources
  --headless          replay without a terminal and without waiting; requires --replay
  --dump-model FILE   write one JSON model per frame; wide counters are decimal strings; requires --headless
  --dump-screen FILE  write one JSON record per frame: at_ns, width, height, too_small, lines; requires --headless
  -h, --help          print this help

{ui.key_help()}
Without --headless, btop needs a terminal on stdin and stdout; live mode also
needs Linux. Panels need at least {renderer.MIN_COLS}x{renderer.MIN_ROWS}; a smaller terminal shows a size message.
Rates refresh every {counters_s} s; temperature, CPU frequency, and battery every {gauges_s} s;
mounted capacity every {storage_s} s. The first rate sample is warming, and a skipped
interval shows a gap. btop is read-only and has no configuration file.
"""
}

proc main(...argv: List[Str]) [fs, process, env, time, io, error] {
  let opts: Options = cli.applet(
    argv,
    {
      gnu: {status: 2},
      replay: {form: "--replay BUNDLE"},
      headless: {form: "--headless", default: false},
      dump_model: {form: "--dump-model FILE"},
      dump_screen: {form: "--dump-screen FILE"},
      frames: {form: "--frames N"},
      help: {form: "-h --help", default: false, stop: true},
      operands: {form: "...ARG"},
    },
  )?
  if opts.help {
    io.write_stdout(help_text())
    return
  }
  if ! opts.operands.is_empty() {
    gnu.error("btop: unexpected operand")
    exit 2
  }
  let count = parse_frame_limit(opts.frames) ?? { |failure|
    gnu.error(f"btop: {failure.message}")
    exit 2
  }
  if opts.headless and opts.replay == null {
    gnu.error("btop: --headless requires --replay")
    exit 2
  }
  if (opts.dump_model != null or opts.dump_screen != null) and ! opts.headless {
    gnu.error("btop: dumps require --headless")
    exit 2
  }

  if let bundle = opts.replay {
    let loaded = replay.load(fp"{bundle}")?
    if opts.headless {
      headless_replay(loaded, count, opts.dump_model, opts.dump_screen)
    } else {
      interactive_replay(loaded, count)
    }
  } else {
    guard system.uname()?.sysname == "Linux" else {
      gnu.error("btop: live collection is supported on Linux only")
      exit 1
    }
    interactive_live(count)
  }
}
