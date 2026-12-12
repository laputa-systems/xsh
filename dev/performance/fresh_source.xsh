##! The environment that keeps measured XSH runs on fresh-source preparation.
##!
##! Every harness under `dev/performance` runs XSH with the prepared-program
##! cache off, so a timing includes parsing, checking and lowering, just as
##! Python comparators run with `PYTHONDONTWRITEBYTECODE=1`. Run a child in
##! `env (fresh_source.ENVIRONMENT) { ... }`: the scope sets these variables
##! over whatever the caller's environment holds.

## The variables that keep a child on fresh-source preparation.
export const ENVIRONMENT: Map[Str] = {XSH_PREPARED_CACHE: "off"}
