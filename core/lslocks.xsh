#!/bin/xsh
##! lslocks: list file locks from `/proc/locks`, resolving OFD owners and
##! descriptor holders through `/proc/PID/fdinfo`. `--output`, `--output-all` and
##! `LSLOCKS_COLUMNS` choose among the columns; `--pid` and `--filter` choose
##! rows. With no rows collected nothing is written, but a `--pid` or `--filter`
##! that empties collected rows still writes an empty JSON container. `HOLDERS`
##! lists `PID,COMMAND,FD` per descriptor, and a blocked OFD lock keeps PID `-1`
##! and names its owner in `BLOCKER`.
use lib.locks

proc main(...argv: List[Bytes]) {
  if process.signal_action("PIPE")? == "default" {
    process.set_signal_action("PIPE", "default")
  }
  locks.main(@argv)
}
