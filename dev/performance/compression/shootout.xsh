#!/usr/bin/env xsh
# Runs the gzip and zstd shootout of the XSH and Bun products. See README.md
# in this directory and `campaign.xsh`, which holds the campaign so that the
# native tests can import it: a signal hook belongs to an entry script.
#
# Ctrl-C cancels the run and removes its temporary work. SIGINT exits 130 and
# TERM, HUP or QUIT exit 128 plus the signal number.

use performance.compression.campaign

on INT [process] { exit 130 }

on TERM [process] { exit 143 }

on HUP [process] { exit 129 }

on QUIT [process] { exit 131 }

proc main(...argv: List[Str]) {
  campaign.entry(argv)
}
