#!/bin/xsh
##! Prints a bounded inventory of the process-visible Linux system as text or
##! JSON v1, or renders a saved v1 report with --from. Live collection is Linux
##! only and starts no child process. The option help below is the user
##! guide; `system_report` defines the schema and `system_report_live` the
##! collection.
use lib.system_report
use lib.system_report_live as live_collector

error SystemReportCliError =
  Usage : Usage |
  InvalidInput : InvalidInput |
  Unsupported : Unsupported

type SystemReportOptions = {
  from_report: Str,
  json: Bool,
  full: Bool,
  section: Str,
  sensitive: Bool,
  version: Bool,
}

proc main(...argv: List[Str]) [fs, process, env, time, error, io] {
  let options: SystemReportOptions = cli.applet(
    argv,
    {
      from_report: {
        form: "--from FILE",
        default: "",
        help: "render a saved v1 JSON report of at most 16 MiB instead of collecting from this host",
      },
      json: {
        form: "--json",
        default: false,
        help: "emit one v1 JSON document",
      },
      full: {
        form: "--full",
        default: false,
        help: "list every entry of each section in the text report, not only the summaries",
      },
      section: {
        form: "--section NAME",
        default: "",
        help: "keep identity and one section, plus the PCI and USB data its links need; NAME is one of: identity, cpu, memory, pci, usb, storage, network, sensors, power, firmware, kernel, processes, devices",
      },
      sensitive: {
        form: "--sensitive",
        default: false,
        help: "include identifying values such as host names, addresses, serial numbers, and the kernel command line; without it the output is redacted, also with --from; mount credentials and unknown mount options are always removed",
      },
      version: {
        form: "-V --version",
        default: false,
        help: "print the report schema version",
      },
    },
  )?

  if options.version {
    print "system-report schema v1"
    return
  }

  if options.section != "" {
    match system_report.parse_report_section(options.section) {
      Ok(_) => {}
      Err(error) => return Err(SystemReportCliError.Usage(error.message), cause: error)
    }
  }

  if options.from_report == "" {
    let host = system.uname()?
    if host.sysname != "Linux" {
      return Err(
        SystemReportCliError.Unsupported(
          "system-report: live collection is supported on Linux only",
        ),
      )
    }

    let report = live_collector.collect_live(options.section, options.sensitive)?
    if options.json {
      let output = system_report.encode_report_json(report, options.sensitive, false)?
      io.write_stdout(f"""{output}
""")
    } else {
      io.write_stdout(system_report.render_text(report, options.full, options.sensitive)?)
    }

    return
  }

  let input_path = fp"{options.from_report}"
  guard let input_root = fs.open_root(input_path.parent()) else { |error|
    return Err(SystemReportCliError.InvalidInput(f"system-report: cannot open replay file parent: {error.message}"))
  }

  defer input_root.close()
  let input_name = fp"{input_path.name()}".require(RelPath)?
  guard let input = input_root.read_result(
    input_name,
    max_bytes: system_report.MAX_REPLAY_BYTES,
  ) else { |error|
    return Err(SystemReportCliError.InvalidInput(f"system-report: cannot read replay file: {error.message}"))
  }

  if input.state != "observed" {
    let errno = if input.errno == null { "unknown" } else { f"{input.errno ?? -1}" }
    return Err(
      SystemReportCliError.InvalidInput(
        f"system-report: cannot read replay file ({input.state}, errno={errno})",
      ),
    )
  }

  if input.truncated {
    return Err(
      SystemReportCliError.InvalidInput(
        "system-report: replay file exceeds the 16 MiB input limit",
      ),
    )
  }

  if input.data == null {
    return Err(SystemReportCliError.InvalidInput("system-report: replay read produced no bytes"))
  }

  guard let source = input.data.utf8() else { |error|
    return Err(SystemReportCliError.InvalidInput(f"system-report: replay file is not valid UTF-8: {error.message}"))
  }

  guard let report = system_report.decode_report_json(source) else { |error|
    return Err(SystemReportCliError.InvalidInput(f"system-report: invalid replay report: {error.message}"))
  }

  var selected: Record = report
  if options.section != "" {
    guard let projected = system_report.select_report_section(report, options.section) else { |error|
      return Err(SystemReportCliError.Usage(error.message))
    }

    selected = projected
  }

  if options.json {
    let output = system_report.encode_report_json(selected, options.sensitive, false)?
    io.write_stdout(f"""{output}
""")
  } else {
    io.write_stdout(system_report.render_text(selected, options.full, options.sensitive)?)
  }
}
