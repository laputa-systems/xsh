# XSH

XSH is a systems scripting language for installers, maintenance jobs, build
recipes, and service checks. It has typed values and paths, explicit error
handling, process pipelines, and structured host data. Scripts are checked
before execution.

```xsh
for owner in process.port(8080)? |> where .state == "LISTEN" {
  print f"8080 is held by {owner.command} ({owner.pid})"
}
```

## Install and run

Choose the `xsh` and `xsht` binaries for your platform from the
[release assets](https://github.com/laputa-systems/xsh/releases), rename them
to `xsh` and `xsht`, and put both in a directory on your `PATH`.
Make them executable with `chmod +x xsh xsht`.
`xsh` is also the interactive shell when it is started as `xshi`: put a link with
that name beside it (`ln -s xsh xshi`), and see its
[specification](docs/SPEC-INTERACTIVE.md). Its `fdu` command runs from the release's
`core` archive: for `xshi` in `PREFIX/bin`, unpack it in `PREFIX/lib/xsh`.

```bash
cat > hello.xsh <<'EOF'
print "hello from xsh"
EOF
xsh hello.xsh                 # prints: hello from xsh
xsht check hello.xsh          # type-check without running
```

`xsh` runs scripts. `xsht` provides `check`, `test`, `fmt`, `lint`, `trace`,
and `api`; run `xsht --help` for the complete reference and `xsht help COMMAND` for
command options.

Tool configuration lives in `xsht-config.ini`; run `xsht help config` for its
keys.

## Develop

Follow the [development setup](docs/DEVELOPMENT.md) to build and verify XSH.

## Learn

- [Getting started](docs/getting-started.md) walks through the discover,
  check, run loop and the mistakes the checker catches first.
- Agents that write XSH programs can load the compact
  [agent context](docs/agent-context.md).
- Porting a script? Start with the [shell](docs/shell-porting-guide.md),
  [Python](docs/python-porting-guide.md) or
  [TypeScript and JavaScript](docs/typescript-porting-guide.md) porting guide.
- Continue with the [user tour](docs/user-tour.md).
- [`docs/SPEC.md`](docs/SPEC.md) is the language contract.
- `xsht api summary` lists every standard module, method, and record;
  `xsht api api:fs.files` or `xsht api search:timeout` answers the rest.

## License

XSH is available under the [MIT License](LICENSE). This grant also covers the
XSH code at revision `a9b1734fa817c90c79a9cfc93c350408751c9e1e`.
Bundled third-party code retains its own licenses.
