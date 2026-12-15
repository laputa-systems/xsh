##! The exact base environment shared by the consolidation runner and comparators.

## The variables every comparator shares. The container starts the runner with
## exactly these, so a comparator's environment is these and its own
## `HOME`, `TMPDIR` and `XDG_*` directories, and nothing else.
export const SHARED_ENVIRONMENT: Map[Str] = {
  PATH: "/opt/comparators/bin:/usr/local/bin:/usr/bin:/bin",
  LC_ALL: "C",
  LANG: "C",
  TZ: "UTC",
  PYTHONDONTWRITEBYTECODE: "1",
  NO_COLOR: "1",
}
