use reference.locale_metadata as locale

type Provenance = {image: Str, glibc: Str, libc_build_id: Str, coreutils: Str, query: Str}

type Data = {provenance: Provenance, locales: Map[locale.Locale], aliases: Map[Str]}

const DOCKER = r"""#!/bin/sh
# A stand-in for `docker run --rm IMAGE COMMAND...`: it answers from the files
# in $ORACLE_DIR and logs its arguments to $ORACLE_LOG.
{ printf '%s\n' --call; printf '%s\n' "$@"; } >> "$ORACLE_LOG"
test "$1 $2" = "run --rm" || exit 9
shift 3
case "$1" in
  locale)
    case "$2" in
      -a) cat "$ORACLE_DIR/names" ;;
      --version) cat "$ORACLE_DIR/glibc" ;;
    esac ;;
  sh)
    shift 4
    for name do
      cat "$ORACLE_DIR/loc/$name.keyed"; printf '\0'
      cat "$ORACLE_DIR/loc/$name.raw"; printf '\0'
    done ;;
  readelf) cat "$ORACLE_DIR/notes" ;;
  sort) cat "$ORACLE_DIR/coreutils" ;;
esac
if test -f "$ORACLE_DIR/stderr"; then cat "$ORACLE_DIR/stderr" >&2; fi
exit "$(cat "$ORACLE_DIR/exit" 2>/dev/null || echo 0)"
"""

# The locales of the committed data that the small fixtures answer for.
const SMALL = ["C", "C.utf8", "POSIX"]

const MONTHS = "Jan;Feb;Mar;Apr;May;Jun;Jul;Aug;Sep;Oct;Nov;Dec"

pure keyed(point: Str, thousands: Str, months: Str) -> Bytes {
  bytes.from_text(f"decimal_point=\"{point}\"\nthousands_sep=\"{thousands}\"\nabmon=\"{months}\"\n")
}

pure unkeyed(point: Str, thousands: Str, months: Str) -> Bytes {
  bytes.from_text(f"{point}\n{thousands}\n{months}\n")
}

pure text_of(items: List[Int]) -> Bytes {
  bytes.from_ints(items) ?? b""
}

# One locale as the image would print it: the keyed lines and the unkeyed lines.
proc answer(dir: Path, name: Str, item: locale.Locale) [fs, error] {
  let months = bytes.concat([text_of(item.abbreviated_months[0]), @[bytes.concat([b";", text_of(month)]) for month in item.abbreviated_months[1..]]])
  let point = text_of(item.decimal_point)
  let thousands = text_of(item.thousands_separator)
  fp"{dir}/loc/{name}.keyed".write(bytes.concat([b"decimal_point=\"", point, b"\"\nthousands_sep=\"", thousands, b"\"\nabmon=\"", months, b"\"\n"]))
  fp"{dir}/loc/{name}.raw".write(bytes.concat([point, b"\n", thousands, b"\n", months, b"\n"]))
}

# A scratch repository with the marker files, an empty data file and a docker
# stand-in. `dir/oracle` holds the answers for the aliases and the locales of
# the committed data that `only` names, or all of them when it is empty;
# `dir/bin/docker` is the stand-in.
proc fixture(ctx: TestContext, name: Str, only: List[Str]) [fs, error] -> Result[Path, Error] {
  let root = test.temp_dir(ctx, name:)?
  for marker in ["Cargo.toml", "rust-toolchain.toml", "xsht-config.ini"] {
    fp"{root}/{marker}".write("")
  }

  fp"{root}/src/modules/locale".mkdir()
  fp"{root}/src/modules/locale/data.json".write("{}\n")
  fp"{root}/bin".mkdir()
  fp"{root}/bin/docker".write(DOCKER, mode: 0o755)
  fp"{root}/oracle/loc".mkdir()

  let repository = ctx.file.parent().parent().parent()
  let data = json.read(fp"{repository}/src/modules/locale/data.json")?.require(Data)?
  let chosen = [locale_name for locale_name in data.locales.keys() if only.is_empty() or locale_name in only]
  for locale_name in chosen {
    answer(fp"{root}/oracle", locale_name, data.locales[locale_name])
  }

  for alias in data.aliases.keys() {
    if data.aliases[alias] in chosen {
      answer(fp"{root}/oracle", alias, data.locales[data.aliases[alias]])
    }
  }

  fp"{root}/oracle/names".write_lines(chosen)
  fp"{root}/oracle/glibc".write(data.provenance.glibc + "\n")
  fp"{root}/oracle/notes".write(f"Displaying notes found in: .note.gnu.build-id\n    Build ID: {data.provenance.libc_build_id}\n")
  fp"{root}/oracle/coreutils".write(data.provenance.coreutils + "\nCopyright\n")
  root
}

proc script_of(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  fp"{ctx.file.parent().parent()}/reference/locale_metadata.xsh".resolve()?
}

test test_aliases_follow_the_utf8_iso_and_gb18030_suffixes {
  assert locale.aliases_for("de_DE.utf8") == ["de_DE.UTF-8", "de_DE.utf-8", "de_DE.UTF8"]
  assert locale.aliases_for("en_US.iso88591") == ["en_US.ISO-8859-1", "en_US.iso-8859-1", "en_US.ISO8859-1", "en_US.iso8859-1", "en_US.ISO88591"]
  assert locale.aliases_for("zh_CN.gb18030") == ["zh_CN.GB18030"]
  assert locale.aliases_for("C") == []
  assert locale.aliases_for("POSIX") == []
  assert locale.aliases_for("de_DE") == []
}

test test_a_locale_record_keeps_every_byte_and_both_outputs_must_agree {
  let record = locale.query("de", keyed(",", ".", MONTHS), unkeyed(",", ".", MONTHS))?
  assert record.decimal_point == [44]
  assert record.thousands_separator == [46]
  assert record.abbreviated_months.len() == 12
  assert record.abbreviated_months[0] == [74, 97, 110]

  # Bytes outside ASCII pass through unchanged.
  let raw = bytes.concat([b"decimal_point=\".\"\nthousands_sep=\"", b"\xc2\xa0", b"\"\nabmon=\"", bytes.from_text(MONTHS), b"\"\n"])
  let high = locale.query("fr", raw, bytes.concat([b".\n", b"\xc2\xa0", b"\n", bytes.from_text(MONTHS), b"\n"]))?
  assert high.thousands_separator == [194, 160]

  let bad = [
    [keyed(",", ".", MONTHS), unkeyed(".", ".", MONTHS)],
    [keyed(".", "", "Jan;Feb"), unkeyed(".", "", "Jan;Feb")],
    [keyed("", "", MONTHS), unkeyed("", "", MONTHS)],
    [keyed(".", "", "Jan;;Mar;Apr;May;Jun;Jul;Aug;Sep;Oct;Nov;Dec"), unkeyed(".", "", "Jan;;Mar;Apr;May;Jun;Jul;Aug;Sep;Oct;Nov;Dec")],
    [keyed("\\", "", MONTHS), unkeyed("\\", "", MONTHS)],
    [b"decimal_point=\".\"\n", unkeyed(".", "", MONTHS)],
    [bytes.concat([b"x", keyed(".", "", MONTHS)]), unkeyed(".", "", MONTHS)],
  ]
  for pair in bad {
    assert try { locale.query("x", pair[0], pair[1])? } is Err(_), f"{pair[0].utf8() ?? ""} should be refused"
  }
}

proc run_script(ctx: TestContext, root: Path, extra: List[Str]) [fs, process, env, error] {
  let script = script_of(ctx)?
  let path = f"{root}/bin:{env.get_or("PATH", "")?}"
  let oracle = f"{root}/oracle"
  let log = f"{root}/oracle.log"
  cd (root) {
    env ({PATH: path, ORACLE_DIR: oracle, ORACLE_LOG: log}) {
      run.capture --text $ctx.xsh_bin $script -- @extra
    }?
  }?
}

test test_the_projection_writes_the_committed_data_byte_for_byte_and_checks_it { |ctx|
  let root = fixture(ctx, "locale-write", [])?
  let committed = fp"{ctx.file.parent().parent().parent()}/src/modules/locale/data.json"
  let data = json.read(committed)?.require(Data)?

  let written = run_script(ctx, root, [])?
  assert written.status.exited_with(0), written.stderr
  assert written.stdout == f"Verified {data.locales.len()} locale records and {data.aliases.len()} exact aliases\n", written.stdout
  assert fp"{root}/src/modules/locale/data.json".read_bytes()? == committed.read_bytes()?

  let checked = run_script(ctx, root, ["--check"])?
  assert checked.status.exited_with(0), checked.stderr
  assert checked.stdout == written.stdout, checked.stdout
  assert fp"{root}/src/modules/locale/data.json".read_bytes()? == committed.read_bytes()?
}

test test_a_stale_data_file_fails_the_check_and_is_left_alone { |ctx|
  let root = fixture(ctx, "locale-stale", SMALL)?
  let stale = run_script(ctx, root, ["--check"])?
  assert stale.status.exited_with(1), stale.stderr
  assert stale.stderr == "committed locale metadata differs from oracle projection\n", stale.stderr
  assert stale.stdout == "", stale.stdout
  assert fp"{root}/src/modules/locale/data.json".read_text()? == "{}\n"
}

test test_the_image_is_asked_five_times_in_a_fixed_order { |ctx|
  let root = fixture(ctx, "locale-calls", SMALL)?
  let out = run_script(ctx, root, ["--image", "my-oracle", "--check"])?
  assert out.status.exited_with(1), out.stderr
  let names = SMALL
  let aliases = [alias for name in names for alias in locale.aliases_for(name) if alias not in names]
  let calls = [chunk.lines() for chunk in fp"{root}/oracle.log".read_text()?.split("--call\n") if chunk != ""]
  assert calls.len() == 5
  assert calls[0] == ["run", "--rm", "my-oracle", "locale", "-a"]
  assert calls[1][0..4] == ["run", "--rm", "my-oracle", "sh"] and calls[1][4] == "-c" and calls[1][6] == "sh"
  assert calls[1][7..] == [@names, @aliases]
  assert calls[2] == ["run", "--rm", "my-oracle", "readelf", "-n", "/lib/x86_64-linux-gnu/libc.so.6"]
  assert calls[3] == ["run", "--rm", "my-oracle", "sort", "--version"]
  assert calls[4] == ["run", "--rm", "my-oracle", "locale", "--version"]
}

type Defect = {label: Str, message: Str}

# Changes the oracle's answers in `dir` the way `label` names.
proc spoil(dir: Path, label: Str) [fs, error] {
  match label {
    "unsorted" => {
      let names = fp"{dir}/names".read_lines()?
      fp"{dir}/names".write(f"{names[1]}\n{names[0]}\n{names[2..].join("\n")}\n")
    }
    "duplicate" => {
      let names = fp"{dir}/names".read_lines()?
      fp"{dir}/names".write(f"{names[0]}\n{names[0]}\n{names[1..].join("\n")}\n")
    }
    "diagnostic" => fp"{dir}/stderr".write("diag\n")
    "exit" => fp"{dir}/exit".write("3")
    "disagree" => fp"{dir}/loc/C.raw".write(unkeyed("X", "", MONTHS))
    "alias" => {
      fp"{dir}/loc/C.UTF-8.keyed".write(keyed(",", "", MONTHS))
      fp"{dir}/loc/C.UTF-8.raw".write(unkeyed(",", "", MONTHS))
    }
    "coreutils" => fp"{dir}/coreutils".write("sort (GNU coreutils) 9.11\n")
    "build" => fp"{dir}/notes".write("no notes\n")
    "months" => {
      fp"{dir}/loc/POSIX.keyed".write(keyed(".", "", "Jan;Feb;Mar;Apr;May;Jun;Jul;Aug;Sep;Oct;Nov"))
      fp"{dir}/loc/POSIX.raw".write(unkeyed(".", "", "Jan;Feb;Mar;Apr;May;Jun;Jul;Aug;Sep;Oct;Nov"))
    }
    else => fail f"unknown defect {label}"
  }
}

test test_each_defect_of_the_oracle_is_refused_with_its_own_message { |ctx|
  let defects = [
    Defect(label: "unsorted", message: "locale inventory must be unique and sorted"),
    Defect(label: "duplicate", message: "locale inventory must be unique and sorted"),
    Defect(label: "diagnostic", message: "oracle diagnostic for locale -a: diag"),
    Defect(label: "exit", message: "oracle locale -a exited 3"),
    Defect(label: "disagree", message: "keyed/unkeyed metadata disagree for C"),
    Defect(label: "alias", message: "alias C.UTF-8 differs from C.utf8"),
    Defect(label: "coreutils", message: "unexpected GNU oracle: sort (GNU coreutils) 9.11"),
    Defect(label: "build", message: "libc build ID missing"),
    Defect(label: "months", message: "incomplete locale metadata for POSIX"),
  ]
  for defect in defects {
    let root = fixture(ctx, f"locale-{defect.label}", SMALL)?
    spoil(fp"{root}/oracle", defect.label)
    let out = run_script(ctx, root, [])?
    assert out.status.exited_with(1), f"{defect.label}: {out.stderr}"
    assert defect.message in out.stderr, f"{defect.label}: {out.stderr}"
    assert out.stdout == "", f"{defect.label}: {out.stdout}"
    assert fp"{root}/src/modules/locale/data.json".read_text()? == "{}\n", f"{defect.label} wrote the data file"
  }
}
