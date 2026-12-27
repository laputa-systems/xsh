#!/bin/xsh
use lib.net_diagnostics

proc main(...argv: List[Str]) [net, fs, time, process, env, io, error] {
  let opts: net_diagnostics.HostOptions = cli.applet(
    argv,
    {
      record: {form: "-t --type TYPE", default: "", help: "ask for this record type (A, AAAA and MX by default)"},
      class: {form: "-c CLASS", default: "", help: "class, IN by default"},
      all: {form: "-a", default: false, help: "ask for every type, and print the whole answer"},
      verbose: {form: "-v -d", default: false, help: "print the whole answer"},
      tcp: {form: "-T", default: false, help: "ask over TCP"},
      ipv4: {form: "-4", default: false, help: "ask over IPv4 only"},
      ipv6: {form: "-6", default: false, help: "ask over IPv6 only"},
      norecurse: {form: "-r", default: false, help: "ask only for what the server knows itself"},
      wait: {form: "-W SECONDS", default: 5, help: "wait this long for an answer"},
      forever: {form: "-w", default: false, help: "wait for an answer for as long as it takes"},
      retries: {form: "-R NUMBER", default: 1, help: "ask again this often"},
      port: {form: "-p PORT", default: 53, help: "port of the server"},
      operands: {form: "...ARG"},
    },
  )?
  net_diagnostics.host(opts)
}
