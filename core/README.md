# Core commands

Run a core applet from the repository root with
`xsh core/NAME.xsh -- [ARGUMENTS...]`. For example:

```sh
xsh core/system-report.xsh -- --json
xsh core/btop.xsh -- --replay BUNDLE
```

Use `--help` for applet options. The `--` separator passes them to the script.

`system-report --help` covers Linux inventory reports, and `btop --help` the
monitor, its keys and replay bundles; the schema and the bundle format are
defined in `lib/system_report.xsh` and `lib/btop_replay.xsh`. The
[project README](../README.md) covers installation.

An applet's byte, error and host-boundary rules are stated in its `--help` and
in the `##!` header of `core/APPLET.xsh` or the library it uses, and its native
tests in `tests/` check them.
