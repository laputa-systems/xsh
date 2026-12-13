##! Differential cases for the sed applet: fixtures and the case table.
##!
##! Every case runs `sed ARGS` in a fresh copy of the fixtures, with the extra links, modes and directories that
##! regenerate.xsh creates, and records status, stdout, stderr and the state of the files named in `show`.

## One file of the fixture tree, by its path relative to the tree.
export type Fixture = {name: Str, data: Bytes}

## One row of cases.jsonl. `env` holds `NAME=VALUE` words in the order they were given; `skip` names why the native
## test does not compare the row, or is empty.
export type Case = {
  name: Str,
  args: List[Str],
  stdin: Str,
  show: List[Str],
  env: List[Str],
  setup: List[Str],
  skip: Str,
}

# A case before its family is numbered.
type Draft = {family: Str, args: List[Str], stdin: Str, show: List[Str], env: List[Str], setup: List[Str]}

# Each command against input shapes.
const inputs = [["a.txt"], ["nonl.txt"], ["empty.txt"], ["nonl.txt", "a.txt"], ["bin.bin"]]

const scripts = [
  "p",
  "-n;p",
  "d",
  "2d",
  "$d",
  "2q",
  "2Q",
  "q",
  "Q",
  "q7",
  "2Q9",
  "$!N",
  "N",
  "$!N;P;D",
  "N;P;D",
  r"N;N;s/\n/+/g",
  "n",
  "n;d",
  "$!n;s/./X/",
  "2n;p",
  "G",
  "H;$!d;x",
  "x",
  "x;G",
  "h;G",
  "g",
  "1h;2g",
  "1!G;h;$!d",
  "H;x",
  "2{h;d};\${G}",
  "=",
  "-n;=",
  "-n;l",
  "l",
  "l 3",
  "z",
  "z;G",
  "F",
  "2F",
  "s/./X/",
  "s/$/!/",
  "s/^/>/",
  "y/abt/ABT/",
  "1i\\\nins",
  "$a\\\napp",
  "2c\\\nchg",
  "$c\\\nchg",
  "1,2c\\\nchg",
  r"$!{$!N};s/\n/-/",
  "2,3p",
  "2,3!p",
  "/a/,/e/{p;p}",
  "$p",
  "1~2p",
  "w out.txt",
  "r rfile.txt",
  "R rfile.txt",
  "2r rnonl.txt",
  "$r rnonl.txt",
  "W out.txt",
  "N;W out.txt",
  "a x",
  "i x",
  "c x",
  "2!d",
  "1!G;h;$!d",
  r":a;N;$!ba;s/\n/,/g",
  "$!{h;d};H;x",
  "/a/{N;N;d}",
  "2{N;D}",
  "s/a/&&/;P;D",
]

# Substitution.
const subs = [
  "s/a/X/",
  "s/a/X/g",
  "s/a/X/2",
  "s/a/X/2g",
  "s/A/X/",
  "s/A/X/i",
  "s/A/X/I",
  "s/a/X/gI",
  "s/a/X/Ig",
  "s/a/X/p",
  "s/a/X/gp",
  "s/a/X/pg",
  "s/a/X/3",
  "s/a/X/9",
  "s/a/X/10",
  "s/a/X/100",
  "s/a/X/1",
  "s/a/X/w out.txt",
  "s/a/X/gw out.txt",
  "s/a/X/pw out.txt",
  "s/a/X/w /dev/stdout",
  "s/./X/",
  "s/./X/g",
  "s/.*/X/",
  "s/.*/X/g",
  "s/x*/-/g",
  "s/x*/-/2",
  "s/a*/-/g",
  "s/a*/-/2",
  "s/a*/-/3g",
  "s/b*/-/g",
  r"s/\(a\)*/[\1]/g",
  "s/^/>/",
  "s/$/</",
  "s/^/>/g",
  "s/$/</g",
  "s/^a/X/g",
  "s/a$/X/g",
  r"s/a\|e/X/g",
  r"s/\<./X/g",
  r"s/.\>/X/g",
  r"s/\b/|/g",
  r"s/\B/|/g",
  r"s/\w\+/[&]/g",
  r"s/\W/_/g",
  r"s/\s/_/g",
  r"s/\S\+/<&>/",
  r"s/[[:alpha:]]\+/W/",
  "s/[^[:alpha:]]/_/g",
  "s/[[:upper:]]/u/g",
  "s/[a-c]/X/g",
  "s/[]a]/X/g",
  "s/[^]a]/X/g",
  "s/[a-]/X/g",
  r"s/[\n]/X/g",
  r"s/[\.]/X/g",
  "s/[.]/X/g",
  "s/[*]/X/g",
  r"s/\./X/g",
  r"s/\*/X/g",
  r"s/a\{2\}/X/",
  r"s/a\{1,\}/X/g",
  r"s/a\{,2\}/X/g",
  r"s/a\{0\}/X/g",
  r"s/\(a\)\(.\)/\2\1/",
  r"s/\(a\)\(.\)/\2\1\0/",
  r"s/\(.\)\1/<\1>/g",
  r"s/\(a\)\|b/[\1]/g",
  r"s/\(\(a\)\(b\)\)/\3\2\1/",
  r"s/a/\n/",
  r"s/a/\t/",
  r"s/a/\\/",
  r"s/a/\//",
  "s/a/&&/",
  r"s/a/\&/",
  "s/a/[&]/g",
  r"s/a/\x41/",
  r"s/a/\x26/",
  r"s/a/\d065/",
  r"s/a/\o101/",
  r"s/a/\cA/",
  r"s/a/\a\f\v\r/",
  r"s/a/\q/",
  r"s/a/\1/",
  r"s/\(a\)/\2/",
  r"s/a/\U&/",
  r"s/a/\U&x/g",
  r"s/.*/\U&/",
  r"s/.*/\L&/",
  r"s/\(.\)\(.*\)/\U\1\E\2/",
  r"s/\(.\)\(.*\)/\u\1\2/",
  r"s/.*/\u&/",
  r"s/.*/\l&/",
  r"s/\w\+/\u&/g",
  r"s/\w\+/\U\l&/g",
  r"s/.*/\L\u&/",
  r"s/\(a\)\(l\)/\U\1\E\2/",
  r"s/a/\Ux\Ey/",
  r"s/a/\ux\ly/",
  r"s/\(a\)\(l\)/\u\1\u\2/",
  r"s/.*/\U&\E-\L&/",
  r"s/.\{3\}/\U&\n/",
  "s/a/x\\\ny/",
  r"s/\(a\)/\U\n\1/",
  "s,a,X,",
  "s|a|X|",
  "s#a#X#",
  "s a X ",
  "s:a:X:g",
  "s_a_X_",
  "s.a.X.",
  r"s.a\.b.X.",
  "s*a*X*",
  r"s*a\*b*X*",
  "s+a+X+",
  r"s+a\+b+X+",
  r"s|a\|b|X|",
  r"s/a\/b/X/",
  r"s/a/\//",
  r"s,a\,b,X,",
  "sxaxXx",
  "s1a1X1",
  "s!a!X!",
  "s&a&X&",
  r"s&a&\&&",
  "s/a/b/;s//c/",
  "s/b/B/;s//C/g",
  r"s/\n/X/",
  r"N;s/\n/X/",
  "N;s/^/X/g",
  "N;s/^/X/mg",
  "N;s/$/X/mg",
  "N;s/$/X/g",
  "N;s/^b/X/",
  "N;s/^b/X/m",
  "N;s/^b/X/M",
  "N;s/a$/X/M",
  r"N;s/\`a/X/Mg",
  r"N;s/\'/X/Mg",
  r"N;s/a\'/X/M",
  "N;s/.*/X/",
  "N;s/.*/X/M",
  "N;s/.*/X/Mg",
  "N;s/[^x]*/X/",
  "N;s/a.b/X/",
  r"N;s/a\nb/X/",
  r"N;N;s/\n/+/2",
  r"N;N;s/\n/+/g",
  r"G;s/\n/+/",
  "G;s/^$/E/",
  "x;s/^$/E/;x",
  r"H;x;s/\n/,/g;x",
  "s/a/X/;s/e/Y/",
  "s/a/X/;ta;s/$/ !/;:a",
  "s/a/X/ ; s/e/Y/",
  "s/a/X/\ns/e/Y/",
  "s/a/X/}",
  "{s/a/X/}",
  "{s/a/X/;}",
  "s/a/X/;;s/e/Y/",
  "s/a/X/ p",
  "s/a/X/g p",
  "s/a/X/gg",
  "s/a/X/pp",
  "s/a/X/2 3",
  "s/a/X/2p3",
  "s/a/X/0",
  "s/a/X/0g",
  "s/a/X/q",
  "s/a/X/w",
  "s/a/X/gw",
  "s/a/X/mM",
  "s/a/X/ii",
  "s/a/X/gIm",
  "s/a/X",
  "s/a",
  "s/",
  "s",
  "s//X/",
  r"s/\(/X/",
  r"s/\)/X/",
  r"s/a\{/X/",
  r"s/a\{1/X/",
  "s/[/X/",
  "s/[a/X/",
  "s/a/\\",
  "s/a/X\\",
  "s/a/X\\\n",
  "s/*/X/",
  r"s/\(*\)/X/",
  "s/a**/X/",
  "s/^*/X/",
  r"s/\(^a\)/X/",
  r"s/a\|*b/X/",
  r"s/\+/X/",
  r"s/a\?/X/",
  r"s/\?/X/",
  r"s/a\{1,2\}\{2\}/X/",
  r"s/\(a\)\{2\}/X/",
  "s/[[:alpha:]/X/",
  "s/[[.a.]]/X/",
  "s/[[=a=]]/X/",
  r"s/a/\0/",
  r"s/a/\00/",
  r"s/a/\1\2/",
  r"s/\(a\)\(b\)\(c\)\(d\)\(e\)\(f\)\(g\)\(h\)\(i\)/\9/",
  "s/a/b/I;s//c/",
]

# GNU 4.10 selects only the lines up to the end line when a numeric start was
# consumed by an earlier command (`2d;2,1p` selects nothing at line 3); the
# pinned BusyBox suite ("sed 2d;2,1p (gnu compat)", "sed with N skipping lines
# past ranges on next cmds") requires a once-only match on the first line past.
const busybox_conflicts = [
  "addr-215",
  "addr-216",
  "passed-017",
  "passed-018",
  "passed-023",
  "passed-024",
  "passed-027",
  "passed-028",
  "passed-051",
  "passed-052",
]

## The fixture tree every case starts from.
export pure fixtures() -> List[Fixture] {
  [
    {name: "a.txt", data: b"alpha\nbeta\ngamma\ndelta\nepsilon\n"},
    {name: "n.txt", data: bytes.from_text([f"{line}\n" for line in range(1, 11)].join(""))},
    {name: "nonl.txt", data: b"x\ny\nz"},
    {name: "empty.txt", data: b""},
    {name: "one.txt", data: b"only\n"},
    {name: "onenl.txt", data: b"only"},
    {name: "blank.txt", data: b"\n\n\n"},
    {name: "crlf.txt", data: b"a\r\nb\r\nc\r\n"},
    {name: "bin.bin", data: b"a\0b\nc\0\0d\n\xff\xfe\n"},
    {name: "latin1.txt", data: b"caf\xe9\nna\xefve\n"},
    {name: "utf8.txt", data: b"caf\xc3\xa9\nna\xc3\xafve\n\xc3\xbcber\nstra\xc3\x9fe\n"},
    {name: "long.txt", data: bytes.from_text(["abcdefghij" for copy in range(30)].join("") + "\nshort\n")},
    {name: "words.txt", data: b"hello world\nfoo bar baz\nThe Quick brown FOX\nfoo\n"},
    {name: "dup.txt", data: b"aaa\nabab\nabcabc\n\nx  y\nfoo\n"},
    {name: "multi.txt", data: b"a b\nc d\ne f\ng h\n"},
    {name: "ctl.txt", data: b"tab\there\nback\\slash\nbell\x07\x1b\x7f\nend\n"},
    {name: "re.txt", data: b"a.b\na*b\n[x]\n(y)\na+b\nab\naab\naaab\n^a$\nfoo|bar\n"},
    {name: "csv.txt", data: b"name,age,city\nann,30,paris\nbob,25,rome\n"},
    {name: "path.txt", data: b"/usr/local/bin\n/etc/passwd\nrelative/path\n"},
    {name: "rfile.txt", data: b"R1\nR2\n"},
    {name: "cmds.txt", data: b"echo one\nprintf 'a\\nb\\n'\ntrue\n"},
    {name: "rnonl.txt", data: b"RR"},
    {name: "d/f.txt", data: b"in dir\n"},
    {name: "rodir/f.txt", data: b"read only dir\n"},
    {name: "noaccess.txt", data: b"secret\n"},
    {name: "ro.txt", data: b"readonly\n"},
    {name: "s_p.sed", data: b"p\n"},
    {name: "s_nonl.sed", data: b"s/a/A/"},
    {name: "s_n.sed", data: b"#n\n2p\n"},
    {name: "s_n2.sed", data: b"#no\n2p\n"},
    {name: "s_nx.sed", data: b"#n\np\n"},
    {name: "s_text.sed", data: b"1i\\\nfirst\n2a\\\nsecond\\\nthird\n3c\\\nchanged\n$a end\n"},
    {name: "s_cmt.sed", data: b"# comment\n/a/ { # trailing\n  s/a/A/ # x\n  p\n}\n"},
    {name: "s_multi.sed", data: b"s/a/b/\ns/b/c/;s/c/d/\n\n  p\n"},
    {name: "s_blk.sed", data: b"/e/{\n  n\n  d\n}\n"},
    {name: "s_crlf.sed", data: b"p\r\n"},
    {name: "s_label.sed", data: b":a\ns/aa/a/\nta\n"},
    {name: "s_bad.sed", data: b"p\nk\n"},
    {name: "s_bad2.sed", data: b"s/a/b\n"},
    {name: "s_open.sed", data: b"1{\np\n"},
    {name: "s_y.sed", data: b"y/abc/xyz/\n"},
    {name: "s_w.sed", data: b"w out.txt\n"},
    {name: "s_r.sed", data: b"r rfile.txt\n"},
    {name: "s_q.sed", data: b"2q5\n"},
    {name: "s_sub.sed", data: b"s/\\(a\\)\\(l\\)/\\2\\1/\n"},
  ]
}

pure add(
  family: Str,
  args: List[Str],
  stdin = "",
  show: List[Str] = [],
  environment: List[Str] = [],
  setup: List[Str] = [],
) -> Draft {
  {family: family, args: args, stdin: stdin, show: show, env: environment, setup: setup}
}

# Substitution escapes and delimiters that interact with brackets, plus the
# append queue across D restarts.
pure escape_cases() -> List[Draft] {
  var out: List[Draft] = [
    add("esc", [script, "re.txt"])
    for script in [
      r"s/.*/\u\L&/",
      r"s/.*/\l\U&/",
      r"s/\(.\)\(.*\)/\u\1\U\2/",
      r"s/\x5e/X/",
      r"s/a\x2e/X/",
      r"s/\x2a/X/",
      r"s/[\/]/X/",
      "s/[/]/X/",
      "s/[^/]/X/",
      "s/[]/]/X/",
      r"s/[a\]/X/",
      "s/[[:alpha:]/]/X/",
      "s/[[:alpha:]]/X/",
      r"s/\./X/",
      r"s/\[x\]/X/",
      r"s/a\{1,\}/X/g",
      r"s/\(foo\|bar\)/[\1]/",
    ]
  ]
  out += [add("esc", [r"N;s/[\n]/X/", "a.txt"])]
  out += [add("esc", [r"N;s/[^\n]*\n//", "a.txt"])]
  for script in [
    "$!N;a foo\nP;D",
    "N;a X\nP;D",
    "N;i\\\nI\nP;D",
    "N;r rfile.txt\nP;D",
    "N;=;P;D",
    "$!N;P;D;a x",
    "2{a foo\nD}",
    "1{N;a foo\nD}",
  ] {
    out += [add("queue", [script, "a.txt"])]
  }

  out += [add("exit", ["q5", "missing.txt", "one.txt"])]
  out += [add("exit", ["-n", "$p", "missing.txt", "one.txt"])]
  out += [add("exit", ["2q", "a.txt", "missing.txt"])]
  out += [add("exit", ["-s", "2q7", "a.txt", "missing.txt"])]
  out += [add("ip", ["-ibk_*", "s/i/I/", "d/f.txt"], show: ["d/f.txt", "bk_d/f.txt", "d/bk_f.txt", "bk_f.txt"])]
  out
}

# Option parsing and operand handling.
pure option_cases() -> List[Draft] {
  var out: List[Draft] = []
  for args in [
    ["-n", "2p", "a.txt"],
    ["--quiet", "2p", "a.txt"],
    ["--silent", "2p", "a.txt"],
    ["--quie", "2p", "a.txt"],
    ["-n", "-e", "2p", "-e", "4p", "a.txt"],
    ["-ne", "2p", "a.txt"],
    ["-n", "--expression=3p", "a.txt"],
    ["-n", "--expression", "3p", "a.txt"],
    ["-n", "--expr=3p", "a.txt"],
    ["-n", "-f", "s_p.sed", "a.txt"],
    ["-n", "--file=s_p.sed", "a.txt"],
    ["-n", "--file", "s_p.sed", "a.txt"],
    ["-nf", "s_p.sed", "a.txt"],
    ["-f", "s_nonl.sed", "a.txt"],
    ["-f", "s_n.sed", "a.txt"],
    ["-f", "s_n2.sed", "a.txt"],
    ["-f", "s_nx.sed", "a.txt"],
    ["-e", "#n", "-e", "p", "a.txt"],
    ["#n\np", "a.txt"],
    ["#n", "a.txt"],
    ["-f", "s_text.sed", "a.txt"],
    ["-f", "s_cmt.sed", "a.txt"],
    ["-f", "s_multi.sed", "a.txt"],
    ["-f", "s_blk.sed", "a.txt"],
    ["-f", "s_crlf.sed", "a.txt"],
    ["-f", "s_label.sed", "dup.txt"],
    ["-f", "s_y.sed", "a.txt"],
    ["-f", "s_sub.sed", "a.txt"],
    ["-f", "s_p.sed", "-e", "s/a/X/", "a.txt"],
    ["-e", "s/a/X/", "-f", "s_p.sed", "a.txt"],
    ["-E", "s/(a|e)+/<&>/g", "a.txt"],
    ["-r", "s/(a|e)+/<&>/g", "a.txt"],
    ["--regexp-extended", "s/(a|e)+/<&>/g", "a.txt"],
    ["-n", "-E", "/^(al|be)/p", "a.txt"],
    [r"s/a\+/<&>/g", "a.txt"],
    ["--posix", r"s/a\+/<&>/g", "a.txt"],
    ["-E", "s/a{2}/X/", "dup.txt"],
    [r"s/a\{2\}/X/", "dup.txt"],
    ["-s", "-n", "$p", "a.txt", "n.txt"],
    ["--separate", "-n", "$p", "a.txt", "n.txt"],
    ["-n", "$p", "a.txt", "n.txt"],
    ["-s", "-n", "1p", "a.txt", "n.txt"],
    ["-s", "-n", "F;=", "a.txt", "n.txt"],
    ["-n", "F;1=", "a.txt", "n.txt"],
    ["-s", "2,3d", "a.txt", "n.txt"],
    ["-s", "/gamma/,/3/d", "a.txt", "n.txt"],
    ["/gamma/,/3/d", "a.txt", "n.txt"],
    ["-z", r"s/\n/,/g", "a.txt"],
    ["--null-data", r"s/\n/,/g", "a.txt"],
    ["-z", "s/^/>/", "bin.bin"],
    ["-z", "-n", "l", "bin.bin"],
    ["-z", "=", "bin.bin"],
    ["-z", "$!N;P;D", "a.txt"],
    ["-z", "p", "nonl.txt"],
    ["-z", "G", "a.txt"],
    ["-z", "-s", "-n", "$=", "a.txt", "n.txt"],
    ["-u", "2q", "a.txt"],
    ["--unbuffered", "2q", "a.txt"],
    ["-n", "l", "long.txt"],
    ["-n", "-l", "20", "l", "long.txt"],
    ["-n", "--line-length=20", "l", "long.txt"],
    ["-n", "-l", "1", "l", "long.txt"],
    ["-n", "-l", "0", "l", "long.txt"],
    ["-n", "-l", "2", "l", "a.txt"],
    ["-n", "l 5", "a.txt"],
    ["-n", "l 0", "long.txt"],
    ["-n", "l 1", "a.txt"],
    ["-n", "l;l 3", "ctl.txt"],
    ["-n", "-l", "x", "l", "a.txt"],
    ["-b", "p", "a.txt"],
    ["--binary", "p", "a.txt"],
    ["--follow-symlinks", "p", "a.txt"],
    ["--sandbox", "p", "a.txt"],
    ["--sandbox", "w out.txt", "a.txt"],
    ["--sandbox", "r rfile.txt", "a.txt"],
    ["--sandbox", "s/a/b/w out.txt", "a.txt"],
    ["--sandbox", "e echo hi", "a.txt"],
    ["--sandbox", "s/a/b/e", "a.txt"],
    ["p", "-n", "a.txt"],
    ["--", "p", "a.txt"],
    ["-n", "--", "p", "a.txt"],
    ["-n", "-s", "-e", "p", "--", "a.txt"],
    ["-n", "--", "-p", "a.txt"],
    ["-x", "p", "a.txt"],
    ["--bogus", "p", "a.txt"],
    ["-e"],
    ["-f"],
    ["--expression"],
    ["-l"],
    ["--line-length"],
    ["-n", "--s", "p", "a.txt"],
    ["--in", "p", "a.txt"],
    [],
    ["-n"],
    ["-e", "p"],
    ["-s"],
    ["-E"],
    ["--debug", "-n", "p", "a.txt"],
    ["p", "a.txt", "-s", "n.txt"],
    ["-nsE", "$p", "a.txt", "n.txt"],
  ] {
    out += [add("opt", args, stdin: if "a.txt" not in args { "a.txt" } else { "" })]
  }

  for args in [["--version"], ["--help"], ["-n", "--version"], ["--ver"], ["--he"]] {
    out += [add("opt-info", args)]
  }

  out
}

# Operand handling: stdin, "-", missing and unusual files.
pure operand_and_command_cases() -> List[Draft] {
  var out: List[Draft] = [
    add("io", args, stdin:)
    for {args, stdin} in [
      {args: ["p"], stdin: "a.txt"},
      {args: ["p", "-"], stdin: "a.txt"},
      {args: ["-n", "$="], stdin: "n.txt"},
      {args: ["p", "-", "one.txt"], stdin: "a.txt"},
      {args: ["p", "one.txt", "-"], stdin: "a.txt"},
      {args: ["-s", "-n", "F", "-", "one.txt"], stdin: "a.txt"},
      {args: ["-n", "F", "-"], stdin: "a.txt"},
      {args: ["-n", "F", "a.txt"], stdin: ""},
      {args: ["p", "-", "-"], stdin: "a.txt"},
      {args: ["p"], stdin: "empty.txt"},
      {args: ["$!d"], stdin: "nonl.txt"},
      {args: ["p", "missing.txt"], stdin: ""},
      {args: ["p", "missing.txt", "one.txt"], stdin: ""},
      {args: ["p", "one.txt", "missing.txt"], stdin: ""},
      {args: ["-n", "$p", "one.txt", "missing.txt"], stdin: ""},
      {args: ["-n", "$p", "missing.txt", "one.txt", "empty.txt"], stdin: ""},
      {args: ["-n", "$p", "a.txt", "empty.txt"], stdin: ""},
      {args: ["-n", "$p", "empty.txt", "a.txt", "empty.txt"], stdin: ""},
      {args: ["-n", "$p", "a.txt", "empty.txt", "missing.txt"], stdin: ""},
      {args: ["p", "d"], stdin: ""},
      {args: ["p", "d", "one.txt"], stdin: ""},
      {args: ["p", "noaccess.txt"], stdin: ""},
      {args: ["p", "noaccess.txt", "one.txt"], stdin: ""},
      {args: ["p", "link.txt"], stdin: ""},
      {args: ["p", "dangling"], stdin: ""},
      {args: ["p", "dirlink"], stdin: ""},
      {args: ["p", ""], stdin: ""},
      {args: ["-n", "p", "one.txt", "one.txt"], stdin: ""},
      {args: ["p", "nonl.txt", "nonl.txt"], stdin: ""},
      {args: ["-s", "p", "nonl.txt", "nonl.txt"], stdin: ""},
      {args: ["-n", "$p", "nonl.txt", "one.txt"], stdin: ""},
      {args: ["$a end", "nonl.txt"], stdin: ""},
      {args: ["$a end", "nonl.txt", "onenl.txt"], stdin: ""},
      {args: ["p", "crlf.txt"], stdin: ""},
      {args: ["-n", "l", "crlf.txt"], stdin: ""},
      {args: ["s/$/X/", "crlf.txt"], stdin: ""},
      {args: ["s/.$//", "crlf.txt"], stdin: ""},
      {args: ["p", "bin.bin"], stdin: ""},
      {args: ["-n", "l", "bin.bin"], stdin: ""},
      {args: ["s/a/X/", "bin.bin"], stdin: ""},
      {args: [r"s/\xff/FF/", "bin.bin"], stdin: ""},
      {args: ["s/b/B/", "latin1.txt", "utf8.txt"], stdin: ""},
      {args: ["-n", "l", "latin1.txt"], stdin: ""},
      {args: ["-n", "l", "utf8.txt"], stdin: ""},
      {args: ["s/./X/g", "latin1.txt"], stdin: ""},
      {args: ["s/./X/g", "utf8.txt"], stdin: ""},
      {args: ["y/é/e/", "utf8.txt"], stdin: ""},
      {args: ["-n", "$=", "a.txt", "n.txt", "nonl.txt"], stdin: ""},
      {args: ["-n", "$=", "blank.txt"], stdin: ""},
      {args: ["s/^$/E/", "blank.txt"], stdin: ""},
      {args: [r"N;N;s/\n/+/g", "blank.txt"], stdin: ""},
      {args: ["-n", "l", "long.txt"], stdin: ""},
      {args: ["s/j/J/3", "long.txt"], stdin: ""},
    ]
  ]
  for script in scripts {
    let quiet = script.starts_with("-n;")
    let body = if quiet { script[3..] } else { script }
    for files in inputs {
      let args = [@if quiet { ["-n"] } else { [] }, body, @files]
      let show = if "out.txt" in body { ["out.txt"] } else { [] }
      out += [add("cmd", args, show:)]
    }
  }

  out
}

# Commands with special argument shapes.
pure syntax_and_address_cases() -> List[Draft] {
  var out: List[Draft] = []
  for {args, show} in [
    {args: ["1r rfile.txt", "a.txt"], show: []},
    {args: ["r missing.txt", "a.txt"], show: []},
    {args: ["2R rfile.txt", "a.txt"], show: []},
    {args: ["R rfile.txt", "a.txt"], show: []},
    {args: ["R missing.txt", "a.txt"], show: []},
    {args: ["r rfile.txt\np", "a.txt"], show: []},
    {args: ["-e", "r rfile.txt", "-e", "p", "a.txt"], show: []},
    {args: ["1R rfile.txt\n1R rfile.txt\n1R rfile.txt", "a.txt"], show: []},
    {args: ["R rfile.txt\nR rfile.txt", "a.txt"], show: []},
    {args: ["2{r rfile.txt\nd}", "a.txt"], show: []},
    {args: ["2{a foo\nd}", "a.txt"], show: []},
    {args: ["2{a foo\nn}", "a.txt"], show: []},
    {args: ["2{a foo\nN}", "a.txt"], show: []},
    {args: ["2{a foo\nq}", "a.txt"], show: []},
    {args: ["2{r rfile.txt\nq}", "a.txt"], show: []},
    {args: ["2{a foo\nQ}", "a.txt"], show: []},
    {args: ["$!{a foo\nn}", "a.txt"], show: []},
    {args: ["-n", "$!{a foo\nn}", "a.txt"], show: []},
    {args: ["a foo\ni bar", "a.txt"], show: []},
    {args: ["1a\\\nfoo\\\nbar", "a.txt"], show: []},
    {args: [r"1a\foo", "a.txt"], show: []},
    {args: [r"1a\  foo", "a.txt"], show: []},
    {args: ["1a   foo", "a.txt"], show: []},
    {args: ["1a\\\n  foo", "a.txt"], show: []},
    {args: ["1a foo\\\nbar", "a.txt"], show: []},
    {args: [r"1a foo\nbar", "a.txt"], show: []},
    {args: [r"1a foo\tbar", "a.txt"], show: []},
    {args: [r"1a foo \\ bar", "a.txt"], show: []},
    {args: ["1a\\", "a.txt"], show: []},
    {args: ["1a", "a.txt"], show: []},
    {args: ["1i\\", "a.txt"], show: []},
    {args: ["$!{1a foo\n}", "a.txt"], show: []},
    {args: ["1{a foo\n}", "a.txt"], show: []},
    {args: ["1{a foo}", "a.txt"], show: []},
    {args: ["1{i foo;p}", "a.txt"], show: []},
    {args: ["1a foo;p", "a.txt"], show: []},
    {args: ["1a\\\nfoo;p", "a.txt"], show: []},
    {args: ["1c\\\nfoo\\\nbar", "a.txt"], show: []},
    {args: ["2,4c foo", "a.txt"], show: []},
    {args: ["2,4c foo", "a.txt", "n.txt"], show: []},
    {args: ["-n", "2,4c foo", "a.txt"], show: []},
    {args: ["2,4!c foo", "a.txt"], show: []},
    {args: ["/beta/,/delta/c foo", "a.txt"], show: []},
    {args: ["/beta/,/nomatch/c foo", "a.txt"], show: []},
    {args: ["$!N;2,3c foo", "a.txt"], show: []},
    {args: ["2{c foo\n}", "a.txt"], show: []},
    {args: ["2,3{c foo\n}", "a.txt"], show: []},
    {args: ["2c foo\n3d", "a.txt"], show: []},
    {args: ["c foo", "a.txt"], show: []},
    {args: ["i\\\n", "a.txt"], show: []},
    {args: ["$i foo", "empty.txt"], show: []},
    {args: ["1i foo", "empty.txt"], show: []},
    {args: ["a foo", "empty.txt"], show: []},
    {args: ["$!N;$!D", "a.txt"], show: []},
    {args: ["N;N;D", "a.txt"], show: []},
    {args: ["$!N;P;D", "n.txt"], show: []},
    {args: ["D", "a.txt"], show: []},
    {args: ["N;D", "a.txt"], show: []},
    {args: ["N;N;N;N;N;N", "a.txt"], show: []},
    {args: ["N;N;N;N;N;N", "a.txt"], show: []},
    {args: ["--posix", "N;N;N;N;N;N", "a.txt"], show: []},
    {args: ["-n", "N;N;N;N;N;N;p", "a.txt"], show: []},
    {args: [r"$!N;s/\n/ /", "a.txt"], show: []},
    {args: ["N;N;N;l;d", "a.txt"], show: []},
    {args: ["x;p;x", "a.txt"], show: []},
    {args: ["G;G", "a.txt"], show: []},
    {args: ["1h;2,3H;$G", "a.txt"], show: []},
    {args: ["$!d;g", "a.txt"], show: []},
    {args: ["q;p", "a.txt", "n.txt"], show: []},
    {args: ["2q;p", "nonl.txt"], show: []},
    {args: ["3q", "nonl.txt"], show: []},
    {args: ["q256", "a.txt"], show: []},
    {args: ["q 3", "a.txt"], show: []},
    {args: ["Q 3", "a.txt"], show: []},
    {args: ["q3;p", "a.txt"], show: []},
    {args: ["2{q4}", "a.txt"], show: []},
    {args: ["2,3q", "a.txt"], show: []},
    {args: ["=", "nonl.txt"], show: []},
    {args: ["-n", "=;p", "nonl.txt"], show: []},
    {args: ["1!G;h;$!d", "nonl.txt"], show: []},
    {args: ["G", "nonl.txt"], show: []},
    {args: ["$!N;P;D", "nonl.txt"], show: []},
    {args: ["s/x/X/;$!d", "nonl.txt"], show: []},
    {args: ["w /dev/stdout", "a.txt"], show: []},
    {args: ["-n", "w /dev/stdout", "a.txt"], show: []},
    {args: ["w /dev/stderr", "one.txt"], show: []},
    {args: ["-n", "s/a/X/w /dev/stdout", "a.txt"], show: []},
    {args: ["s/a/X/w /dev/stderr", "one.txt"], show: []},
    {args: ["-n", "/a/w out.txt", "a.txt"], show: ["out.txt"]},
    {args: ["-n", "w out.txt\nw out.txt", "one.txt"], show: ["out.txt"]},
    {args: ["-n", "/e/w out.txt", "nonl.txt"], show: ["out.txt"]},
    {args: ["-n", "$w out.txt", "nonl.txt"], show: ["out.txt"]},
    {args: ["-n", "$w out.txt", "nonl.txt", "a.txt"], show: ["out.txt"]},
    {args: ["w out.txt;p", "one.txt"], show: ["out.txt"]},
    {args: ["-n", "w out.txt\np", "one.txt"], show: ["out.txt"]},
    {args: ["-n", "w nodir/out.txt", "one.txt"], show: ["nodir/out.txt"]},
    {args: ["-n", "w rodir/out.txt", "one.txt"], show: []},
    {args: ["-n", "w d", "one.txt"], show: []},
    {args: ["-n", "w a.txt", "one.txt"], show: ["a.txt"]},
    {args: ["-n", "w ", "one.txt"], show: []},
    {args: ["-n", "W out.txt", "a.txt"], show: ["out.txt"]},
    {args: ["-n", "N;N;W out.txt", "a.txt"], show: ["out.txt"]},
    {args: ["-n", "N;W /dev/stdout", "a.txt"], show: []},
    {args: ["r /dev/stdin", "one.txt"], show: []},
    {args: ["R /dev/stdin", "a.txt"], show: []},
    {args: ["-n", "$=", "a.txt"], show: []},
    {args: ["-n", "2{=;p}", "a.txt"], show: []},
    {args: ["-n", "/a/=", "a.txt"], show: []},
    {args: [r"y/abc/\n\t\\/", "a.txt"], show: []},
    {args: [r"y/a\nb/xyz/", "a.txt"], show: []},
    {args: [r"N;y/\n/,/", "a.txt"], show: []},
    {args: [r"y,a\,b,xyz,", "a.txt"], show: []},
    {args: [r"y/a/\//", "a.txt"], show: []},
    {args: [r"y/\//a/", "path.txt"], show: []},
    {args: [r"y|/|\||", "path.txt"], show: []},
    {args: ["y/abc/xyz/g", "a.txt"], show: []},
    {args: ["y/abc/xy/", "a.txt"], show: []},
    {args: ["y/ab/x/", "a.txt"], show: []},
    {args: ["y/abc/xyz", "a.txt"], show: []},
    {args: ["y/a-c/x-z/", "a.txt"], show: []},
    {args: ["y/[a]/(b)/", "re.txt"], show: []},
    {args: ["y/aa/xy/", "a.txt"], show: []},
    {args: [r"y/\n/X/", "a.txt"], show: []},
    {args: [r"y/a/\x/", "a.txt"], show: []},
    {args: [r"y/\a/x/", "a.txt"], show: []},
    {args: [r":a;s/^\(.\{1,5\}\)$/ \1/;ta", "a.txt"], show: []},
    {args: [r":a;N;$!ba;s/\n/ /g", "a.txt"], show: []},
    {args: ["-n", r":a;N;$!ba;s/\n/ /gp", "a.txt"], show: []},
    {args: [r":a;$!{N;ba};s/\n/,/g", "a.txt"], show: []},
    {args: ["b end;s/a/X/;:end", "a.txt"], show: []},
    {args: ["b;s/a/X/", "a.txt"], show: []},
    {args: [":a\nb a", "empty.txt"], show: []},
    {args: ["/a/b skip;s/./X/;:skip", "a.txt"], show: []},
    {args: ["s/a/X/;t done;s/./Y/;:done", "a.txt"], show: []},
    {args: ["s/a/X/;T done;s/./Y/;:done", "a.txt"], show: []},
    {args: ["s/a/X/;t;s/./Y/", "a.txt"], show: []},
    {args: ["s/a/X/;T;s/./Y/", "a.txt"], show: []},
    {args: ["s/./X/;n;t done;s/$/!/;:done", "a.txt"], show: []},
    {args: ["s/p/P/;s/a/A/;t;s/$/ none/", "a.txt"], show: []},
    {args: ["t;s/a/A/", "a.txt"], show: []},
    {args: ["s/a/A/;ta;s/$/ no/;:a", "a.txt"], show: []},
    {args: ["s/a/A/\nta\ns/$/ no/\n:a", "a.txt"], show: []},
    {args: [": a;s/a/A/;t a", "a.txt"], show: []},
    {args: ["b a ; s/x/y/ ; : a", "a.txt"], show: []},
    {args: [":a;s/aa/a/;ta;", "dup.txt"], show: []},
    {args: ["b a;p;:a x", "a.txt"], show: []},
    {args: ["b a;p;:a;p", "a.txt"], show: []},
    {args: [":a b", "a.txt"], show: []},
    {args: [":a;:a", "a.txt"], show: []},
    {args: [":a;:b;b a", "empty.txt"], show: []},
    {args: ["{p;p}", "one.txt"], show: []},
    {args: ["{p;p", "one.txt"], show: []},
    {args: ["p;p}", "one.txt"], show: []},
    {args: ["{}", "one.txt"], show: []},
    {args: ["{;}", "one.txt"], show: []},
    {args: ["{p};p", "one.txt"], show: []},
    {args: ["{{p}}", "one.txt"], show: []},
    {args: ["1{p;{p}}", "a.txt"], show: []},
    {args: ["1!{p}", "one.txt"], show: []},
    {args: ["1{p}p", "one.txt"], show: []},
    {args: ["1{p} p", "one.txt"], show: []},
    {args: ["1{p};;p", "one.txt"], show: []},
    {args: ["1,3{/b/!d}", "a.txt"], show: []},
    {args: ["/a/{/e/p}", "a.txt"], show: []},
    {args: ["2{p;q}", "a.txt"], show: []},
    {args: ["2{\np\n}", "a.txt"], show: []},
    {args: ["2{ p ; p }", "a.txt"], show: []},
    {args: [" 2 p", "a.txt"], show: []},
    {args: ["2 ! p", "a.txt"], show: []},
    {args: ["2!!p", "a.txt"], show: []},
    {args: ["2! !p", "a.txt"], show: []},
    {args: ["1 , 3 p", "a.txt"], show: []},
    {args: ["1,\n3p", "a.txt"], show: []},
    {args: [";;p;;", "one.txt"], show: []},
    {args: ["p;", "one.txt"], show: []},
    {args: ["p ; p", "one.txt"], show: []},
    {args: ["p # comment", "one.txt"], show: []},
    {args: ["p # comment\np", "one.txt"], show: []},
    {args: [" # comment\np", "one.txt"], show: []},
    {args: ["#\np", "one.txt"], show: []},
    {args: ["1#p", "one.txt"], show: []},
    {args: ["2,3#p", "a.txt"], show: []},
    {args: ["s/a/b/ # c", "a.txt"], show: []},
    {args: ["y/a/b/ # c", "a.txt"], show: []},
    {args: ["p p", "one.txt"], show: []},
    {args: ["p;p x", "one.txt"], show: []},
    {args: ["dp", "one.txt"], show: []},
    {args: ["d}", "one.txt"], show: []},
    {args: ["=p", "one.txt"], show: []},
    {args: ["z p", "one.txt"], show: []},
    {args: ["l p", "one.txt"], show: []},
    {args: ["l3 ", "a.txt"], show: []},
    {args: ["-n", "l3;l 3 ;l\n", "a.txt"], show: []},
    {args: ["F x", "one.txt"], show: []},
    {args: ["v", "a.txt"], show: []},
    {args: ["v 4.2", "a.txt"], show: []},
    {args: ["v 9.0", "a.txt"], show: []},
    {args: ["v;p", "one.txt"], show: []},
    {args: ["v 4.2\np", "one.txt"], show: []},
    {args: ["k", "one.txt"], show: []},
    {args: ["2k", "one.txt"], show: []},
    {args: ["!", "one.txt"], show: []},
    {args: ["1,2", "one.txt"], show: []},
    {args: ["1,", "one.txt"], show: []},
    {args: ["1", "one.txt"], show: []},
    {args: ["/a/", "one.txt"], show: []},
    {args: [":", "one.txt"], show: []},
    {args: [": ", "one.txt"], show: []},
    {args: ["1:a", "one.txt"], show: []},
    {args: ["1,2:a", "one.txt"], show: []},
    {args: ["1}", "one.txt"], show: []},
    {args: ["1{p;1}", "one.txt"], show: []},
    {args: ["{p;!}", "one.txt"], show: []},
    {args: ["b nolabel", "one.txt"], show: []},
    {args: ["t nolabel", "one.txt"], show: []},
    {args: ["T nolabel", "one.txt"], show: []},
    {args: ["b nolabel;:other", "one.txt"], show: []},
    {args: ["1,2=", "a.txt"], show: []},
    {args: ["1,2a x", "a.txt"], show: []},
    {args: ["1,2i x", "a.txt"], show: []},
    {args: ["1,2r rfile.txt", "a.txt"], show: []},
    {args: ["1,2q", "a.txt"], show: []},
    {args: ["1,2Q", "a.txt"], show: []},
    {args: ["1,2:a", "a.txt"], show: []},
    {args: ["1,2}", "a.txt"], show: []},
    {args: ["1,2#c", "a.txt"], show: []},
    {args: ["1,2l", "a.txt"], show: []},
    {args: ["1,2F", "a.txt"], show: []},
    {args: ["1,2z", "a.txt"], show: []},
    {args: ["1,2v", "a.txt"], show: []},
    {args: ["r", "a.txt"], show: []},
    {args: ["R", "a.txt"], show: []},
    {args: ["w", "a.txt"], show: []},
    {args: ["W", "a.txt"], show: []},
    {args: ["r  ", "a.txt"], show: []},
    {args: ["rrfile.txt", "a.txt"], show: []},
    {args: ["2rrfile.txt", "a.txt"], show: []},
    {args: ["2r\trfile.txt", "a.txt"], show: []},
    {args: ["2r  rfile.txt ", "a.txt"], show: []},
  ] {
    out += [add("syn", args, show:)]
  }

  for script in [
    "3p",
    "$p",
    "0~3p",
    "1~3p",
    "2~3p",
    "3~0p",
    "0~0p",
    "10~5p",
    "11~3p",
    "5~2p",
    "2~1p",
    "1~1p",
    "2,4p",
    "4,2p",
    "2,2p",
    "2,+2p",
    "2,+0p",
    "4,~4p",
    "3,~4p",
    "4,~0p",
    "5,~0p",
    "8,~4p",
    "2,~2p",
    "1,~3p",
    "9,~3p",
    "0,~3p",
    "/3/p",
    "/3/,/5/p",
    "/3/,5p",
    "5,/3/p",
    "/3/,+1p",
    "/1/,+2p",
    "/1/,~4p",
    "/^1/,/^3/p",
    "/3/,$p",
    "$,3p",
    "$,/3/p",
    "$,+1p",
    "/[0-9]/,/[0-9]/p",
    "/1/,/1/p",
    "/5/,/1/p",
    "2,/2/p",
    "0,/1/p",
    "1,/1/p",
    "0,/3/p",
    "0,/x/p",
    "0,/^/p",
    "0,/1/,p",
    "/1/!p",
    "2!p",
    "2,4!p",
    "$!p",
    "1!p",
    "1,$!p",
    "/1/,/3/!p",
    "0,/2/!p",
    "1~2!p",
    "/3/I,/5/p",
    "/3/Ip",
    "/X/Ip",
    "/x/I!p",
    r"\%3%p",
    r"\,3,p",
    r"\|3|,\#5#p",
    r"\n3np",
    r"\x3xp",
    r"/3/,\%5%p",
    r"\;3;p",
    "/1/p;/1/p",
    "/1/{p;p}",
    "2{/3/p}",
    "1,3{2,4p}",
    "2,4{3p}",
    "2,4{/3/!p}",
    "2,4{/3/,/4/p}",
    "/2/,/4/{/3/d}",
    "/2/,/4/d;/5/,/6/d",
    "2,/4/d;/5/,/6/d",
    "/2/,4d;/3/,5d",
    "/1/,/2/{p;n}",
    "/2/,/4/{n;p}",
    "2,4{N;p}",
    "/2/,/3/{N;N}",
    "1,3{n;n;n}",
    "2{N;N;N}",
    r"/5/,/7/{N;s/\n/+/}",
    "$!N;/2/,/3/p",
    "2,3{h;d};\${G}",
    "2,3H;\${x;p}",
    "3,1p",
    "3,3p",
    "3,+0p",
    "/3/,2p",
    "/3/,3p",
    "4,/4/p",
    "4,/3/p",
    "10p",
    "11p",
    "1,10p",
    "1,11p",
    "10,11p",
    "0~10p",
    "1~0p",
    "$~2p",
    "1,3p;3,5p",
    "2,3d;3,4p",
    "1d;1,3p",
    "2d;2,1p",
    "4d;2,5p",
    "2,5{3d}",
    "2,5{2,3d}",
    "1,3{p;d}",
    "3,5!{p}",
    "/2/,/4/{/3/!p}",
    "/10/,$p",
    "/10/,/nomatch/p",
    "/0/p",
    "/1/Mp",
    "/^1$/Mp",
    "//p",
    "/1/{//p}",
    "/1/p;//p",
    "/1/,//p",
    "/1/s//X/",
    "/1/s//X/g",
    "s/1/X/;s//Y/",
    "/2/{s//[&]/;//d}",
    "1,2p;2,3p",
    "2,3{=}",
    "$!{=}",
    "/9/,/9/{=}",
    "2q",
    "2,3q",
    "2!q",
    "/3/{p;q}",
    "/5/Q",
    "$Q",
    "1Q",
    "0~2d",
  ] {
    out += [add("addr", ["-n", script, "n.txt"])]
    out += [add("addr", [script, "n.txt"])]
  }

  out
}

# Addresses over several files, with -s and -i.
pure multi_file_address_cases() -> List[Draft] {
  let out: List[Draft] = collect {
    for script in [
      "$p",
      "1p",
      "$!d",
      "2,4p",
      "/3/,/b/p",
      "/gamma/,/3/p",
      "$=",
      "F",
      "1F",
      "/a/,/e/p",
      "0,/a/p",
      "0,/1/p",
      "2~2p",
      "$!N;P;D",
    ] {
      yield add("addr-files", ["-n", script, "a.txt", "n.txt"])
      yield add("addr-files", ["-n", "-s", script, "a.txt", "n.txt"])
      yield add("addr-files", ["-n", script, "nonl.txt", "a.txt"])
      yield add("addr-files", ["-s", script, "nonl.txt", "a.txt"])
      yield add("addr-files", ["-n", "-s", script, "a.txt", "empty.txt", "n.txt"])
    }
  }
  out
}

# Address syntax errors.
pure address_error_and_substitution_cases() -> List[Draft] {
  var out: List[Draft] = [
    add("addr-err", ["-n", script, "a.txt"])
    for script in [
      "0p",
      "0,5p",
      "0,/x/p",
      "0~3p",
      "+1p",
      "~2p",
      "1,+p",
      "1,~p",
      "1,p",
      ",3p",
      "/a",
      "/a/",
      "\\",
      r"\a",
      r"\ab",
      "/a/Z",
      "/a/Ip;p",
      "/a/I,/b/Ip",
      "/a/MI p",
      "/a/Mp",
      r"/\n/p",
      "1,2,3p",
      "1;2p",
      "$$p",
      "1~p",
      "1~2~3p",
      "a",
      r"\%a\%b%p",
      r"/a\/b/p",
      "/a[/]b/p",
      "/[/p",
      r"/a\(b/p",
      r"/a\)/p",
      r"/\(a/p",
      "/*/p",
      r"/\(*\)/p",
      r"/a\{1/p",
      r"/a\{2,1\}/p",
      "/[b-a]/p",
      "/[[:foo:]]/p",
      r"/\1/p",
      r"/\(a\)\2/p",
      "//p",
    ]
  ]
  for script in subs {
    let show = if "out.txt" in script { ["out.txt"] } else { [] }
    out += [add("sub", [script, "a.txt"], show:)]
    if rx"/[gIiMm0-9]*p|[wW] ".matches(script) {
      out += [add("sub", ["-n", script, "a.txt"], show:)]
    }
  }

  out
}

# Substitution over inputs that stress matching.
pure matching_cases() -> List[Draft] {
  var out: List[Draft] = [
    add("sub2", [script, f])
    for script in [
      "s/a*b/X/g",
      "s/a*/X/g",
      r"s/\(a*\)*/X/g",
      r"s/a\+/X/g",
      r"s/a\?b/X/g",
      r"s/\(ab\)\+/X/g",
      r"s/\(a\|b\)*/X/",
      "s/^a*$/X/",
      "s/a.*b/X/",
      r"s/a.*\?b/X/",
      r"s/\(a\)\1/X/",
      r"s/\(a*\)b\1/X/",
      "s/./X/2",
      "s/./X/3g",
      r"s/ \+/ /g",
      "s/  */ /g",
      "s/^ *//",
      "s/ *$//",
      "s/[a-z]*/(&)/g",
      r"s/[a-z]\+/(&)/2",
      "s/o/0/g;s/e/3/g",
      r"s/\(.*\) \(.*\)/\2 \1/",
      r"s/\([^ ]*\) \([^ ]*\)/\2 \1/g",
      r"s/foo\|bar/X/g",
      r"s/\(foo\|bar\)\+/X/g",
      "s/.*/\"&\"/",
      "s/'/\"/g",
      "s/\"/'/g",
      r"s/\//|/g",
      r"s/\\/\//g",
      "s/\t/<TAB>/g",
      r"s/\t/<TAB>/g",
    ]
    for f in ["words.txt", "dup.txt", "re.txt"]
  ]
  out
}

# Extended regular expressions.
pure extended_cases() -> List[Draft] {
  let out: List[Draft] = collect {
    for script in [
      "s/(a|b)+/X/g",
      "s/a{2}/X/g",
      "s/a{2,}/X/g",
      "s/a{,2}/X/g",
      "s/a+/X/g",
      "s/a?b/X/g",
      "s/(ab)*c/X/g",
      r"s/(a)(b)/\2\1/",
      r"s/(a|b)\1/X/",
      "s/a|b/X/g",
      "s/^(a|b)/X/",
      "s/(a|b)$/X/",
      r"s/\(a\)/X/",
      r"s/a\{2\}/X/",
      r"s/\(/X/",
      "s/(/X/",
      "s/)/X/",
      "s/(a/X/",
      "s/a)/X/",
      "s/()/X/",
      "s/a||b/X/",
      "s/a{/X/",
      "s/a{1/X/",
      "s/a{x}/X/",
      "s/{/X/",
      "s/+/X/",
      "s/?/X/",
      "s/*/X/",
      "s/|a/X/",
      "s/a|/X/",
      "s/^*/X/",
      "s/a**/X/",
      "s/a+*/X/",
      "s/(*a)/X/",
      "s/[[:digit:]]+/<&>/g",
      r"s/\./X/g",
      r"s/\+/X/g",
      r"s/\|/X/g",
      r"s/\{/X/g",
      r"s/\(/X/g",
      r"s/\)/X/g",
      r"s/a\b/X/g",
      r"s/\w+/W/g",
      r"s/\<a/X/g",
      r"s/.*/\U&/",
      r"s/(.)(.*)/\u\1\2/",
      "/^(a|b)/p",
      "/a{2}/p",
      "/(foo|bar)/!d",
      "/a+b/,/b/p",
      "s/(^a|b$)/X/g",
      "s/a$|^b/X/g",
      "s/(a|^b)/X/g",
      r"s/(a)|(b)/[\1\2]/g",
      r"s/((a)|(b))+/[\1\2\3]/",
      "s/(a*)*/X/",
      "s/(a*)+/X/",
      r"s/(a|ab)(c|bcd)(d*)/[\1,\2,\3]/",
      "s/[a|b]/X/g",
      r"s/a\|b/X/g",
    ] {
      yield add("ere", ["-E", script, "re.txt"])
      yield add("ere", ["-E", "-n", script, "dup.txt"])
    }
  }
  out
}

# UTF-8 and locale handling.
pure locale_cases() -> List[Draft] {
  let out: List[Draft] = collect {
    for locale in [["LC_ALL=C.UTF-8"], ["LC_ALL=C"]] {
      for script in [
        "s/./X/g",
        "s/é/E/",
        "y/éï/ei/",
        "s/[é]/E/g",
        r"s/\w\+/W/g",
        "l",
        r"s/.\{3\}/&|/",
        "s/[[:alpha:]]/A/g",
        "s/ß/ss/",
        r"s/./\U&/g",
        r"s/.*/\U&/",
        "/ü/p",
        "s/^.//",
        "s/.$//",
      ] {
        yield add("loc", [if script == "l" { "-n" } else { "-e" }, script, "utf8.txt"], environment: locale)
      }

      yield add("loc", ["s/./X/g", "latin1.txt"], environment: locale)
      yield add("loc", [r"s/\xe9/E/", "latin1.txt"], environment: locale)
      yield add("loc", ["-n", "l", "latin1.txt"], environment: locale)
      yield add("loc", ["s/a/b/", "bin.bin"], environment: locale)
    }
  }
  out
}

# In-place editing.
pure in_place_cases() -> List[Draft] {
  var out: List[Draft] = []
  out += [add("ip", ["-i", "s/a/X/", "a.txt"], show: ["a.txt"])]
  out += [add("ip", ["-i", "s/a/X/", "a.txt", "one.txt"], show: ["a.txt", "one.txt"])]
  out += [add("ip", ["-i.bak", "s/a/X/", "a.txt"], show: ["a.txt", "a.txt.bak"])]
  out += [add("ip", ["--in-place=.bak", "s/a/X/", "a.txt"], show: ["a.txt", "a.txt.bak"])]
  out += [add("ip", ["--in-place", "s/a/X/", "a.txt"], show: ["a.txt", "a.txt.bak"])]
  out += [add("ip", ["-i", ".bak", "s/a/X/", "a.txt"], show: ["a.txt", "a.txt.bak", ".bak"])]
  out += [add("ip", ["-i", "-e", "s/a/X/", "a.txt"], show: ["a.txt"])]
  out += [add("ip", ["-ie", "s/a/X/", "a.txt"], show: ["a.txt", "a.txte"])]
  out += [add("ip", ["-i", "-n", "2p", "a.txt"], show: ["a.txt"])]
  out += [add("ip", ["-ni", "2p", "a.txt"], show: ["a.txt"])]
  out += [add("ip", ["-ni.bak", "2p", "a.txt"], show: ["a.txt", "a.txt.bak"])]
  out += [add("ip", ["-in", "2p", "a.txt"], show: ["a.txt", "a.txtn"])]
  out += [add("ip", ["-Ei", "s/(a|e)+/X/", "a.txt"], show: ["a.txt"])]
  out += [add("ip", ["-i", "-E", "s/(a|e)+/X/", "a.txt"], show: ["a.txt"])]
  out += [add("ip", ["-i", "-s", "s/a/X/", "a.txt"], show: ["a.txt"])]
  out += [add("ip", ["-s", "-i", "s/a/X/", "a.txt"], show: ["a.txt"])]
  out += [add("ip", ["-i", "$d", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "1d", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "2q", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "2Q", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "-n", "$=", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "F", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "1i\\\nfirst", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "$a end", "a.txt", "nonl.txt"], show: ["a.txt", "nonl.txt"])]
  out += [add("ip", ["-i", "s/x/X/", "nonl.txt"], show: ["nonl.txt"])]
  out += [add("ip", ["-i", "p", "nonl.txt"], show: ["nonl.txt"])]
  out += [add("ip", ["-i", "$!N;P;D", "nonl.txt"], show: ["nonl.txt"])]
  out += [add("ip", ["-i", "p", "empty.txt"], show: ["empty.txt"])]
  out += [add("ip", ["-i.bak", "p", "empty.txt"], show: ["empty.txt", "empty.txt.bak"])]
  out += [add("ip", ["-i", "w out.txt", "a.txt"], show: ["a.txt", "out.txt"])]
  out += [add("ip", ["-i", "w /dev/stdout", "a.txt"], show: ["a.txt"])]
  out += [add("ip", ["-i", "r rfile.txt", "one.txt"], show: ["one.txt"])]
  out += [add("ip", ["-i", "1R rfile.txt", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", r"N;N;s/\n/+/g", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", r"$!N;s/\n/+/", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "/gamma/,/3/d", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "0,/a/d", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "2,3c foo", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "p", "missing.txt"], show: ["missing.txt"])]
  out += [add("ip", ["-i", "p", "missing.txt", "one.txt"], show: ["missing.txt", "one.txt"])]
  out += [add("ip", ["-i", "p", "one.txt", "missing.txt"], show: ["missing.txt", "one.txt"])]
  out += [add("ip", ["-i", "p", "d"], show: ["d"])]
  out += [add("ip", ["-i", "p", "d", "one.txt"], show: ["d", "one.txt"])]
  out += [add("ip", ["-i", "p"], show: [])]
  out += [add("ip", ["-i", "p", "-"], show: [])]
  out += [add("ip", ["-i", "p", "noaccess.txt"], show: ["noaccess.txt"])]
  out += [add("ip", ["-i", "s/r/R/", "ro.txt"], show: ["ro.txt"])]
  out += [add("ip", ["-i", "s/r/R/", "rodir/f.txt"], show: ["rodir/f.txt"])]
  out += [add("ip", ["-i", "s/a/X/", "link.txt"], show: ["link.txt", "a.txt"])]
  out += [add("ip", ["-i", "--follow-symlinks", "s/a/X/", "link.txt"], show: ["link.txt", "a.txt"])]
  out += [add("ip", ["-i.bak", "s/a/X/", "link.txt"], show: ["link.txt", "a.txt", "link.txt.bak"])]
  out += [
    add(
      "ip",
      [
        "-i.bak",
        "--follow-symlinks",
        "s/a/X/",
        "link.txt",
      ],
      show: [
        "link.txt",
        "a.txt",
        "link.txt.bak",
        "a.txt.bak",
      ],
    ),
  ]
  out += [add("ip", ["-i", "p", "dangling"], show: ["dangling"])]
  out += [add("ip", ["-i", "--follow-symlinks", "p", "dangling"], show: ["dangling"])]
  out += [add("ip", ["-i", "p", "dirlink"], show: ["dirlink"])]
  out += [add("ip", ["-i", "p", "link.txt", "a.txt"], show: ["link.txt", "a.txt"])]
  out += [add("ip", ["-i", "p", "one.txt", "one.txt"], show: ["one.txt"])]
  out += [add("ip", ["-ibak/*", "s/a/X/", "a.txt"], show: ["a.txt", "bak/a.txt"], setup: ["mkdir bak"])]
  out += [add("ip", ["-ibak/*", "s/a/X/", "a.txt"], show: ["a.txt", "bak/a.txt"])]
  out += [add("ip", ["-ibk_*", "s/a/X/", "a.txt"], show: ["a.txt", "bk_a.txt"])]
  out += [add("ip", ["-i*.orig", "s/a/X/", "a.txt"], show: ["a.txt", "a.txt.orig"])]
  out += [add("ip", ["-i*_*", "s/a/X/", "a.txt"], show: ["a.txt", "a.txt_a.txt"])]
  out += [add("ip", ["-i", "s/a/X/", "d/f.txt"], show: ["d/f.txt"])]
  out += [add("ip", ["-i.bak", "s/i/I/", "d/f.txt"], show: ["d/f.txt", "d/f.txt.bak"])]
  out += [add("ip", ["-ibk/*", "s/i/I/", "d/f.txt"], show: ["d/f.txt", "d/bk/f.txt", "bk/f.txt", "bk/d/f.txt"])]
  out += [add("ip", ["-i", "s/a/X/", "a.txt"], show: ["a.txt"], setup: ["chmod 600 a.txt"])]
  out += [add("ip", ["-i", "s/a/X/", "a.txt"], show: ["a.txt"], setup: ["chmod 755 a.txt"])]
  out += [
    add(
      "ip",
      [
        "-i",
        "--follow-symlinks",
        "s/a/X/",
        "link2",
      ],
      show: [
        "link2",
        "link.txt",
        "a.txt",
      ],
      setup: [
        "ln -s link.txt link2",
      ],
    ),
  ]
  out += [add("ip", ["-i", "s/a/X/", "link2"], show: ["link2", "link.txt", "a.txt"], setup: ["ln -s link.txt link2"])]
  out += [
    add(
      "ip",
      [
        "-i.bak",
        "--follow-symlinks",
        "s/a/X/",
        "link2",
      ],
      show: [
        "link2",
        "link.txt",
        "a.txt",
        "a.txt.bak",
        "link.txt.bak",
        "link2.bak",
      ],
      setup: [
        "ln -s link.txt link2",
      ],
    ),
  ]
  out += [add("ip", ["--follow-symlinks", "-n", "p", "link2"], setup: ["ln -s link.txt link2"])]
  out += [add("ip", ["-i", "--debug", "s/a/X/", "a.txt"], show: ["a.txt"])]
  out += [add("ip", ["-n", "-i", "-e", "p", "-e", "p", "one.txt"], show: ["one.txt"])]
  out += [add("ip", ["-s", "-n", "p", "a.txt", "one.txt"], show: ["a.txt"])]
  out += [add("ip", ["-i", "q5", "a.txt"], show: ["a.txt"])]
  out += [add("ip", ["-i", "-f", "s_p.sed", "one.txt"], show: ["one.txt"])]
  out += [add("ip", ["-i", "-z", r"s/\n/,/g", "a.txt"], show: ["a.txt"])]
  out += [add("ip", ["--in-place=", "p", "one.txt"], show: ["one.txt"])]
  out += [add("ip", ["--in-place=.b", "p", "one.txt"], show: ["one.txt", "one.txt.b"])]
  out += [add("ip", ["-i", "-u", "p", "one.txt"], show: ["one.txt"])]
  out += [add("ip", ["-i", "-l", "5", "l", "one.txt"], show: ["one.txt"])]
  out += [add("ip", ["-i", "=", "one.txt"], show: ["one.txt"])]
  out += [add("ip", ["-i", "l", "one.txt"], show: ["one.txt"])]
  out += [add("ip", ["-i", "i\\\nfoo", "empty.txt"], show: ["empty.txt"])]
  out += [add("ip", ["-i", "a foo", "empty.txt"], show: ["empty.txt"])]
  out += [add("ip", ["-i", "s/./X/", "onenl.txt", "a.txt"], show: ["onenl.txt", "a.txt"])]
  out
}

# NUL-delimited records: the delimiter replaces the newline in every record boundary.
pure null_data_cases() -> List[Draft] {
  var out: List[Draft] = []
  for script in [
    "p",
    "=",
    "l",
    "F",
    "$!N;P;D",
    "G",
    "H;x",
    r"N;s/\n/+/",
    "s/^/>/",
    "a txt",
    "i txt",
    "c txt",
    "r rfile.txt",
    "R rfile.txt",
    "w out.txt",
    r"y/a\n/AN/",
    "n;d",
    "$d",
    "1d",
    "2q",
    "x;G",
  ] {
    let show = if "out.txt" in script { ["out.txt"] } else { [] }
    out += [add("zero", ["-z", script, "bin.bin"], show:)]
    out += [add("zero", ["-z", "-n", script, "nonl.txt", "bin.bin"], show:)]
  }

  out += [add("zero", ["-z", r"s/\n/,/g", "a.txt", "n.txt"])]
  out += [add("zero", ["-s", "-z", "-n", "$p", "bin.bin", "a.txt"])]
  out += [add("zero", ["-z", "$!d", "a.txt", "bin.bin"])]
  out
}

# Separate files: line numbers, ranges, $, hold space, and R/w state per file.
pure separate_cases() -> List[Draft] {
  var out: List[Draft] = []
  for script in [
    "=",
    "F",
    "$p",
    "1~2p",
    "2,4p",
    "/a/,/e/p",
    "0,/a/p",
    "x",
    "G",
    "h;$G",
    r"$!N;s/\n/+/",
    "N;N",
    "n;n",
    "R rfile.txt",
    "1R rfile.txt",
    "w out.txt",
    "$r rfile.txt",
    "q",
    "2q",
    "$a end",
    "1i top",
    "$!d",
  ] {
    let show = if "out.txt" in script { ["out.txt"] } else { [] }
    out += [add("sep", ["-s", "-n", script, "a.txt", "n.txt", "nonl.txt"], show:)]
    out += [add("sep", ["-s", script, "a.txt", "one.txt", "empty.txt", "nonl.txt"], show:)]
  }

  out += [add("sep", ["-s", "p", "missing.txt", "a.txt"])]
  out += [add("sep", ["-s", "-n", "$p", "a.txt", "missing.txt"])]
  out += [add("sep", ["--separate", "-n", "$=", "n.txt", "a.txt", "-"], stdin: "one.txt")]
  out
}

# Regular expression semantics that the host matcher must reproduce.
pure regex_cases() -> List[Draft] {
  var out: List[Draft] = [
    add("rx", [script, f])
    for script in [
      "s/a.b/X/",
      r"s/a\.b/X/",
      "s/^*a/X/",
      r"s/\(^\|x\)a/X/",
      r"s/a\{2,\}/X/",
      r"s/\(a\)\1/X/",
      "s/.*/<&>/",
      r"s/[[:space:]]\+/_/g",
      "s/[a-z]*$/X/",
      r"s/\(foo\|bar\)*/X/",
      "s/x*$/X/",
      "s/^x*/X/",
      "s/a*b*c*/X/g",
      r"s/[0-9]\+/<&>/g",
      r"s/\([^ ]*\) \(.*\)/\2 \1/",
      r"s/\w\+/W/2",
      r"s/\s/_/g",
      r"s/\S\+$/X/",
      r"s/\W/_/g",
      "s/[[:digit:]]/D/g",
      "s/[[:punct:]]/P/g",
      r"s/\(.\)\(.\)\(.\)/\3\2\1/",
      r"s/.\{2\}/[&]/g",
      r"s/\(ab\)\{2\}/X/",
      r"s/a\?b/X/",
      r"s/b\+/X/",
      r"s/\(a\|b\)\+/X/g",
      r"s/^\(.*\)\n\1$/dup/",
      r"s/\n//",
      r"s/$/\n/",
      r"s/\//|/g",
      r"s/|/\//g",
      r"s/\^/X/",
      r"s/\$/X/",
      r"s/\[/X/",
      r"s/\]/X/",
      r"s/[\]]/X/",
      r"s/\*/X/",
      r"s/\.\*/X/",
    ]
    for f in ["re.txt", "words.txt"]
  ]
  out += [add("rx", ["N;s/a.b/X/", "a.txt"])]
  out += [add("rx", ["N;s/a$/X/", "a.txt"])]
  out += [add("rx", ["N;s/^b/X/", "a.txt"])]
  out += [add("rx", [r"N;N;s/\n/-/2", "a.txt"])]
  out += [add("rx", [r"$!N;s/\n.*//", "a.txt"])]
  out += [add("rx", ["/a/s//X/", "a.txt"])]
  out += [add("rx", ["/a/I s//X/", "a.txt"])]
  out += [add("rx", ["s/A/X/I;s//Y/", "a.txt"])]
  out += [add("rx", ["/b/s//[&]/;//d", "a.txt"])]
  out += [add("rx", ["s/a/X/;s//Y/g", "a.txt"])]
  out += [add("rx", ["//p", "a.txt"])]
  out += [add("rx", ["s//X/I", "a.txt"])]
  out += [add("rx", ["/a/Id", "a.txt"])]
  out += [add("rx", ["/ALPHA/Id", "a.txt"])]
  out += [add("rx", ["/A/,/E/Ip", "a.txt"])]
  out += [add("rx", ["-n", "N;/^b/Mp", "a.txt"])]
  out += [add("rx", ["-n", "N;/a$/Mp", "a.txt"])]
  out += [add("rx", ["-n", r"N;/a\nb/p", "a.txt"])]
  out += [add("rx", ["-n", "N;N;s/^/>/Mgp", "a.txt"])]
  out += [add("rx", ["-n", "N;N;s/$/</Mgp", "a.txt"])]
  out += [add("rx", ["-n", "N;N;s/^./X/Mgp", "a.txt"])]
  out += [add("rx", ["-n", "N;N;s/.$/X/Mgp", "a.txt"])]
  out += [add("rx", ["-n", r"N;N;s/a$\n/X/p", "a.txt"])]
  out += [add("rx", ["-n", r"N;N;s/\`a/X/Mp", "a.txt"])]
  out += [add("rx", ["-n", r"N;N;s/a\'/X/Mp", "a.txt"])]
  out += [add("rx", ["-n", r"N;N;s/[^\n]*$/X/Mp", "a.txt"])]
  out += [add("rx", ["-E", "-n", r"N;N;s/(^|\n)b/<&>/Mgp", "a.txt"])]
  out += [add("rx", ["-n", r"s/\(a\)\(b\)\?/[\1|\2]/p", "re.txt"])]
  out += [add("rx", ["-E", "-n", r"s/(a)(b)?/[\1|\2]/p", "re.txt"])]
  out += [add("rx", ["-n", "s/a*/X/gp", "re.txt"])]
  out += [add("rx", ["-n", r"s/\(x\)*/[\1]/gp", "words.txt"])]
  out += [add("rx", ["s/b*/X/3", "a.txt"])]
  out += [add("rx", ["s/b*/X/2g", "a.txt"])]
  out += [add("rx", [r"s/\(\)/X/g", "a.txt"])]
  out += [add("rx", ["-E", "s/()/X/g", "a.txt"])]
  out += [add("rx", ["s/$/X/2", "a.txt"])]
  out += [add("rx", ["s/^/X/2", "a.txt"])]
  out
}

# Commands in less common positions and combinations.
pure mixed_cases() -> List[Draft] {
  var out: List[Draft] = [
    add("mix", args)
    for args in [
      ["$!N;$!D", "n.txt"],
      ["N;N;N;$!D", "n.txt"],
      ["1!G;h;$!d", "n.txt"],
      ["-n", "1!G;h;$p", "n.txt"],
      ["G;h", "a.txt"],
      ["-n", "/b/{n;p}", "a.txt"],
      ["-n", "/b/{N;p}", "a.txt"],
      ["/b/{N;N;D}", "a.txt"],
      ["/b/!d", "a.txt"],
      ["/b/,/d/!d", "a.txt"],
      [r"2,3{N;s/\n/+/}", "n.txt"],
      [r"2,3{$!N;s/\n/+/}", "n.txt"],
      ["2{h;d};4{G}", "n.txt"],
      ["3{x;p;x}", "n.txt"],
      ["2{x;p;x;p}", "a.txt"],
      ["/a/{s//X/;t;s/$/ no/}", "a.txt"],
      ["/b/{s/b/B/;n;s/g/G/}", "a.txt"],
      ["2{p;d};p", "n.txt"],
      ["n;n;s/./X/", "n.txt"],
      ["N;P;P;D", "a.txt"],
      ["-n", "$!{N;P};D", "a.txt"],
      ["-n", "x;n;x;p", "a.txt"],
      ["=;=", "one.txt"],
      ["l;l 2", "ctl.txt"],
      ["a\\\none\\\ntwo\n$a\\\nthree", "one.txt"],
      ["i\\\n  indented", "one.txt"],
      ["a\\\n\tTabbed", "one.txt"],
      ["1c\\\nA\\\nB\n2c\\\nC", "a.txt"],
      ["/b/c\\\nBEE", "a.txt"],
      ["$!{N;N;c\\\ngrp\n}", "a.txt"],
      ["2r rfile.txt\n2a after", "a.txt"],
      ["2a after\n2r rfile.txt", "a.txt"],
      ["2i before\n2a after\n2c change", "a.txt"],
      ["r rnonl.txt", "a.txt"],
      ["R rnonl.txt", "a.txt"],
      ["r rfile.txt", "nonl.txt"],
      ["$r rnonl.txt", "nonl.txt"],
      ["$R rnonl.txt", "nonl.txt"],
      ["1r rfile.txt\n1R rfile.txt\n1r rnonl.txt", "one.txt"],
      ["w /dev/stdout\ns/o/0/w /dev/stdout", "one.txt"],
      ["-n", "p;w /dev/stdout", "one.txt"],
      ["p;w /dev/stdout", "nonl.txt"],
      ["w /dev/stdout", "nonl.txt"],
      ["-n", "s/./X/pw /dev/stdout", "nonl.txt"],
      ["$!N;l", "nonl.txt"],
      ["N;N;l;d", "nonl.txt"],
      ["x;l;x", "nonl.txt"],
      ["-n", "z;l", "nonl.txt"],
      [r"y/xyz/XYZ/;$!N;y/\n/_/", "nonl.txt"],
      [r"s/z/&\n/", "nonl.txt"],
      [r"$!N;s/\n/ /;P;D", "nonl.txt"],
      ["N;N;N;P", "nonl.txt"],
      ["$s/$/!/", "nonl.txt"],
      ["F;=", "nonl.txt", "one.txt"],
      ["-n", "$F", "a.txt", "one.txt"],
      ["a\\", "one.txt"],
      ["a\\\n", "one.txt"],
      ["a\\\n\n", "one.txt"],
      ["a   ", "one.txt"],
      ["a\\\ttext", "one.txt"],
      [r"a\\ttext", "one.txt"],
      [r"a x\\y", "one.txt"],
      [r"a x\ny", "one.txt"],
      [r"a \ x", "one.txt"],
      ["a\\  \n x", "one.txt"],
      ["s/o/\\\n/", "one.txt"],
      ["s/o/a\\\nb/", "one.txt"],
      [r"s/o/\\\n/", "one.txt"],
      [r"s/n/\t/", "one.txt"],
      [r"s/n/\x41\x42/", "one.txt"],
      [r"s/n/\o101/", "one.txt"],
      [r"s/n/\d066/", "one.txt"],
      [r"s/n/\cA/", "one.txt"],
      [r"s/n/\c[/", "one.txt"],
      [r"s/n/\cz/", "one.txt"],
      [r"s/n/\x/", "one.txt"],
      [r"s/n/\xZ/", "one.txt"],
      [r"s/n/\x4/", "one.txt"],
      [r"s/n/\x414/", "one.txt"],
      [r"s/n/\u&/", "one.txt"],
      [r"s/n/\U&x/;s/$/Y/", "one.txt"],
      [r"s/o\(n\)/\U\1\Lx\1/", "one.txt"],
      [r"s/\(o\)\(n\)/\u\1\l\2/", "one.txt"],
      [r"s/\(o\)\(n\)/\U\1\E\2/", "one.txt"],
      [r"s/.*/\L\u&/", "words.txt"],
      [r"s/\(.\)\(.*\)/\U\1\L\2/", "words.txt"],
      [r"s/\w\+/\u&/g", "words.txt"],
      [r"s/\(\w\)\(\w*\)/\U\1\E\2/g", "words.txt"],
      [r"s/\b./\u&/g", "words.txt"],
    ]
  ]
  out
}

# Option syntax corners and empty or degenerate scripts.
pure option_corner_cases() -> List[Draft] {
  var out: List[Draft] = []
  for args in [
    ["-n", "-n", "p", "a.txt"],
    ["-E", "-E", r"s/(a)/<\1>/", "a.txt"],
    ["--expression=", "a.txt"],
    ["-e", "", "a.txt"],
    ["", "a.txt"],
    [";", "a.txt"],
    ["#c", "a.txt"],
    ["-n", "#c", "a.txt"],
    ["-l5", "-n", "l", "a.txt"],
    ["-l", "5x", "-n", "l", "a.txt"],
    ["--line-length=abc", "-n", "l", "a.txt"],
    ["-nl", "5", "l", "a.txt"],
    ["-ne", "p", "--", "-n", "a.txt"],
    ["--version=x"],
    ["--help=x"],
    ["--quiet=1", "p", "a.txt"],
    ["--quiet", "--quiet", "p", "a.txt"],
    ["--null-data", "-z", "p", "nonl.txt"],
    ["--zero-terminated", "p", "nonl.txt"],
    ["--zero", "p", "nonl.txt"],
    ["--line", "5", "-n", "l", "a.txt"],
    ["--in-place=.bak", "-n", "p", "a.txt"],
    ["--in-place", ".bak", "p", "a.txt"],
    ["--regexp", r"s/(a)/<\1>/", "a.txt"],
    ["--regexp-e", r"s/(a)/<\1>/", "a.txt"],
    ["--follow", "p", "a.txt"],
    ["--unbuffered", "p", "a.txt"],
    ["--unb", "p", "a.txt"],
    ["--sep", "-n", "$p", "a.txt", "n.txt"],
    ["--si", "p", "a.txt"],
    ["--expression", "p", "--expression", "p", "-n", "a.txt"],
    ["-f", "s_p.sed", "-n", "-f", "s_p.sed", "a.txt"],
    ["-f", "noaccess.txt", "a.txt"],
    ["-f", "s_p.sed", "-e", "p;p", "-n", "a.txt"],
    ["-n", "-e", "p", "-f", "s_p.sed", "-e", "p", "a.txt"],
    ["-e", "1{", "-e", "p", "-e", "}", "a.txt"],
    ["-e", "1!{", "-e", "d", "-e", "}", "a.txt"],
    ["-e", "s/a/", "-e", "b/", "a.txt"],
    ["-e", "y/a/", "-e", "b/", "a.txt"],
    ["-e", "a\\", "-e", "x", "-e", "a\\", "-e", "y", "one.txt"],
    ["-e", "i\\", "-e", "multi\\", "-e", "line", "one.txt"],
    ["-e", "c\\", "-e", "changed", "a.txt"],
    ["-e", "$!N", "-e", "P;D", "a.txt"],
    ["-s", "-f", "s_p.sed", "-n", "a.txt", "one.txt"],
    ["--debug"],
    ["-i", "--follow-symlinks", "p"],
    ["-E", "-r", "-E", r"s/(a)/\1\1/", "a.txt"],
    ["--posix", "-n", "p", "a.txt"],
    ["-nz", "p", "nonl.txt"],
    ["-zn", "p", "nonl.txt"],
    ["-sn", "$p", "a.txt", "one.txt"],
    ["-ns", "$p", "a.txt", "one.txt"],
    ["-nse", "$p", "a.txt", "one.txt"],
    ["-nEe", r"s/(a)/\1/p", "a.txt"],
    ["-nEf", "s_sub.sed", "a.txt"],
    ["-ni.bak", "p", "one.txt"],
    ["-n", "5q;p", "a.txt"],
    ["5q", "a.txt"],
    ["10q", "a.txt"],
    ["-n", "$!{p}", "a.txt"],
    ["-n", "$!{$!p}", "a.txt"],
  ] {
    out += [add("cli", args)]
  }

  for args in [
    ["-n", "p", "-", "-"],
    ["-", "-"],
    ["-s", "-n", "$p", "-", "a.txt"],
    ["--", "-"],
    ["-e", "p", "--", "-"],
    ["-n", "F", "--", "-"],
  ] {
    out += [add("cli", args, stdin: "one.txt")]
  }

  out
}

# Text commands and their interaction with the last line of unterminated input.
pure text_command_cases() -> List[Draft] {
  var out: List[Draft] = [
    add("tail", args)
    for args in [
      ["$c\\\nfoo", "nonl.txt"],
      ["$a foo", "nonl.txt"],
      ["$i foo", "nonl.txt"],
      ["$r rfile.txt", "nonl.txt"],
      ["$R rfile.txt", "nonl.txt"],
      ["$!N;$a foo", "nonl.txt"],
      ["$=", "nonl.txt"],
      ["$l", "nonl.txt"],
      ["-n", "$p;$p", "nonl.txt"],
      ["$G", "nonl.txt"],
      ["$x", "nonl.txt"],
      ["$x;$G", "nonl.txt"],
      ["x", "nonl.txt"],
      ["h;G", "nonl.txt"],
      ["$!d;h;G", "nonl.txt"],
      [r"$s/z/&\n/", "nonl.txt"],
      [r"s/z/\n&/", "nonl.txt"],
      ["$d", "nonl.txt"],
      ["2d", "nonl.txt"],
      ["3d", "nonl.txt"],
      ["$!{$!d}", "nonl.txt"],
      ["N;N;P;P", "nonl.txt"],
      ["$!N;$!N;N", "nonl.txt"],
      ["2q", "nonl.txt", "a.txt"],
      ["3q", "nonl.txt", "a.txt"],
      ["4q", "nonl.txt", "a.txt"],
      ["3Q", "nonl.txt", "a.txt"],
      ["$q", "a.txt", "nonl.txt"],
      ["p;p", "onenl.txt"],
      ["$!N;P;D", "onenl.txt"],
      ["N", "onenl.txt"],
      ["n", "onenl.txt"],
      ["G", "onenl.txt"],
      ["a x", "onenl.txt"],
      ["i x", "onenl.txt"],
      ["r rfile.txt", "onenl.txt"],
      ["w /dev/stdout", "onenl.txt"],
      ["l", "onenl.txt"],
      ["=", "onenl.txt"],
      ["y/o/O/", "onenl.txt"],
      [r"s/$/\n/", "onenl.txt"],
    ]
  ]
  out
}

# The e command and the s///e flag run the shell.
pure shell_cases() -> List[Draft] {
  var out: List[Draft] = [
    add("eval", args)
    for args in [
      ["e echo hi", "a.txt"],
      ["1e echo hi", "a.txt"],
      ["-n", "e echo hi", "one.txt"],
      ["e", "cmds.txt"],
      ["-n", "e\np", "cmds.txt"],
      ["s/.*/echo &/e", "a.txt"],
      ["s/^/echo /e", "one.txt"],
      ["s/^/echo /ep", "one.txt"],
      ["s/^/echo /pe", "one.txt"],
      ["-n", "s/^/echo /pe", "one.txt"],
      ["-n", "s/^/echo /ep", "one.txt"],
      ["2s/.*/echo X&/e", "a.txt"],
      ["s/x/y/e", "one.txt"],
      [r"$!N;s/\n/ /;s/^/echo /e", "a.txt"],
      ["e printf x", "nonl.txt"],
      ["s/^/printf /e", "nonl.txt"],
      ["s/z/echo hi/e", "nonl.txt"],
      ["s/^/echo /e", "a.txt", "one.txt"],
      ["1{e echo first\n}", "a.txt"],
      ["e echo a;echo b", "one.txt"],
      ["e true", "one.txt"],
      [r"s/^/printf 'a\nb\n'; echo /e", "one.txt"],
      ["--sandbox", "s/^/echo /e", "one.txt"],
      ["--sandbox", "e", "one.txt"],
    ]
  ]
  out
}

# Syntax corners: terminators, blocks, labels, numbers, and whitespace.
pure syntax_corner_cases() -> List[Draft] {
  var out: List[Draft] = []
  for args in [
    ["01p", "n.txt"],
    ["1,03p", "n.txt"],
    ["s/1/X/02", "n.txt"],
    ["-n", "2 ~ 3p", "n.txt"],
    ["-n", "2,4 ! p", "n.txt"],
    ["-n", "$ p", "n.txt"],
    ["-n", "/1/ , /3/ p", "n.txt"],
    ["-n", "/1/I p", "n.txt"],
    ["-n", "/1/ I p", "n.txt"],
    ["-n", "/1/,+ 1p", "n.txt"],
    ["-n", "1,+1 p", "n.txt"],
    ["-n", "{p}", "one.txt"],
    ["{s/o/0/}", "one.txt"],
    ["{y/o/0/}", "one.txt"],
    ["-n", "{=}", "one.txt"],
    ["-n", "{l}", "one.txt"],
    ["{n}", "a.txt"],
    ["{q}", "a.txt"],
    ["{b}", "a.txt"],
    ["{bx};s/a/X/;:x", "a.txt"],
    ["{b x};s/a/X/;:x", "a.txt"],
    ["{t};s/a/X/", "a.txt"],
    ["s/a/X/;{t};s/e/Y/", "a.txt"],
    [r"$!{N;b};s/\n/+/", "a.txt"],
    ["{{p}}", "one.txt"],
    ["{ { p } }", "one.txt"],
    ["{p;};p", "one.txt"],
    ["{p}\n{p}", "one.txt"],
    ["{p} ; {p}", "one.txt"],
    ["p\n\np", "one.txt"],
    ["p ; ; p", "one.txt"],
    ["; p", "one.txt"],
    ["\np", "one.txt"],
    ["p\n", "one.txt"],
    ["p\r\n", "one.txt"],
    ["p;\r", "one.txt"],
    ["s/o/0/;p # note", "one.txt"],
    ["{p # note\n}", "one.txt"],
    ["s/a/b/ # note", "a.txt"],
    ["y/a/b/ # note", "a.txt"],
    ["a text # still text", "one.txt"],
    ["s/a//", "a.txt"],
    [r"s/a/\//", "a.txt"],
    [r"s/a/\&/", "a.txt"],
    [r"s/a/\\&/", "a.txt"],
    [r"s/\(a\)\(b\)\?/<\2>/", "a.txt"],
    [r"s/a/\n/;P;D", "a.txt"],
    [r"y/\n/X/", "a.txt"],
    [r"N;y/\n/X/", "a.txt"],
    ["s/l/L/;s//M/", "a.txt"],
    ["/a/s//X/g", "a.txt"],
    ["/a/,/b/s//X/", "a.txt"],
    ["99999999999p", "n.txt"],
    ["-n", "99999999999999999999p", "n.txt"],
    ["s/a/b/99999999999", "a.txt"],
    ["-n", "1~99999999999p", "n.txt"],
    ["-n", "w /dev/null", "a.txt"],
    ["w /dev/null", "a.txt"],
    ["-n", "w a.txt", "a.txt"],
    ["r d", "one.txt"],
    ["r noaccess.txt", "one.txt"],
    ["R d", "one.txt"],
    ["R noaccess.txt", "one.txt"],
    ["r ./rfile.txt", "one.txt"],
    ["r rfile.txt;p", "one.txt"],
    ["w out.txt}", "one.txt"],
    ["1{r rfile.txt\n}", "one.txt"],
    ["1{w out.txt\n}", "one.txt"],
  ] {
    let show = if args |> any "w " in . { ["out.txt", "out.txt}", "a.txt"] } else { [] }
    out += [add("corner", args, show:)]
  }

  out
}

# `l` wrapping around multi-character escapes, and symlinks in other directories.
pure wrap_cases() -> List[Draft] {
  var out: List[Draft] = []
  for width in ["2", "3", "4", "5", "6", "7", "8", "10"] {
    out += [add("wrap", ["-n", "-l", width, "l", "ctl.txt"])]
    out += [add("wrap", ["-n", "-l", width, "l", "bin.bin"])]
    out += [add("wrap", ["-n", "-l", width, "l", "latin1.txt"])]
  }

  out += [add("wrap", ["-n", "l 1;l 2;l 3", "one.txt"])]
  out += [add("wrap", ["-n", "l 100", "long.txt"])]
  out += [add("wrap", ["-n", "l 70", "long.txt"])]
  out += [add("wrap", ["-n", "l 71", "long.txt"])]
  out += [add("wrap", ["-n", "l", "crlf.txt"])]
  out += [add("wrap", ["-s", "-n", "l", "ctl.txt", "bin.bin"])]
  out += [
    add(
      "ip",
      [
        "-i",
        "--follow-symlinks",
        "s/i/I/",
        "d/lnk",
      ],
      show: [
        "d/lnk",
        "a.txt",
        "d/f.txt",
      ],
      setup: [
        "ln -s ../a.txt d/lnk",
      ],
    ),
  ]
  out += [add("ip", ["-i", "s/a/X/", "d/lnk"], show: ["d/lnk", "a.txt"], setup: ["ln -s ../a.txt d/lnk"])]
  out += [
    add(
      "ip",
      [
        "-i.bak",
        "--follow-symlinks",
        "s/a/X/",
        "d/lnk",
      ],
      show: [
        "d/lnk",
        "a.txt",
        "a.txt.bak",
        "d/lnk.bak",
        "d/a.txt.bak",
      ],
      setup: [
        "ln -s ../a.txt d/lnk",
      ],
    ),
  ]
  out += [add("ip", ["-i", "-n", "$p", "a.txt", "empty.txt", "one.txt"], show: ["a.txt", "empty.txt", "one.txt"])]
  out += [add("ip", ["-i", "1d", "empty.txt", "a.txt"], show: ["empty.txt", "a.txt"])]
  out += [add("ip", ["-i", "=", "nonl.txt"], show: ["nonl.txt"])]
  out += [add("ip", ["-i", "G", "nonl.txt"], show: ["nonl.txt"])]
  out += [add("ip", ["-i", "$d", "nonl.txt"], show: ["nonl.txt"])]
  out += [add("ip", ["-i", "$a end", "nonl.txt", "onenl.txt"], show: ["nonl.txt", "onenl.txt"])]
  out += [add("ip", ["-n", "-i", "$!N;P;D", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "-e", "1{h;d}", "-e", "$G", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "-s", "-n", "$p", "a.txt", "n.txt"], show: ["a.txt", "n.txt"])]
  out += [add("ip", ["-i", "s/^/> /", "crlf.txt"], show: ["crlf.txt"])]
  out += [add("ip", ["-i", "s/a/X/", "bin.bin"], show: ["bin.bin"])]
  out += [add("ip", ["-i", "-z", "s/^/>/", "bin.bin"], show: ["bin.bin"])]
  out += [add("ip", ["-i", "w out.txt", "a.txt", "one.txt"], show: ["out.txt", "a.txt", "one.txt"])]
  out += [add("ip", ["-i", "R rfile.txt", "a.txt", "one.txt"], show: ["a.txt", "one.txt"])]
  out += [add("ip", ["-i", "q", "a.txt", "one.txt"], show: ["a.txt", "one.txt"])]
  out += [add("ip", ["-i", "Q", "a.txt", "one.txt"], show: ["a.txt", "one.txt"])]
  out
}

# Ranges whose start line was consumed before the range command ran, and
# `+N` / `~N` ends passed after lines were consumed by n or N.
pure passed_range_cases() -> List[Draft] {
  let out: List[Draft] = collect {
    for script in [
      "1d;1,+1p",
      "1d;1,+0p",
      "2d;2,+1p",
      "2d;2,~2p",
      "2d;2,~4p",
      "1d;1,~3p",
      "2d;2,4p",
      "3d;2,4p",
      "2d;2,2p",
      "2,4d;2,6p",
      "1,3d;2,5p",
      "$!d;1,3p",
      "1,4d;3,6p",
      "1,5d;2,3p",
      "2,+1s/^/R/;2n",
      "2,~3s/^/R/;2n",
      "2,3s/^/R/;2n",
      "/2/,+1s/^/R/;2n",
      "/2/,3s/^/R/;2n",
      "/2/,/3/s/^/R/;2n",
      "2,/3/s/^/R/;2n",
      "/2/,~3s/^/R/;2n",
      "2,+1s/^/R/;2{N;N;N}",
      "2,3p;2n;3n",
      "/3/,+1p;/3/n",
    ] {
      yield add("passed", ["-n", script, "n.txt"])
      yield add("passed", [script, "n.txt"])
    }

    yield add("passed", ["-n", "1{N;N;d};1p;2,3p;3p;4p", "multi.txt"])
    yield add("passed", ["1{N;N;d};1p;2,3p;3p;4p", "multi.txt"])
    yield add("zero", ["-z", "-n", "s/$/</Mgp", "nonl.txt"])
    yield add("zero", ["-z", "-n", "s/^/>/Mgp", "nonl.txt"])
    yield add("zero", ["-z", "-n", "s/^./X/Mgp", "nonl.txt"])
    yield add("zero", ["-z", "-n", "l 5", "nonl.txt"])
    yield add("zero", ["-z", "-n", "/b/Mp", "nonl.txt", "a.txt"])
  }
  out
}

# Exit statuses and diagnostics that depend on runtime state.
pure exit_status_cases() -> List[Draft] {
  var out: List[Draft] = [
    add("exit", args, stdin:)
    for {args, stdin} in [
      {args: ["q"], stdin: "a.txt"},
      {args: ["q0"], stdin: "a.txt"},
      {args: ["q1"], stdin: "a.txt"},
      {args: ["q255"], stdin: "a.txt"},
      {args: ["Q2"], stdin: "a.txt"},
      {args: ["$q9"], stdin: "a.txt"},
      {args: ["3q4"], stdin: "a.txt"},
      {args: ["p", "missing.txt", "q5"], stdin: ""},
      {args: ["-n", "2{p;q3}", "a.txt"], stdin: ""},
      {args: ["-n", "w /dev/full", "one.txt"], stdin: ""},
      {args: ["w /dev/full", "one.txt"], stdin: ""},
    ]
  ]
  out
}

# Script file diagnostics.
pure script_file_cases() -> List[Draft] {
  var out: List[Draft] = []
  for args in [
    ["-f", "s_bad.sed", "a.txt"],
    ["-f", "s_bad2.sed", "a.txt"],
    ["-f", "s_open.sed", "a.txt"],
    ["-f", "missing.sed", "a.txt"],
    ["-f", "d", "a.txt"],
    ["-e", "p", "-f", "s_bad.sed", "a.txt"],
    ["-e", "p", "-e", "k", "-e", "p", "a.txt"],
    ["-e", "p;p", "-e", "s/a/b", "a.txt"],
    ["-e", "1{", "-e", "p", "a.txt"],
    ["-e", "1{", "a.txt"],
    ["-e", "s/a/b/;k", "a.txt"],
    ["-e", "p", "-e", "}", "a.txt"],
    ["-e", "a\\", "-e", "foo", "a.txt"],
    ["-e", "a\\", "a.txt"],
    ["-e", "a foo\\", "-e", "bar", "a.txt"],
    ["-e", "s/a/b/;s/c/\\", "-e", "d/", "a.txt"],
    ["-e", "1i\\", "-e", "x", "-e", "2d", "a.txt"],
    ["-e", "y/a/", "-e", "b/", "a.txt"],
    ["-e", "b x", "-e", ":x", "a.txt"],
    ["-n", "-f", "s_p.sed", "-f", "s_q.sed", "a.txt"],
    ["-f", "s_q.sed", "a.txt"],
    ["-f", "s_w.sed", "a.txt"],
    ["-f", "s_r.sed", "one.txt"],
    ["-f", "-", "a.txt"],
  ] {
    out += [
      add(
        "script",
        args,
        stdin: if args.len() >= 2 and args[-2] == "-" {
          "s_p.sed"
        } else {
          ""
        },
        show: if "s_w.sed" in args {
          [
            "out.txt",
          ]
        } else {
          []
        },
      ),
    ]
  }

  out
}

# Matcher behavior of the host POSIX engine that differs from GNU's and needs a
# change in the regex module rather than in the applet.
pure engine_limit(args: List[Str]) -> Str {
  match args.join("\0") {
    "s/\\(a*\\)b\\1/X/\0re.txt" => "backreference to an empty group is not matched"
    "-E\0s/(a|b)\\1/X/\0re.txt" => "extended syntax has no back-references in the host matcher"
    "-E\0s/((a)|(b))+/[\\1\\2\\3]/\0re.txt" => "repeated group capture differs from GNU's"
    else => ""
  }
}

# Why the native test does not compare a case, or empty.
pure skip_reason(name: Str, args: List[Str], environment: List[Str]) -> Str {
  return "posix mode is refused" when "--posix" in args
  return "debug annotation is refused" when "--debug" in args
  let last = if args.is_empty() { "" } else { args[-1] }
  if last == "--version" or last == "--ver" or args == ["-n", "--version"] {
    return "the pinned BusyBox suite requires a `GNU sed version` first line"
  }

  return "the pinned BusyBox suite requires a different result" when name in busybox_conflicts
  for argument in args {
    return "the regex module takes UTF-8 patterns only" when rx"\\x[89a-fA-F][0-9a-fA-F]".matches(argument)
  }

  return "the host matcher is not multibyte aware" when "LC_ALL=C.UTF-8" in environment
  for argument in args {
    for escape in [r"\b", r"\B", r"\<", r"\>"] {
      return "word-boundary escapes are rejected by the regex module" when escape in argument
    }
  }

  engine_limit(args)
}

## Every case, numbered within its family in table order (`esc-001`, `esc-002`, ...).
export pure all() -> List[Case] {
  let drafts = [
    @escape_cases(),
    @option_cases(),
    @operand_and_command_cases(),
    @syntax_and_address_cases(),
    @multi_file_address_cases(),
    @address_error_and_substitution_cases(),
    @matching_cases(),
    @extended_cases(),
    @locale_cases(),
    @in_place_cases(),
    @null_data_cases(),
    @separate_cases(),
    @regex_cases(),
    @mixed_cases(),
    @option_corner_cases(),
    @text_command_cases(),
    @shell_cases(),
    @syntax_corner_cases(),
    @wrap_cases(),
    @passed_range_cases(),
    @exit_status_cases(),
    @script_file_cases(),
  ]
  var seen: Map[Int] = {}
  let cases: List[Case] = collect {
    for draft in drafts {
      let number = (seen.get(draft.family) ?? 0) + 1
      seen[draft.family] = number
      let name = f"{draft.family}-{number:03}"
      yield {
        name: name,
        args: draft.args,
        stdin: draft.stdin,
        show: draft.show,
        env: draft.env,
        setup: draft.setup,
        skip: skip_reason(name, draft.args, draft.env),
      }
    }
  }
  cases
}
