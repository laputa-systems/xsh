##! Cases for the patch applet. generate.xsh runs each one under GNU patch and stores the result.
##!
##! The unified and context diffs that the Python table built with difflib are kept here as literal patch text.

## One regular file of a case's starting tree, by its path relative to the tree.
export type Entry = {path: Str, data: Bytes}

## A symbolic link of a case's starting tree.
export type Link = {path: Str, target: Str}

## A `chmod MODE PATH` step that runs before patch.
export type Chmod = {mode: Str, path: Str}

## A `touch -d @SECONDS PATH` step that runs before patch.
export type Touch = {seconds: Str, path: Str}

## An environment variable that is exported before patch.
export type Variable = {name: Str, value: Str}

# A replacement for one line of `twenty`.
type Edit = {line: Int, text: Str}

## One case. A null `stdin` gives patch an empty standard input and writes no `stdin` file.
export type Case = {
  name: Str,
  args: List[Str],
  stdin: Str?,
  files: List[Entry],
  links: List[Link],
  dirs: List[Str],
  chmod: List[Chmod],
  touch: List[Touch],
  mtimes: List[Str],
  environment: List[Variable],
}

# The base file, its edit, and the patch between them in each format.
const base = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n"
const edited = "1\n2\n3\nnew three\n4\nFIVE\n6\n7\n8\n10\n11\n12\n"
const pu = "--- f\n+++ f\n@@ -1,12 +1,12 @@\n 1\n 2\n 3\n+new three\n 4\n-5\n+FIVE\n 6\n 7\n 8\n-9\n 10\n 11\n 12\n"
const pc = "*** f\n--- f\n***************\n*** 1,12 ****\n  1\n  2\n  3\n  4\n! 5\n  6\n  7\n  8\n- 9\n  10\n  11\n  12\n--- 1,12 ----\n  1\n  2\n  3\n+ new three\n  4\n! FIVE\n  6\n  7\n  8\n  10\n  11\n  12\n"
const pn = "3a4\n> new three\n5c6\n< 5\n---\n> FIVE\n9d9\n< 9\n"
const pe = "9d\n5c\nFIVE\n.\n3a\nnew three\n.\n"

# Created and deleted files.
const pcreate = "--- /dev/null\n+++ n\n@@ -0,0 +1,2 @@\n+a\n+b\n"
const pdelete = "--- d\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-a\n-b\n"

# Git patches.
const g_mod = "diff --git a/a b/a\nindex 1111111..2222222 100644\n--- a/a\n+++ b/a\n@@ -1,3 +1,3 @@\n 1\n-2\n+TWO\n 3\n"
const g_new = "diff --git a/newf b/newf\nnew file mode 100755\nindex 0000000..2222222\n--- /dev/null\n+++ b/newf\n@@ -0,0 +1,2 @@\n+hello\n+world\n"
const g_del = "diff --git a/a b/a\ndeleted file mode 100644\nindex 1111111..0000000\n--- a/a\n+++ /dev/null\n@@ -1,3 +0,0 @@\n-1\n-2\n-3\n"
const g_ren = "diff --git a/a b/renamed\nsimilarity index 100%\nrename from a\nrename to renamed\n"
const g_renedit = "diff --git a/a b/renamed\nsimilarity index 66%\nrename from a\nrename to renamed\nindex 1111111..2222222 100644\n--- a/a\n+++ b/renamed\n@@ -1,3 +1,3 @@\n 1\n-2\n+TWO\n 3\n"
const g_copy = "diff --git a/a b/copied\nsimilarity index 100%\ncopy from a\ncopy to copied\n"
const g_mode = "diff --git a/exe b/exe\nold mode 100644\nnew mode 100755\n"
const g_modeback = "diff --git a/exe b/exe\nold mode 100755\nnew mode 100644\n"
const g_bin = "diff --git a/bin b/bin\nnew file mode 100644\nindex 0000000..2222222\nGIT binary patch\nliteral 4\nLcmZQzU|?VZ00jU6\n\n"
const g_link = "diff --git a/ln b/ln\nnew file mode 120000\nindex 0000000..2222222\n--- /dev/null\n+++ b/ln\n@@ -0,0 +1 @@\n+target\n\\ No newline at end of file\n"
const g_empty = "diff --git a/e b/e\nnew file mode 100644\nindex 0000000..e69de29\n"
const g_across = "diff --git a/sub/g b/other/h\nsimilarity index 100%\nrename from sub/g\nrename to other/h\n"

pure nums(first: Int, last: Int) -> Str {
  [f"{number}\n" for number in range(first, last + 1)].join("")
}

pure lines(...items: List[Str]) -> Str {
  [f"{item}\n" for item in items].join("")
}

# The lines 1 to 20, with the lines named in `edits` replaced.
pure twenty(edits: List[Edit]) -> Str {
  var out = ""
  for number in range(1, 21) {
    var text = f"{number}"
    for edit in edits {
      if edit.line == number {
        text = edit.text
      }
    }

    out += f"{text}\n"
  }

  out
}

pure file(location: Str, text: Str) -> Entry {
  {path: location, data: bytes.from_text(text)}
}

pure binary(location: Str, data: Bytes) -> Entry {
  {path: location, data}
}

# `args` holds words that are separated by spaces and need no quoting.
pure case(
  name: Str,
  args: Str,
  files: List[Entry] = [],
  stdin: Str? = null,
  links: List[Link] = [],
  dirs: List[Str] = [],
  chmod: List[Chmod] = [],
  touch: List[Touch] = [],
  mtimes: List[Str] = [],
  environment: List[Variable] = [],
) -> Case {
  {name, args: args.words(), stdin, files, links, dirs, chmod, touch, mtimes, environment}
}

# A one-hunk patch that changes `a` to `z` in the file that its headers name.
pure sel_patch(old: Str, new: Str) -> Str {
  f"--- {old}\n+++ {new}\n@@ -1 +1 @@\n-a\n+z\n"
}

# A patch with a `Prereq:` line that needs `words` in a file that holds `version`.
pure prerequisite(words: Str, version: Str) -> Str {
  f"Prereq: {words}\n--- t\n+++ t\n@@ -1,2 +1,2 @@\n version {version}\n-x\n+y\n"
}

# Formats and operand forms
pure formats_and_operand_forms() -> List[Case] {
  var out: List[Case] = []
  out += [case("unified-operand", "t pu", [file("t", base), file("pu", pu)])]
  out += [case("unified-stdin", "t", [file("t", base)], stdin: pu)]
  out += [case("unified-named-by-header", "", [file("f", base)], stdin: pu)]
  out += [case("context-operand", "t pc", [file("t", base), file("pc", pc)])]
  out += [case("normal-operand", "t pn", [file("t", base), file("pn", pn)])]
  out += [case("normal-stdin", "t", [file("t", base)], stdin: pn)]
  out += [case("ed-operand", "t pe", [file("t", base), file("pe", pe)])]
  out += [case("ed-flag", "-e t pe", [file("t", base), file("pe", pe)])]
  out += [case("forced-unified", "-u t pu", [file("t", base), file("pu", pu)])]
  out += [case("forced-unified-on-context", "-u t pc", [file("t", base), file("pc", pc)])]
  out += [case("forced-context", "-c t pc", [file("t", base), file("pc", pc)])]
  out += [case("forced-context-on-unified", "-c t pu", [file("t", base), file("pu", pu)])]
  out += [case("forced-normal", "-n t pn", [file("t", base), file("pn", pn)])]
  out += [case("forced-normal-on-unified", "-n t pu", [file("t", base), file("pu", pu)])]
  out += [case("forced-ed-on-unified", "-e t pu", [file("t", base), file("pu", pu)])]
  out += [case("long-forced-formats", "--unified --context t pu", [file("t", base), file("pu", pu)])]
  out += [
    case(
      "context-pure-add",
      "t p",
      [
        file("t", base),
        file("p", "*** f\n--- f\n***************\n*** 1,6 ****\n--- 1,8 ----\n  1\n  2\n  3\n+ x\n+ y\n  4\n  5\n  6\n"),
      ],
    ),
  ]
  out += [
    case(
      "context-pure-delete",
      "t p",
      [
        file("t", base),
        file(
          "p",
          "*** f\n--- f\n***************\n*** 3,12 ****\n  3\n  4\n  5\n- 6\n  7\n  8\n  9\n  10\n  11\n- 12\n--- 3,10 ----\n",
        ),
      ],
    ),
  ]
  out += [
    case("unified-pure-add-at-start", "t p", [file("t", base), file("p", "--- f\n+++ f\n@@ -0,0 +1,2 @@\n+a\n+b\n")]),
  ]
  out += [
    case(
      "unified-zero-context",
      "t p",
      [
        file("t", base),
        file("p", "--- f\n+++ f\n@@ -5 +5 @@\n-5\n+five\n@@ -9,0 +10 @@\n+nine and a half\n"),
      ],
    ),
  ]
  out += [
    case(
      "unified-missing-newline-final-marker",
      "t p",
      [
        file("t", "a\nb\nc"),
        file("p", "--- f\n+++ f\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n-c\n\\ No newline at end of file\n+c\n"),
      ],
    ),
  ]
  out += [
    case(
      "unified-function-text-kept-in-reject",
      "t p",
      [
        file("t", nums(1, 3)),
        file("p", "--- f\n+++ f\n@@ -1,2 +1,2 @@ void main()\n 9\n-8\n+7\n"),
      ],
    ),
  ]
  out += [case("hunk-only-no-header", "t p", [file("t", base), file("p", "@@ -3,3 +3,3 @@\n 3\n-4\n+FOUR\n 5\n")])]
  out += [
    case(
      "preamble-and-trailer",
      "t p",
      [
        file("t", base),
        file("p", "This is a message.\nIt precedes the patch.\n\n" + pu + "-- \ntrailing signature\n"),
      ],
    ),
  ]
  out += [
    case(
      "two-files-one-patch",
      "",
      [
        file("x", "a\n"),
        file("y", "b\n"),
      ],
      stdin: "--- x\n+++ x\n@@ -1 +1 @@\n-a\n+A\n--- y\n+++ y\n@@ -1 +1 @@\n-b\n+B\n",
    ),
  ]
  out += [
    case(
      "two-files-with-named-operand",
      "z",
      [
        file("z", "a\n"),
        file("x", "a\n"),
        file("y", "A\n"),
      ],
      stdin: "--- x\n+++ x\n@@ -1 +1 @@\n-a\n+A\n--- y\n+++ y\n@@ -1 +1 @@\n-A\n+AA\n",
    ),
  ]
  out += [
    case(
      "index-line-names-file",
      "",
      [
        file("ix", "1\n"),
      ],
      stdin: "Index: ix\n===================================================================\n@@ -1 +1 @@\n-1\n+2\n",
    ),
  ]
  out += [
    case(
      "index-line-vs-headers",
      "",
      [
        file("ix", "1\n"),
      ],
      stdin: "Index: ix\n===\n--- ix.orig\n+++ ix.new\n@@ -1 +1 @@\n-1\n+2\n",
    ),
  ]
  out += [case("empty-input", "t", [file("t", base)], stdin: "")]
  out += [case("garbage-input", "t", [file("t", base)], stdin: "hello\nworld\n")]
  out += [case("header-only-input", "t", [file("t", base)], stdin: "--- f\n+++ f\n")]
  out
}

# Offsets and fuzz
pure offsets_and_fuzz() -> List[Case] {
  let out: List[Case] = collect {
    yield case("offset-forward", "t pu", [file("t", "a\nb\n" + base), file("pu", pu)])
    yield case(
      "offset-negative",
      "t p",
      [file("t", nums(4, 12)), file("p", "--- f\n+++ f\n@@ -7,3 +7,3 @@\n 7\n-8\n+EIGHT\n 9\n")],
    )
    yield case(
      "offset-two-hunks-shifted",
      "h p",
      [
        file("h", nums(101, 110) + nums(1, 40)),
        file(
          "p",
          "--- f\n+++ f\n@@ -2,9 +2,6 @@\n 2\n 3\n 4\n-5\n-6\n-7\n 8\n 9\n 10\n@@ -27,12 +24,14 @@\n 27\n 28\n 29\n-30\n+X30\n 31\n 32\n 33\n 34\n 35\n+ins1\n+ins2\n 36\n 37\n 38\n",
        ),
      ],
    )
    yield case(
      "offset-first-hunk-fails",
      "h p",
      [
        file("h", nums(1, 4) + "zz\n" + nums(6, 40)),
        file(
          "p",
          "--- f\n+++ f\n@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+FIVE\n 6\n 7\n 8\n@@ -27,7 +27,7 @@\n 27\n 28\n 29\n-30\n+X30\n 31\n 32\n 33\n",
        ),
      ],
    )
    yield case(
      "offset-second-hunk-fails",
      "h p",
      [
        file("h", nums(1, 28) + "q1\nq2\n" + nums(29, 40)),
        file(
          "p",
          "--- f\n+++ f\n@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+FIVE\n 6\n 7\n 8\n@@ -27,7 +27,7 @@\n 27\n 28\n 29\n-30\n+X30\n 31\n 32\n 33\n",
        ),
      ],
    )
    yield case(
      "fuzz-one-line",
      "t p",
      [file("t", nums(1, 8) + "N9\n10\n11\n12\n"), file("p", "--- f\n+++ f\n@@ -9,3 +9,3 @@\n 9\n-10\n+TEN\n 11\n")],
    )
    for {tag, edits, fuzz} in [
      {tag: "fuzz0-ctx1", edits: [{line: 9, text: "N9"}], fuzz: 0},
      {tag: "fuzz1-ctx1", edits: [{line: 9, text: "N9"}], fuzz: 1},
      {tag: "fuzz1-ctx1-both", edits: [{line: 9, text: "N9"}, {line: 11, text: "N11"}], fuzz: 1},
      {tag: "fuzz2-ctx1-both", edits: [{line: 9, text: "N9"}, {line: 11, text: "N11"}], fuzz: 2},
    ] {
      yield case(
        f"fuzz-{tag}",
        f"-F {fuzz} t p",
        [file("t", twenty(edits)), file("p", "--- f\n+++ f\n@@ -9,3 +9,3 @@\n 9\n-10\n+TEN\n 11\n")],
      )
    }

    for {tag, edits, fuzz} in [
      {
        tag: "fuzz0-ctx3-last",
        edits: [
          {
            line: 9,
            text: "N9",
          },
        ],
        fuzz: 0,
      },
      {
        tag: "fuzz1-ctx3-last",
        edits: [
          {
            line: 9,
            text: "N9",
          },
        ],
        fuzz: 1,
      },
      {
        tag: "fuzz1-ctx3-outer",
        edits: [
          {
            line: 7,
            text: "N7",
          },
          {
            line: 13,
            text: "N13",
          },
        ],
        fuzz: 1,
      },
      {
        tag: "fuzz2-ctx3-inner",
        edits: [
          {
            line: 8,
            text: "N8",
          },
          {
            line: 9,
            text: "N9",
          },
          {
            line: 11,
            text: "N11",
          },
          {
            line: 12,
            text: "N12",
          },
        ],
        fuzz: 2,
      },
      {
        tag: "fuzz3-ctx3-inner",
        edits: [
          {
            line: 8,
            text: "N8",
          },
          {
            line: 9,
            text: "N9",
          },
          {
            line: 11,
            text: "N11",
          },
          {
            line: 12,
            text: "N12",
          },
        ],
        fuzz: 3,
      },
      {
        tag: "fuzz3-ctx3-all",
        edits: [
          {
            line: 7,
            text: "N7",
          },
          {
            line: 8,
            text: "N8",
          },
          {
            line: 9,
            text: "N9",
          },
          {
            line: 11,
            text: "N11",
          },
          {
            line: 12,
            text: "N12",
          },
          {
            line: 13,
            text: "N13",
          },
        ],
        fuzz: 3,
      },
      {
        tag: "fuzz4-ctx3-all",
        edits: [
          {
            line: 7,
            text: "N7",
          },
          {
            line: 8,
            text: "N8",
          },
          {
            line: 9,
            text: "N9",
          },
          {
            line: 11,
            text: "N11",
          },
          {
            line: 12,
            text: "N12",
          },
          {
            line: 13,
            text: "N13",
          },
        ],
        fuzz: 4,
      },
    ] {
      yield case(
        f"fuzz-{tag}",
        f"-F {fuzz} t p",
        [file("t", twenty(edits)), file("p", "--- f\n+++ f\n@@ -7,7 +7,7 @@\n 7\n 8\n 9\n-10\n+TEN\n 11\n 12\n 13\n")],
      )
    }

    yield case(
      "fuzz-default-two",
      "t p",
      [
        file("t", twenty([{line: 7, text: "N7"}, {line: 8, text: "N8"}, {line: 12, text: "N12"}, {line: 13, text: "N13"}])),
        file("p", "--- f\n+++ f\n@@ -7,7 +7,7 @@\n 7\n 8\n 9\n-10\n+TEN\n 11\n 12\n 13\n"),
      ],
    )
    yield case("fuzz-bad-number", "-F x t pu", [file("t", base), file("pu", pu)])
    yield case(
      "ignore-whitespace-off",
      "t p",
      [file("t", "a  b\nc d\ne\n"), file("p", "--- w\n+++ w\n@@ -1,3 +1,3 @@\n a b\n-  c   d\n+X\n e\n")],
    )
    yield case(
      "ignore-whitespace-on",
      "-l t p",
      [file("t", "a  b\nc d\ne\n"), file("p", "--- w\n+++ w\n@@ -1,3 +1,3 @@\n a b\n-  c   d\n+X\n e\n")],
    )
    yield case(
      "ignore-whitespace-trailing",
      "-l t p",
      [file("t", "a b  \n\tc d \ne\n"), file("p", "--- w\n+++ w\n@@ -1,3 +1,3 @@\n a b\n-  c   d\n+X\n e\n")],
    )
    yield case(
      "ignore-whitespace-long",
      "--ignore-whitespace t p",
      [file("t", "a  b\nc d\ne\n"), file("p", "--- w\n+++ w\n@@ -1,3 +1,3 @@\n a b\n-  c   d\n+X\n e\n")],
    )
  }
  out
}

# Rejects
pure rejects() -> List[Case] {
  var out: List[Case] = []
  out += [
    case(
      "reject-unified",
      "t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
    ),
  ]
  out += [
    case(
      "reject-context",
      "t pc",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pc", pc),
      ],
    ),
  ]
  out += [
    case(
      "reject-normal",
      "t pn",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pn", pn),
      ],
    ),
  ]
  out += [
    case("reject-normal-change", "t p", [file("t", nums(1, 12)), file("p", "3,4c3,5\n< x\n< y\n---\n> a\n> b\n> c\n")]),
  ]
  out += [case("reject-normal-delete", "t p", [file("t", nums(1, 12)), file("p", "3,4d2\n< x\n< y\n")])]
  out += [
    case(
      "reject-file-option",
      "-r my.rej t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
    ),
  ]
  out += [
    case(
      "reject-file-long",
      "--reject-file=my.rej t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
    ),
  ]
  out += [
    case(
      "reject-file-in-directory",
      "-r rd/x.rej t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
      dirs: [
        "rd",
      ],
    ),
  ]
  out += [
    case(
      "reject-format-unified-on-context",
      "--reject-format=unified t pc",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pc", pc),
      ],
    ),
  ]
  out += [
    case(
      "reject-format-context-on-unified",
      "--reject-format=context t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
    ),
  ]
  out += [case("reject-format-bad", "--reject-format=bogus t pu", [file("t", base), file("pu", pu)])]
  out += [
    case(
      "reject-second-hunk-shifted-header",
      "t p",
      [
        file("t", nums(1, 29) + "zz\n" + nums(31, 40)),
        file(
          "p",
          "--- f\n+++ f\n@@ -2,7 +2,9 @@\n 2\n 3\n 4\n-5\n+FIVE\n+extra1\n+extra2\n 6\n 7\n 8\n@@ -27,7 +29,7 @@\n 27\n 28\n 29\n-30\n+THIRTY\n 31\n 32\n 33\n",
        ),
      ],
    ),
  ]
  out += [
    case(
      "reject-second-hunk-context",
      "t p",
      [
        file("t", nums(1, 29) + "zz\n" + nums(31, 40)),
        file(
          "p",
          "*** f\n--- f\n***************\n*** 2,8 ****\n  2\n  3\n  4\n! 5\n  6\n  7\n  8\n--- 2,10 ----\n  2\n  3\n  4\n! FIVE\n! extra1\n! extra2\n  6\n  7\n  8\n***************\n*** 27,33 ****\n  27\n  28\n  29\n! 30\n  31\n  32\n  33\n--- 29,35 ----\n  27\n  28\n  29\n! THIRTY\n  31\n  32\n  33\n",
        ),
      ],
    ),
  ]
  out += [
    case(
      "reject-with-timestamps",
      "t p",
      [
        file("t", lines("1", "zz", "3")),
        file(
          "p",
          "--- f\t2020-01-02 03:04:05.000000000 +0000\n+++ f\t2020-01-02 03:04:06.000000000 +0000\n@@ -1,3 +1,3 @@\n 1\n-2\n+TWO\n 3\n",
        ),
      ],
    ),
  ]
  out += [
    case(
      "reject-no-newline-at-end",
      "t p",
      [
        file("t", nums(1, 3)),
        file("p", "--- f\n+++ f\n@@ -1,3 +1,3 @@\n 1\n-X\n+2\n-3\n\\ No newline at end of file\n+3\n"),
      ],
    ),
  ]
  out += [
    case(
      "reject-only-fails-when-dry-run",
      "--dry-run t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
    ),
  ]
  out += [
    case(
      "reject-quiet",
      "-s t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
    ),
  ]
  out += [
    case(
      "reject-force",
      "-f t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
    ),
  ]
  out += [case("reject-missing-named-file", "nosuch pu", [file("pu", pu)])]
  out += [
    case(
      "reject-no-backup-if-mismatch",
      "--no-backup-if-mismatch t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
    ),
  ]
  out
}

# Reversed patches
pure reversed_patches() -> List[Case] {
  var out: List[Case] = []
  let base40 = nums(1, 40)
  let both = nums(1, 4) + "FIVE\n" + nums(6, 29) + "THIRTY\n" + nums(31, 40)
  let rp = "--- f\n+++ f\n@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+FIVE\n 6\n 7\n 8\n@@ -27,7 +27,7 @@\n 27\n 28\n 29\n-30\n+THIRTY\n 31\n 32\n 33\n"
  out += [case("reverse-explicit", "-R t p", [file("t", both), file("p", rp)])]
  out += [case("reverse-explicit-long", "--reverse t p", [file("t", both), file("p", rp)])]
  out += [case("reverse-detected-default", "t p", [file("t", both), file("p", rp)])]
  out += [case("reverse-detected-force", "-f t p", [file("t", both), file("p", rp)])]
  out += [case("reverse-detected-batch", "-t t p", [file("t", both), file("p", rp)])]
  out += [case("reverse-detected-forward", "-N t p", [file("t", both), file("p", rp)])]
  out += [case("reverse-detected-forward-quiet", "-s -N t p", [file("t", both), file("p", rp)])]
  out += [
    case(
      "reverse-second-hunk-applied-default",
      "t p",
      [
        file("t", nums(1, 29) + "THIRTY\n" + nums(31, 40)),
        file("p", rp),
      ],
    ),
  ]
  out += [
    case(
      "reverse-second-hunk-applied-forward",
      "-N t p",
      [
        file("t", nums(1, 29) + "THIRTY\n" + nums(31, 40)),
        file("p", rp),
      ],
    ),
  ]
  out += [
    case("reverse-first-hunk-applied-force", "-f t p", [file("t", nums(1, 4) + "FIVE\n" + nums(6, 40)), file("p", rp)]),
  ]
  out += [case("unreversed-with-r-default", "-R t p", [file("t", base40), file("p", rp)])]
  out += [case("unreversed-with-r-batch", "-R -t t p", [file("t", base40), file("p", rp)])]
  out += [case("unreversed-with-r-force", "-R -f t p", [file("t", base40), file("p", rp)])]
  out += [case("unreversed-with-r-forward", "-R -N t p", [file("t", base40), file("p", rp)])]
  out += [
    case(
      "reverse-reject",
      "-R t p",
      [
        file("t", nums(1, 4) + "zz\n" + nums(6, 29) + "THIRTY\n" + nums(31, 40)),
        file("p", rp),
      ],
    ),
  ]
  out += [case("reverse-context-diff", "-R t pc", [file("t", edited), file("pc", pc)])]
  out += [case("reverse-normal-diff", "-R t pn", [file("t", edited), file("pn", pn)])]
  out
}

# File name selection
pure file_name_selection() -> List[Case] {
  let sel = [file("a/f", "a\n"), file("b/f", "a\n"), file("g", "a\n"), file("d/e/h", "a\n")]
  let out: List[Case] = collect {
    for {tag, old, new, opts} in [
      {tag: "both-exist-old-wins", old: "a/f", new: "b/f", opts: "-p0"},
      {tag: "old-exists-new-missing", old: "a/f", new: "nob/f", opts: "-p0"},
      {tag: "old-missing-new-exists", old: "noa/f", new: "b/f", opts: "-p0"},
      {tag: "neither-exists", old: "noa/f", new: "nob/f", opts: "-p0"},
      {tag: "fewer-components-wins", old: "g", new: "a/f", opts: "-p0"},
      {tag: "fewer-components-wins-new", old: "a/f", new: "g", opts: "-p0"},
      {tag: "deep-vs-shallow", old: "d/e/h", new: "g", opts: "-p0"},
      {tag: "strip-one-missing", old: "a/f", new: "b/f", opts: "-p1"},
      {tag: "strip-default-basename", old: "a/f", new: "b/f", opts: ""},
      {tag: "old-devnull-new-exists", old: "/dev/null", new: "g", opts: "-p0"},
      {tag: "new-devnull-old-exists", old: "g", new: "/dev/null", opts: "-p0"},
      {tag: "devnull-then-missing", old: "/dev/null", new: "noexist", opts: "-p0"},
      {tag: "missing-then-devnull", old: "noexist", new: "/dev/null", opts: "-p0"},
    ] {
      yield case("select-" + tag, opts, sel, stdin: sel_patch(old, new))
    }

    yield case(
      "select-strip-two-components",
      "-p2",
      [file("f", "a\n"), file("x/y/f", "a\n")],
      stdin: "--- x/y/f\n+++ x/y/f\n@@ -1 +1 @@\n-a\n+z\n",
    )
    yield case(
      "select-strip-too-many",
      "-p3",
      [file("f", "a\n"), file("x/y/f", "a\n")],
      stdin: "--- x/y/f\n+++ x/y/f\n@@ -1 +1 @@\n-a\n+z\n",
    )
    yield case(
      "select-strip-doubled-slashes",
      "-p1",
      [file("y/f", "a\n")],
      stdin: "--- x//y/f\n+++ x//y/f\n@@ -1 +1 @@\n-a\n+z\n",
    )
    yield case("select-strip-bad-number", "-p x", [file("f", "a\n")], stdin: sel_patch("f", "f"))
    yield case("select-strip-negative", "-p -1", [file("f", "a\n")], stdin: sel_patch("f", "f"))
    yield case("select-strip-long-form", "--strip=1", [file("f", "a\n")], stdin: sel_patch("a/f", "a/f"))
    yield case(
      "select-name-with-tab-timestamp",
      "",
      [file("a b", "a\n")],
      stdin: "--- a b\t2020-01-01\n+++ a b\t2020-01-01\n@@ -1 +1 @@\n-a\n+z\n",
    )
    yield case("select-name-ends-at-space", "", [file("a b", "a\n")], stdin: "--- a b\n+++ a b\n@@ -1 +1 @@\n-a\n+z\n")
    yield case("select-name-quoted", "", [file("a b", "a\n")], stdin: "--- \"a b\"\n+++ \"a b\"\n@@ -1 +1 @@\n-a\n+z\n")
    yield case(
      "select-name-with-timestamp-no-tab",
      "",
      [file("f", "a\n")],
      stdin: "--- f 2020-01-01 10:00:00.000000000 +0000\n+++ f 2020-01-01 10:00:00.000000000 +0000\n@@ -1 +1 @@\n-a\n+z\n",
    )
    yield case("select-dotdot-refused", "-p0", stdin: "--- /dev/null\n+++ ../outside\n@@ -0,0 +1 @@\n+bad\n")
    yield case("select-dotdot-inside-refused", "-p0", stdin: "--- /dev/null\n+++ sub/../x\n@@ -0,0 +1 @@\n+bad\n")
    yield case("select-absolute-refused", "-p0", stdin: "--- /dev/null\n+++ /tmp/abs_x\n@@ -0,0 +1 @@\n+bad\n")
    yield case(
      "select-symlink-directory-refused",
      "-p0",
      stdin: "--- /dev/null\n+++ lnk/zz\n@@ -0,0 +1 @@\n+bad\n",
      links: [{path: "lnk", target: "elsewhere"}],
      dirs: ["elsewhere"],
    )
    yield case("select-not-found-quiet", "-s", stdin: sel_patch("nof", "nof"))
    yield case("select-not-found-force", "-f", stdin: sel_patch("nof", "nof"))
    yield case("select-not-found-batch", "-t", stdin: sel_patch("nof", "nof"))
    yield case("select-not-found-two-hunks", "", stdin: "--- nf\n+++ nf\n@@ -1 +1 @@\n-a\n+z\n@@ -5 +5 @@\n-b\n+y\n")
    yield case("select-not-found-preamble", "", stdin: "some preamble\n--- nf\n+++ nf\n@@ -1 +1 @@\n-a\n+z\n")
    yield case("select-operand-overrides-headers", "g", [file("g", "a\n")], stdin: sel_patch("nope", "nope2"))
    yield case("select-operand-with-p", "-p1 g", [file("g", "a\n")], stdin: sel_patch("a/f", "a/f"))
  }
  out
}

# Create and delete
pure create_and_delete() -> List[Case] {
  var out: List[Case] = []
  out += [case("create-new-file", "", stdin: pcreate)]
  out += [case("create-over-empty-file", "", [file("n", "")], stdin: pcreate)]
  out += [case("create-over-content-default", "", [file("n", "old\n")], stdin: pcreate)]
  out += [case("create-over-content-force", "-f", [file("n", "old\n")], stdin: pcreate)]
  out += [case("create-over-content-batch", "-t", [file("n", "old\n")], stdin: pcreate)]
  out += [case("create-over-content-forward", "-N", [file("n", "old\n")], stdin: pcreate)]
  out += [case("create-over-matching-content", "", [file("n", "a\nb\n")], stdin: pcreate)]
  out += [case("create-via-zero-range-same-names", "", stdin: "--- n\n+++ n\n@@ -0,0 +1,2 @@\n+a\n+b\n")]
  out += [
    case(
      "create-via-epoch-timestamp",
      "",
      stdin: "--- n\t1970-01-01 00:00:00.000000000 +0000\n+++ n\t2020-01-01 00:00:00.000000000 +0000\n@@ -0,0 +1,2 @@\n+a\n+b\n",
    ),
  ]
  out += [case("create-in-new-directories", "-p0", stdin: "--- /dev/null\n+++ sub/dir/n\n@@ -0,0 +1,2 @@\n+a\n+b\n")]
  out += [case("create-named-operand", "m", stdin: pcreate)]
  out += [
    case(
      "create-reversed-removes-file",
      "-R -p0",
      [
        file("n", "a\nb\n"),
      ],
      stdin: "--- /dev/null\n+++ n\n@@ -0,0 +1,2 @@\n+a\n+b\n",
    ),
  ]
  out += [
    case(
      "create-reversed-removes-empty-directories",
      "-R -p0",
      [
        file("sub/dir/n", "a\nb\n"),
      ],
      stdin: "--- /dev/null\n+++ sub/dir/n\n@@ -0,0 +1,2 @@\n+a\n+b\n",
    ),
  ]
  out += [case("create-reversed-nonexistent", "-R -p0", stdin: "--- /dev/null\n+++ n\n@@ -0,0 +1,2 @@\n+a\n+b\n")]
  out += [
    case(
      "create-context-diff",
      "",
      stdin: "*** /dev/null\n--- n\n***************\n*** 0 ****\n--- 1,2 ----\n+ a\n+ b\n",
    ),
  ]
  out += [case("delete-existing", "", [file("d", "a\nb\n")], stdin: pdelete)]
  out += [case("delete-missing-default", "", stdin: pdelete)]
  out += [case("delete-missing-force", "-f", stdin: pdelete)]
  out += [case("delete-missing-batch", "-t", stdin: pdelete)]
  out += [case("delete-missing-forward", "-N", stdin: pdelete)]
  out += [case("delete-mismatched-content", "", [file("d", "a\nx\n")], stdin: pdelete)]
  out += [case("delete-extra-content", "", [file("d", "a\nb\nc\n")], stdin: pdelete)]
  out += [
    case(
      "delete-same-names-leaves-empty",
      "",
      [
        file("delf", "a\nb\n"),
      ],
      stdin: "--- delf\n+++ delf\n@@ -1,2 +0,0 @@\n-a\n-b\n",
    ),
  ]
  out += [
    case(
      "delete-same-names-with-E",
      "-E",
      [
        file("delf", "a\nb\n"),
      ],
      stdin: "--- delf\n+++ delf\n@@ -1,2 +0,0 @@\n-a\n-b\n",
    ),
  ]
  out += [
    case(
      "delete-epoch-new-name",
      "",
      [
        file("delf", "a\nb\n"),
      ],
      stdin: "--- delf\n+++ delf\t1970-01-01 00:00:00.000000000 +0000\n@@ -1,2 +0,0 @@\n-a\n-b\n",
    ),
  ]
  out += [
    case("delete-with-E-and-content-left", "-E", [file("n", "old\n")], stdin: "--- n\n+++ n\n@@ -1 +1 @@\n-old\n+\n"),
  ]
  out += [
    case("delete-E-long", "--remove-empty-files", [file("n", "old\n")], stdin: "--- n\n+++ n\n@@ -1 +0,0 @@\n-old\n"),
  ]
  out += [
    case(
      "delete-removes-empty-directories",
      "-p0",
      [
        file("sub/dir/n", "a\n"),
      ],
      stdin: "--- sub/dir/n\n+++ /dev/null\n@@ -1 +0,0 @@\n-a\n",
    ),
  ]
  out += [
    case(
      "devnull-with-ordinary-hunk",
      "",
      [
        file("n", "old\n"),
      ],
      stdin: "--- /dev/null\n+++ n\n@@ -1 +1 @@\n-old\n+new\n",
    ),
  ]
  out += [
    case(
      "delete-devnull-ordinary-hunk",
      "-p0",
      [
        file("g", "a\n"),
      ],
      stdin: "--- g\n+++ /dev/null\n@@ -1 +1 @@\n-a\n+z\n",
    ),
  ]
  out
}

# Backups
pure backups() -> List[Case] {
  var out: List[Case] = []
  let subpu = pu.replace("--- f\n+++ f\n", with: "--- sub/t\n+++ sub/t\n")
  out += [case("backup-flag", "-b t pu", [file("t", base), file("pu", pu)])]
  out += [case("backup-long", "--backup t pu", [file("t", base), file("pu", pu)])]
  out += [case("backup-suffix", "-b -z .bak t pu", [file("t", base), file("pu", pu)])]
  out += [case("backup-suffix-long", "--backup --suffix=.sfx t pu", [file("t", base), file("pu", pu)])]
  out += [case("backup-prefix-new-directory", "-b -B bk/ t pu", [file("t", base), file("pu", pu)])]
  out += [case("backup-prefix-existing-directory", "-b -B bk/ t pu", [file("t", base), file("pu", pu)], dirs: ["bk"])]
  out += [case("backup-basename-prefix", "-b -Y pre- t pu", [file("t", base), file("pu", pu)])]
  out += [case("backup-basename-prefix-in-directory", "-p0 -b -Y pre-", [file("sub/t", base)], stdin: subpu)]
  out += [case("backup-prefix-in-directory", "-p0 -b -B pre-", [file("sub/t", base)], stdin: subpu)]
  out += [case("backup-prefix-and-suffix", "-p0 -b -B bk/ -z .x", [file("sub/t", base)], stdin: subpu)]
  out += [case("backup-numbered", "-p0 -b -V numbered", [file("sub/t", base)], stdin: subpu)]
  out += [
    case(
      "backup-numbered-continues",
      "-p0 -b -V numbered",
      [
        file("sub/t", base),
        file("sub/t.~1~", "one\n"),
        file("sub/t.~2~", "two\n"),
      ],
      stdin: subpu,
    ),
  ]
  out += [
    case(
      "backup-existing-with-numbered",
      "-p0 -b -V existing",
      [
        file("sub/t", base),
        file("sub/t.~1~", "one\n"),
      ],
      stdin: subpu,
    ),
  ]
  out += [case("backup-existing-without-numbered", "-p0 -b -V existing", [file("sub/t", base)], stdin: subpu)]
  out += [
    case(
      "backup-simple-with-numbered",
      "-p0 -b -V simple",
      [
        file("sub/t", base),
        file("sub/t.~1~", "one\n"),
      ],
      stdin: subpu,
    ),
  ]
  out += [
    case("backup-never-alias", "-p0 -b -V never", [file("sub/t", base), file("sub/t.~1~", "one\n")], stdin: subpu),
  ]
  out += [
    case(
      "backup-none-follows-existing",
      "-p0 -b -V none",
      [
        file("sub/t", base),
        file("sub/t.~1~", "one\n"),
      ],
      stdin: subpu,
    ),
  ]
  out += [case("backup-t-alias-numbered", "-p0 -b -V t", [file("sub/t", base)], stdin: subpu)]
  out += [case("backup-bad-style", "-p0 -b -V bogus", [file("sub/t", base)], stdin: subpu)]
  out += [
    case(
      "backup-style-from-patch-env",
      "-p0 -b",
      [
        file("sub/t", base),
      ],
      stdin: subpu,
      environment: [
        {
          name: "PATCH_VERSION_CONTROL",
          value: "numbered",
        },
      ],
    ),
  ]
  out += [
    case(
      "backup-style-from-env",
      "-p0 -b",
      [
        file("sub/t", base),
      ],
      stdin: subpu,
      environment: [
        {
          name: "VERSION_CONTROL",
          value: "numbered",
        },
      ],
    ),
  ]
  out += [case("backup-if-mismatch-offset", "t pu", [file("t", "a\n" + base), file("pu", pu)])]
  out += [
    case(
      "backup-if-mismatch-posix-env",
      "t pu",
      [
        file("t", "a\n" + base),
        file("pu", pu),
      ],
      environment: [
        {
          name: "POSIXLY_CORRECT",
          value: "1",
        },
      ],
    ),
  ]
  out += [case("backup-if-mismatch-posix-option", "--posix t pu", [file("t", "a\n" + base), file("pu", pu)])]
  out += [
    case(
      "backup-if-mismatch-explicit",
      "--backup-if-mismatch t pu",
      [
        file("t", "a\n" + base),
        file("pu", pu),
      ],
      environment: [
        {
          name: "POSIXLY_CORRECT",
          value: "1",
        },
      ],
    ),
  ]
  out += [
    case("backup-no-backup-if-mismatch", "--no-backup-if-mismatch t pu", [file("t", "a\n" + base), file("pu", pu)]),
  ]
  out += [case("backup-clean-apply-makes-none", "t pu", [file("t", base), file("pu", pu)])]
  out += [case("backup-with-output-option", "-b -o out t pu", [file("t", base), file("pu", pu)])]
  out += [case("backup-created-file-empty-backup", "-b", stdin: "--- /dev/null\n+++ n\n@@ -0,0 +1 @@\n+a\n")]
  out += [case("backup-named-missing-file-fails", "-b nosuch p", [file("p", "--- f\n+++ f\n@@ -1 +1 @@\n-a\n+b\n")])]
  out
}

# Miscellaneous options
pure miscellaneous_options() -> List[Case] {
  var out: List[Case] = []
  out += [case("directory-option", "-d dir1 t pu", [file("dir1/t", base), file("pu", pu)])]
  out += [case("directory-option-input-inside", "-d dir1 -i pu t", [file("dir1/t", base), file("dir1/pu", pu)])]
  out += [case("directory-option-input-outside", "-d dir1 -i ../pu t", [file("dir1/t", base), file("pu", pu)])]
  out += [case("directory-option-long", "--directory=dir1 -i ../pu t", [file("dir1/t", base), file("pu", pu)])]
  out += [case("directory-option-missing", "-d nosuchdir -i pu", [file("pu", pu)])]
  out += [case("directory-option-not-a-directory", "-d t -i pu", [file("t", base), file("pu", pu)])]
  out += [case("input-option", "-i pu t", [file("t", base), file("pu", pu)])]
  out += [case("input-option-long", "--input=pu t", [file("t", base), file("pu", pu)])]
  out += [case("input-option-missing", "-i nosuch t", [file("t", base)])]
  out += [case("input-option-and-second-operand", "-i pu t other", [file("t", base), file("pu", pu)])]
  out += [case("input-stdin-dash", "t -", [file("t", base)], stdin: pu)]
  out += [case("output-option", "-o out t pu", [file("t", base), file("pu", pu)])]
  out += [case("output-option-new-directory-exists", "-o od/out t pu", [file("t", base), file("pu", pu)], dirs: ["od"])]
  out += [case("output-option-stdout", "-o - t pu", [file("t", base), file("pu", pu)])]
  out += [case("output-option-stdout-quiet", "-s -o - t pu", [file("t", base), file("pu", pu)])]
  out += [
    case(
      "output-option-reject",
      "-o out2 t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
    ),
  ]
  out += [case("output-option-long", "--output=oo t pu", [file("t", base), file("pu", pu)])]
  out += [case("quiet-flag", "-s t pu", [file("t", base), file("pu", pu)])]
  out += [case("quiet-long-silent", "--silent t pu", [file("t", base), file("pu", pu)])]
  out += [case("quiet-long-quiet", "--quiet t pu", [file("t", "a\n" + base), file("pu", pu)])]
  out += [case("verbose-flag", "--verbose t pu", [file("t", base), file("pu", pu)])]
  out += [case("verbose-context-diff", "--verbose t pc", [file("t", base), file("pc", pc)])]
  out += [case("verbose-normal-diff", "--verbose t pn", [file("t", base), file("pn", pn)])]
  out += [case("verbose-two-patches", "--verbose t", [file("t", base)], stdin: pu + pu)]
  out += [case("verbose-preamble", "--verbose t", [file("t", base)], stdin: "hello\nthere\n" + pu)]
  out += [case("verbose-hunk-only", "--verbose t", [file("t", base)], stdin: "@@ -1,3 +1,3 @@\n 1\n-2\n+X\n 3\n")]
  out += [
    case(
      "verbose-failure",
      "--verbose t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
    ),
  ]
  out += [case("verbose-trailing-garbage", "--verbose t", [file("t", base)], stdin: pu + "garbage\n")]
  out += [case("dry-run-success", "--dry-run t pu", [file("t", base), file("pu", pu)])]
  out += [case("dry-run-quiet", "--dry-run -s t pu", [file("t", base), file("pu", pu)])]
  out += [
    case(
      "dry-run-failure",
      "--dry-run t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
    ),
  ]
  out += [case("dry-run-create", "--dry-run", stdin: pcreate)]
  out += [case("dry-run-backup", "--dry-run -b t pu", [file("t", base), file("pu", pu)])]
  out += [case("force-flag", "--force t pu", [file("t", base), file("pu", pu)])]
  out += [case("batch-flag", "--batch t pu", [file("t", base), file("pu", pu)])]
  out += [case("forward-flag", "--forward t pu", [file("t", base), file("pu", pu)])]
  out += [case("fuzz-long", "--fuzz=3 t pu", [file("t", base), file("pu", pu)])]
  out += [case("strip-and-quiet-long", "--input pu --strip=0 --quiet t", [file("t", base), file("pu", pu)])]
  out += [case("remove-empty-long-no-effect", "--remove-empty-files t pu", [file("t", base), file("pu", pu)])]
  out += [case("double-dash-operands", "-- t pu", [file("t", base), file("pu", pu)])]
  out += [case("options-after-operands", "t pu -s", [file("t", base), file("pu", pu)])]
  out += [case("option-bundling", "-sp0 t pu", [file("t", base), file("pu", pu)])]
  out += [case("option-abbreviation", "--quie t pu", [file("t", base), file("pu", pu)])]
  out += [case("option-ambiguous-abbreviation", "--re t pu", [file("t", base), file("pu", pu)])]
  out += [case("help-flag", "--help")]
  out += [case("unknown-long-option", "--bogus")]
  out += [case("unknown-short-option", "-k t pu", [file("t", base), file("pu", pu)])]
  out += [case("missing-option-argument-short", "-z")]
  out += [case("missing-option-argument-long", "--prefix")]
  out += [case("extra-operand", "t pu extra", [file("t", base), file("pu", pu)])]
  out += [case("merge-clean-apply", "--merge t pu", [file("t", base), file("pu", pu)])]
  out += [case("ifdef-merged-output", "-D FOO t pu", [file("t", base), file("pu", pu)])]
  out += [case("ifdef-long", "--ifdef=FOO t pu", [file("t", base), file("pu", pu)])]
  out += [
    case(
      "ifdef-with-failed-hunk",
      "-D FOO t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
    ),
  ]
  out += [case("get-zero-accepted", "-g 0 t pu", [file("t", base), file("pu", pu)])]
  out += [case("get-bad-number", "-g x t pu", [file("t", base), file("pu", pu)])]
  out += [case("follow-symlinks-accepted", "--follow-symlinks t pu", [file("t", base), file("pu", pu)])]
  out += [case("posix-accepted", "--posix t pu", [file("t", base), file("pu", pu)])]
  out += [case("binary-flag-accepted", "--binary t pu", [file("t", base), file("pu", pu)])]
  out += [case("read-only-warn", "--read-only=warn t pu", [file("t", base), file("pu", pu)])]
  out += [case("read-only-bad-value", "--read-only=bogus t pu", [file("t", base), file("pu", pu)])]
  let qa = "--- \"a b\"\n+++ \"a b\"\n@@ -1 +1 @@\n-1\n+2\n"
  out += [case("quoting-style-literal", "--quoting-style=literal", [file("a b", "1\n")], stdin: qa)]
  out += [case("quoting-style-c", "--quoting-style=c", [file("a b", "1\n")], stdin: qa)]
  out += [case("quoting-style-shell-always", "--quoting-style=shell-always", [file("a b", "1\n")], stdin: qa)]
  out += [case("quoting-style-escape", "--quoting-style=escape", [file("a b", "1\n")], stdin: qa)]
  out += [
    case("quoting-style-env", "", [file("a b", "1\n")], stdin: qa, environment: [{name: "QUOTING_STYLE", value: "c"}]),
  ]
  out += [
    case("quoting-style-bad", "--quoting-style=bogus", [file("f", "1\n")], stdin: "--- f\n+++ f\n@@ -1 +1 @@\n-1\n+2\n"),
  ]
  out += [case("quoted-name-default-shell", "", [file("a b", "1\n")], stdin: qa)]
  out
}

# Prereq
pure prereq() -> List[Case] {
  var out: List[Case] = []
  out += [case("prereq-missing-default", "t p", [file("t", "version 2.0\nx\n"), file("p", prerequisite("1.0", "2.0"))])]
  out += [case("prereq-present", "t p", [file("t", "version 1.0\nx\n"), file("p", prerequisite("1.0", "1.0"))])]
  out += [
    case("prereq-missing-force", "-f t p", [file("t", "version 2.0\nx\n"), file("p", prerequisite("1.0", "2.0"))]),
  ]
  out += [
    case("prereq-missing-batch", "-t t p", [file("t", "version 2.0\nx\n"), file("p", prerequisite("1.0", "2.0"))]),
  ]
  out += [case("prereq-empty", "t p", [file("t", "version 2.0\nx\n"), file("p", prerequisite("", "2.0"))])]
  out += [
    case("prereq-multiple-words", "t p", [file("t", "version 2.0\nx\n"), file("p", prerequisite("1.0 2.0", "2.0"))]),
  ]
  out
}

# Line endings, missing final newlines, binary content
pure line_endings() -> List[Case] {
  var out: List[Case] = []
  let lf = "a\nb\nc\n"
  let crlf = "a\r\nb\r\nc\r\n"
  let nonl = "a\nb\nc"
  let p_lf = "--- t\n+++ t\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n"
  let p_crlf = "--- t\r\n+++ t\r\n@@ -1,3 +1,3 @@\r\n a\r\n-b\r\n+B\r\n c\r\n"
  let p_nl1 = "--- t\n+++ t\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n\\ No newline at end of file\n"
  let p_nl2 = "--- t\n+++ t\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n-c\n\\ No newline at end of file\n+c\n"
  let p_nl3 = "--- t\n+++ t\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n-c\n+C\n\\ No newline at end of file\n"
  for {src, content} in [{src: "lf", content: lf}, {src: "crlf", content: crlf}, {src: "nonl", content: nonl}] {
    for {pname, text} in [
      {pname: "plf", text: p_lf},
      {pname: "pcrlf", text: p_crlf},
      {pname: "pnl1", text: p_nl1},
      {pname: "pnl2", text: p_nl2},
      {pname: "pnl3", text: p_nl3},
    ] {
      out += [case(f"endings-{src}-{pname}", "t p", [file("t", content), file("p", text)])]
      out += [case(f"endings-{src}-{pname}-binary", "--binary t p", [file("t", content), file("p", text)])]
    }
  }

  out += [
    case(
      "endings-crlf-patch-two-files",
      "",
      [
        file("x", lf),
        file("y", lf),
      ],
      stdin: p_crlf.replace("t\r\n", with: "x\r\n") + p_crlf.replace("t\r\n", with: "y\r\n"),
    ),
  ]
  out += [
    case(
      "endings-mismatch-first-line-only",
      "t p",
      [
        file("t", "a\r\nb\r\nc\n"),
        file("p", "--- t\n+++ t\n@@ -1,3 +1,3 @@\n a\n-X\n+B\n c\n"),
      ],
    ),
  ]
  out += [
    case(
      "endings-lf-file-cr-in-second-line",
      "--binary t p",
      [
        file("t", "a\nb\r\nc\n"),
        file("p", "--- t\n+++ t\n@@ -1,3 +1,3 @@\n a\n-X\n+B\n c\n"),
      ],
    ),
  ]
  out += [
    case(
      "binary-nul-bytes",
      "t p",
      [
        binary("t", b"a\0b\n\xff\xfe\nc\n"),
        binary("p", b"--- t\n+++ t\n@@ -1,3 +1,3 @@\n a\0b\n-\xff\xfe\n+\xfd\n c\n"),
      ],
    ),
  ]
  out += [
    case(
      "binary-non-utf8-context-fails",
      "t p",
      [
        binary("t", b"a\xff\nb\n"),
        binary("p", b"--- t\n+++ t\n@@ -1,2 +1,2 @@\n a\xfe\n-b\n+B\n"),
      ],
    ),
  ]
  out += [case("empty-file-add", "t p", [file("t", ""), file("p", "--- t\n+++ t\n@@ -0,0 +1,2 @@\n+a\n+b\n")])]
  out += [
    case("empty-result-keeps-file", "t p", [file("t", "a\nb\n"), file("p", "--- t\n+++ t\n@@ -1,2 +0,0 @@\n-a\n-b\n")]),
  ]
  let long = ["x" for _ in range(20000)].join("")
  out += [
    case(
      "long-lines",
      "t p",
      [
        file("t", f"{long}\nsecond\n"),
        file("p", f"--- t\n+++ t\n@@ -1,2 +1,2 @@\n {long}\n-second\n+2nd\n"),
      ],
    ),
  ]
  out += [
    case(
      "blank-context-lines",
      "t p",
      [
        file("t", "a\n\nb\n"),
        file("p", "--- t\n+++ t\n@@ -1,3 +1,3 @@\n a\n \n-b\n+B\n"),
      ],
    ),
  ]
  out += [
    case(
      "empty-context-line-without-space",
      "t p",
      [
        file("t", "a\n\nb\n"),
        file("p", "--- t\n+++ t\n@@ -1,3 +1,3 @@\n a\n\n-b\n+B\n"),
      ],
    ),
  ]
  let many = [f"--- m{index}\n+++ m{index}\n@@ -1 +1 @@\n-{index}\n+N{index}\n" for index in range(1, 13)].join("")
  out += [case("many-files", "", [file(f"m{index}", f"{index}\n") for index in range(1, 13)], stdin: many)]
  out += [
    case(
      "many-hunks",
      "t p",
      [
        file("t", nums(1, 200)),
        file(
          "p",
          "--- f\n+++ f\n@@ -9,3 +9,3 @@\n 9\n-10\n+X10\n 11\n@@ -19,3 +19,3 @@\n 19\n-20\n+X20\n 21\n@@ -29,3 +29,3 @@\n 29\n-30\n+X30\n 31\n@@ -39,3 +39,3 @@\n 39\n-40\n+X40\n 41\n@@ -49,3 +49,3 @@\n 49\n-50\n+X50\n 51\n@@ -59,3 +59,3 @@\n 59\n-60\n+X60\n 61\n@@ -69,3 +69,3 @@\n 69\n-70\n+X70\n 71\n@@ -79,3 +79,3 @@\n 79\n-80\n+X80\n 81\n@@ -89,3 +89,3 @@\n 89\n-90\n+X90\n 91\n@@ -99,3 +99,3 @@\n 99\n-100\n+X100\n 101\n@@ -109,3 +109,3 @@\n 109\n-110\n+X110\n 111\n@@ -119,3 +119,3 @@\n 119\n-120\n+X120\n 121\n@@ -129,3 +129,3 @@\n 129\n-130\n+X130\n 131\n@@ -139,3 +139,3 @@\n 139\n-140\n+X140\n 141\n@@ -149,3 +149,3 @@\n 149\n-150\n+X150\n 151\n@@ -159,3 +159,3 @@\n 159\n-160\n+X160\n 161\n@@ -169,3 +169,3 @@\n 169\n-170\n+X170\n 171\n@@ -179,3 +179,3 @@\n 179\n-180\n+X180\n 181\n@@ -189,3 +189,3 @@\n 189\n-190\n+X190\n 191\n@@ -199,2 +199,2 @@\n 199\n-200\n+X200\n",
        ),
      ],
    ),
  ]
  out += [
    case(
      "trailing-whitespace-sensitive",
      "t p",
      [
        file("t", "a \nb\n"),
        file("p", "--- t\n+++ t\n@@ -1,2 +1,2 @@\n a\n-b\n+B\n"),
      ],
    ),
  ]
  out
}

# Malformed patches
pure malformed_patches() -> List[Case] {
  var out: List[Case] = []
  out += [case("malformed-hunk-header", "t p", [file("t", base), file("p", "--- f\n+++ f\n@@ -1,2 @@\n 1\n-2\n+X\n")])]
  out += [
    case("malformed-body-line", "t p", [file("t", base), file("p", "--- f\n+++ f\n@@ -1,3 +1,3 @@\n 1\n?oops\n 3\n")]),
  ]
  out += [case("malformed-eof-in-hunk", "t p", [file("t", base), file("p", "--- f\n+++ f\n@@ -1,3 +1,3 @@\n 1\n-2\n")])]
  out += [
    case(
      "malformed-count-mismatch",
      "t p",
      [
        file("t", base),
        file("p", "--- f\n+++ f\n@@ -1,5 +1,6 @@\n 1\n-2\n+TWO\n 3\n 4\n 5\n"),
      ],
    ),
  ]
  out += [
    case(
      "truncated-trailing-context",
      "t p",
      [
        file("t", nums(1, 5)),
        file("p", "--- f\n+++ f\n@@ -1,5 +1,5 @@\n 1\n-2\n+TWO\n 3\n 4\n"),
      ],
    ),
  ]
  out += [
    case(
      "extra-lines-after-counts",
      "t p",
      [
        file("t", nums(1, 5)),
        file("p", "--- f\n+++ f\n@@ -1,3 +1,3 @@\n 1\n-2\n+TWO\n 3\n 4\n 5\n"),
      ],
    ),
  ]
  out += [
    case("missing-plus-header", "t p", [file("t", nums(1, 5)), file("p", "--- f\n@@ -1,3 +1,3 @@\n 1\n-2\n+TWO\n 3\n")]),
  ]
  out += [
    case(
      "malformed-after-good-file",
      "",
      [
        file("x", "a\n"),
        file("y", "a\nb\n"),
      ],
      stdin: "--- x\n+++ x\n@@ -1 +1 @@\n-a\n+A\n--- y\n+++ y\n@@ -1,2 +1,2 @@\n a\n-b\n",
    ),
  ]
  out += [
    case(
      "context-missing-new-half",
      "t p",
      [
        file("t", base),
        file("p", "*** f\n--- f\n***************\n*** 1,2 ****\n  1\n- 2\n"),
      ],
    ),
  ]
  out
}

# Special files
pure special_files() -> List[Case] {
  var out: List[Case] = []
  let ro = "--- t\n+++ t\n@@ -1,3 +1,3 @@\n 1\n 2\n-3\n+X\n"
  out += [
    case("read-only-file-default", "t p", [file("t", "1\n2\n3\n"), file("p", ro)], chmod: [{mode: "444", path: "t"}]),
  ]
  out += [
    case(
      "read-only-file-ignore",
      "--read-only=ignore t p",
      [
        file("t", "1\n2\n3\n"),
        file("p", ro),
      ],
      chmod: [
        {
          mode: "444",
          path: "t",
        },
      ],
    ),
  ]
  out += [
    case(
      "read-only-file-fail",
      "--read-only=fail t p",
      [
        file("t", "1\n2\n3\n"),
        file("p", ro),
      ],
      chmod: [
        {
          mode: "444",
          path: "t",
        },
      ],
    ),
  ]
  out += [
    case("read-only-file-quiet", "-s t p", [file("t", "1\n2\n3\n"), file("p", ro)], chmod: [{mode: "444", path: "t"}]),
  ]
  out += [case("directory-as-target", "dd p", [file("p", ro)], dirs: ["dd"])]
  out += [
    case(
      "symlink-as-target",
      "lnk p",
      [
        file("real", "1\n2\n3\n"),
        file("p", ro),
      ],
      links: [
        {
          path: "lnk",
          target: "real",
        },
      ],
    ),
  ]
  out += [
    case(
      "symlink-as-target-follow",
      "--follow-symlinks lnk p",
      [
        file("real", "1\n2\n3\n"),
        file("p", ro),
      ],
      links: [
        {
          path: "lnk",
          target: "real",
        },
      ],
    ),
  ]
  out += [case("symlink-dangling-target", "lnk p", [file("p", ro)], links: [{path: "lnk", target: "nonexist"}])]
  out += [
    case("preserves-executable-bit", "t p", [file("t", "1\n2\n3\n"), file("p", ro)], chmod: [{mode: "755", path: "t"}]),
  ]
  out += [
    case(
      "preserves-mode-on-backup",
      "-b t p",
      [
        file("t", "1\n2\n3\n"),
        file("p", ro),
      ],
      chmod: [
        {
          mode: "700",
          path: "t",
        },
      ],
    ),
  ]
  out
}

# Timestamps
pure timestamps() -> List[Case] {
  var out: List[Case] = []
  let tzp = "--- tz\t2001-02-03 04:05:06.000000000 +0000\n+++ tz\t2005-06-07 08:09:10.123456789 +0000\n@@ -1 +1 @@\n-1\n+2\n"
  out += [
    case(
      "set-utc-time-matches",
      "-Z tz p",
      [
        file("tz", "1\n"),
        file("p", tzp),
      ],
      touch: [
        {
          seconds: "981173106",
          path: "tz",
        },
      ],
      mtimes: [
        "tz",
      ],
    ),
  ]
  out += [
    case(
      "set-time-matches",
      "-T tz p",
      [
        file("tz", "1\n"),
        file("p", tzp),
      ],
      touch: [
        {
          seconds: "981173106",
          path: "tz",
        },
      ],
      mtimes: [
        "tz",
      ],
    ),
  ]
  out += [
    case(
      "set-utc-time-mismatch",
      "-Z tz p",
      [
        file("tz", "1\n"),
        file("p", tzp),
      ],
      touch: [
        {
          seconds: "1000000000",
          path: "tz",
        },
      ],
    ),
  ]
  out += [
    case(
      "set-utc-contents-mismatch",
      "-Z tz p",
      [
        file("tz", "a\n1\n"),
        file("p", tzp),
      ],
      touch: [
        {
          seconds: "981173106",
          path: "tz",
        },
      ],
    ),
  ]
  out += [
    case(
      "set-utc-only-new-stamp",
      "-Z tz p",
      [
        file("tz", "1\n"),
        file("p", "--- tz\n+++ tz\t2005-06-07 08:09:10.000000000 +0000\n@@ -1 +1 @@\n-1\n+2\n"),
      ],
      touch: [
        {
          seconds: "1000000000",
          path: "tz",
        },
      ],
      mtimes: [
        "tz",
      ],
    ),
  ]
  out += [
    case(
      "set-utc-no-stamps",
      "-Z tz p",
      [
        file("tz", "1\n"),
        file("p", "--- tz\n+++ tz\n@@ -1 +1 @@\n-1\n+2\n"),
      ],
      touch: [
        {
          seconds: "1000000000",
          path: "tz",
        },
      ],
    ),
  ]
  out += [
    case(
      "set-utc-quiet",
      "-s -Z tz p",
      [
        file("tz", "1\n"),
        file("p", tzp),
      ],
      touch: [
        {
          seconds: "1000000000",
          path: "tz",
        },
      ],
    ),
  ]
  out += [
    case(
      "set-utc-dry-run",
      "--dry-run -Z tz p",
      [
        file("tz", "1\n"),
        file("p", tzp),
      ],
      touch: [
        {
          seconds: "981173106",
          path: "tz",
        },
      ],
      mtimes: [
        "tz",
      ],
    ),
  ]
  out += [
    case(
      "set-utc-long",
      "--set-utc tz p",
      [
        file("tz", "1\n"),
        file("p", tzp),
      ],
      touch: [
        {
          seconds: "981173106",
          path: "tz",
        },
      ],
      mtimes: [
        "tz",
      ],
    ),
  ]
  out += [
    case(
      "set-time-long",
      "--set-time tz p",
      [
        file("tz", "1\n"),
        file("p", tzp),
      ],
      touch: [
        {
          seconds: "981173106",
          path: "tz",
        },
      ],
      mtimes: [
        "tz",
      ],
    ),
  ]
  out += [
    case(
      "set-utc-created-file",
      "-Z",
      stdin: "--- tz\t1970-01-01 00:00:00.000000000 +0000\n+++ tz\t2005-06-07 08:09:10.000000000 +0000\n@@ -0,0 +1 @@\n+1\n",
      mtimes: [
        "tz",
      ],
    ),
  ]
  out
}

# Git patches
pure git_patches() -> List[Case] {
  var out: List[Case] = []
  out += [case("git-modify", "-p1", [file("a", "1\n2\n3\n")], stdin: g_mod)]
  out += [case("git-modify-no-strip", "", [file("a", "1\n2\n3\n")], stdin: g_mod)]
  out += [case("git-modify-p0-fails", "-p0", [file("a", "1\n2\n3\n")], stdin: g_mod)]
  out += [case("git-new-executable", "-p1", stdin: g_new)]
  out += [case("git-delete", "-p1", [file("a", "1\n2\n3\n")], stdin: g_del)]
  out += [case("git-rename", "-p1", [file("a", "1\n2\n3\n")], stdin: g_ren)]
  out += [case("git-rename-with-edit", "-p1", [file("a", "1\n2\n3\n")], stdin: g_renedit)]
  out += [case("git-copy", "-p1", [file("a", "1\n2\n3\n")], stdin: g_copy)]
  out += [case("git-mode-add-exec", "-p1", [file("exe", "x\n")], stdin: g_mode, chmod: [{mode: "644", path: "exe"}])]
  out += [
    case("git-mode-remove-exec", "-p1", [file("exe", "x\n")], stdin: g_modeback, chmod: [{mode: "755", path: "exe"}]),
  ]
  out += [case("git-mode-no-strip", "", [file("exe", "x\n")], stdin: g_mode)]
  out += [case("git-binary-refused", "-p1", stdin: g_bin)]
  out += [case("git-new-symlink", "-p1", stdin: g_link)]
  out += [case("git-new-empty-file", "-p1", stdin: g_empty)]
  out += [case("git-rename-into-new-directory", "-p1", [file("sub/g", "y\n")], stdin: g_across)]
  out += [case("git-rename-missing-source", "-p1", stdin: g_ren)]
  out += [case("git-two-patches", "-p1", [file("a", "1\n2\n3\n"), file("exe", "x\n")], stdin: g_mod + g_mode)]
  out += [case("git-reverse", "-R -p1", [file("a", "1\nTWO\n3\n")], stdin: g_mod)]
  out += [case("git-dry-run", "--dry-run -p1", [file("a", "1\n2\n3\n")], stdin: g_mod)]
  out += [case("git-failure-rejects-unified", "-p1", [file("a", "1\nx\n3\n")], stdin: g_mod)]
  out += [case("git-verbose", "--verbose -p1", [file("a", "1\n2\n3\n")], stdin: g_mod)]
  out += [case("git-rename-reverse", "-R -p1", [file("renamed", "1\n2\n3\n")], stdin: g_ren)]
  out += [case("git-rename-dry-run", "--dry-run -p1", [file("a", "1\n2\n3\n")], stdin: g_ren)]
  out
}

# Operand, option, and error edge cases
pure edge_cases() -> List[Case] {
  var out: List[Case] = []
  out += [case("patch-file-is-directory", "-i pd t", [file("t", base)], dirs: ["pd"])]
  out += [
    case("patch-file-unreadable", "-i pu t", [file("t", base), file("pu", pu)], chmod: [{mode: "000", path: "pu"}]),
  ]
  out += [case("output-file-in-missing-directory", "-o nodir/out t pu", [file("t", base), file("pu", pu)])]
  out += [
    case(
      "output-file-in-unwritable-directory",
      "-o ro/out t pu",
      [
        file("t", base),
        file("pu", pu),
      ],
      dirs: [
        "ro",
      ],
      chmod: [
        {
          mode: "555",
          path: "ro",
        },
      ],
    ),
  ]
  out += [
    case(
      "reject-file-in-unwritable-directory",
      "-r ro/rej t pu",
      [
        file("t", lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")),
        file("pu", pu),
      ],
      dirs: [
        "ro",
      ],
      chmod: [
        {
          mode: "555",
          path: "ro",
        },
      ],
    ),
  ]
  out += [case("fuzz-negative", "-F -1 t pu", [file("t", base), file("pu", pu)])]
  out += [case("fuzz-huge", "-F 999 t pu", [file("t", base), file("pu", pu)])]
  out += [case("strip-huge", "-p 99999999999999999999 t pu", [file("t", base), file("pu", pu)])]
  out += [case("repeated-options", "-s -s -b -b -V numbered -V simple t pu", [file("t", base), file("pu", pu)])]
  out += [case("operand-dash-is-a-file", "- pu", [file("pu", pu)])]
  out += [case("patch-ends-mid-line", "t p", [file("t", base), file("p", "--- f\n+++ f\n@@ -1 +1 @@\n-1\n+2")])]
  out += [
    case(
      "append-after-final-line-without-newline",
      "t p",
      [
        file("t", "1\n2"),
        file("p", "--- f\n+++ f\n@@ -2 +2,2 @@\n-2\n\\ No newline at end of file\n+2\n+3\n"),
      ],
    ),
  ]
  out += [
    case(
      "loose-whitespace-final-newline",
      "-l t p",
      [
        file("t", "a\nb"),
        file("p", "--- f\n+++ f\n@@ -1,2 +1,2 @@\n a\n-b\n+B\n"),
      ],
    ),
  ]
  out += [case("unreadable-target", "t pu", [file("t", base), file("pu", pu)], chmod: [{mode: "000", path: "t"}])]
  out += [case("ed-script-change-range", "t pe", [file("t", base), file("pe", "3,5c\nreplaced\n.\n")])]
  out += [
    case(
      "ed-script-delete-range-and-append-end",
      "t pe",
      [
        file("t", base),
        file("pe", "10,12d\n3a\nafter three\n.\n$a\nlast\n.\n"),
      ],
    ),
  ]
  out += [case("ed-script-insert", "t pe", [file("t", base), file("pe", "1i\nfirst\n.\n")])]
  out += [case("ed-script-bad-command", "t pe", [file("t", base), file("pe", "1,2x\n")])]
  out += [case("ed-script-dry-run", "--dry-run t pe", [file("t", base), file("pe", "1d\n")])]
  out += [case("ed-script-backup", "-b t pe", [file("t", base), file("pe", "1d\n")])]
  out += [
    case(
      "ed-script-dollar-address-ignored",
      "t pe",
      [
        file("t", base),
        file("pe", "10,12d\n3a\nafter three\n.\n$a\nlast\n.\n"),
      ],
    ),
  ]
  out += [case("ed-script-substitute-ignored", "t pe", [file("t", base), file("pe", "3a\n..\n.\ns/^\\.//\n")])]
  out += [case("ed-script-not-a-script", "t pe", [file("t", base), file("pe", "2s/b/BEE/\n")])]
  out
}

# More Git patches
pure more_git_patches() -> List[Case] {
  var out: List[Case] = []
  out += [
    case("git-rename-preserves-mode", "-p1", [file("a", "1\n2\n3\n")], stdin: g_ren, chmod: [{mode: "755", path: "a"}]),
  ]
  out += [case("git-rename-backup", "-p1 -b", [file("a", "1\n2\n3\n")], stdin: g_ren)]
  out += [case("git-copy-backup", "-p1 -b", [file("a", "1\n2\n3\n")], stdin: g_copy)]
  out += [
    case("git-copy-preserves-mode", "-p1", [file("a", "1\n2\n3\n")], stdin: g_copy, chmod: [{mode: "755", path: "a"}]),
  ]
  out += [
    case("git-reverse-mode-change", "-R -p1", [file("exe", "x\n")], stdin: g_mode, chmod: [{mode: "755", path: "exe"}]),
  ]
  out += [case("git-reverse-new-file-removes", "-R -p1", [file("newf", "hello\nworld\n")], stdin: g_new)]
  out += [case("git-reverse-delete-recreates", "-R -p1", stdin: g_del)]
  out += [case("git-new-file-default-mode", "-p1", stdin: g_new.replace("100755", with: "100644"))]
  out += [
    case(
      "git-mode-with-edit",
      "-p1",
      [
        file("a", "1\n2\n3\n"),
      ],
      stdin: "diff --git a/a b/a\nold mode 100644\nnew mode 100755\nindex 1111111..2222222\n--- a/a\n+++ b/a\n@@ -1,3 +1,3 @@\n 1\n-2\n+TWO\n 3\n",
    ),
  ]
  out += [
    case("git-rename-over-existing-file", "-p1", [file("a", "1\n2\n3\n"), file("renamed", "old\n")], stdin: g_ren),
  ]
  out += [case("git-delete-with-extra-content", "-p1", [file("a", "1\n2\n3\n4\n")], stdin: g_del)]
  out += [
    case("git-unified-without-git-header-p1", "-p1", [file("a", "1\n2\n3\n")], stdin: g_mod.split("\n", maxsplit: 2)[2]),
  ]
  out
}

# Patch text oddities
pure patch_text_oddities() -> List[Case] {
  var out: List[Case] = []
  let f5 = nums(1, 5)
  let pu3 = "--- f\n+++ f\n@@ -2,3 +2,2 @@\n 2\n-3\n 4\n"
  out += [
    case("indented-patch", "t p", [file("t", f5), file("p", "  --- f\n  +++ f\n  @@ -2,3 +2,2 @@\n   2\n  -3\n   4\n")]),
  ]
  out += [
    case(
      "indented-patch-one-space",
      "t p",
      [
        file("t", f5),
        file("p", " --- f\n +++ f\n @@ -2,3 +2,2 @@\n  2\n -3\n  4\n"),
      ],
    ),
  ]
  out += [
    case(
      "indented-then-plain-patch",
      "",
      [
        file("x", "a\n"),
        file("y", "b\n"),
      ],
      stdin: "  --- x\n  +++ x\n  @@ -1 +1 @@\n  -a\n  +A\n--- y\n+++ y\n@@ -1 +1 @@\n-b\n+B\n",
    ),
  ]
  out += [
    case("hunk-header-with-tab", "t p", [file("t", f5), file("p", "--- f\n+++ f\n@@ -2,3\t+2,2 @@\n 2\n-3\n 4\n")]),
  ]
  out += [
    case("binary-files-line-ignored", "t p", [file("t", f5), file("p", "Binary files a/x and b/x differ\n" + pu3)]),
  ]
  out += [case("diff-command-line-ignored", "t p", [file("t", f5), file("p", "diff -ruN a/f b/f\n" + pu3)])]
  out += [
    case(
      "mixed-formats-in-one-patch",
      "",
      [
        file("one", "1\n"),
        file("two", "1\n"),
      ],
      stdin: "--- one\n+++ one\n@@ -1 +1 @@\n-1\n+ONE\n*** two\n--- two\n***************\n*** 1 ****\n! 1\n--- 1 ----\n! TWO\n",
    ),
  ]
  out += [case("trailer-without-newline", "t p", [file("t", f5), file("p", pu3 + "-- \n2.9")])]
  out += [
    case(
      "trailer-line-directly-after-hunk-without-newline",
      "t p",
      [
        file("t", f5),
        file("p", pu3 + "trailing text no newline"),
      ],
    ),
  ]
  out += [case("garbage-without-newline", "t p", [file("t", f5), file("p", "garbage no newline")])]
  out += [case("garbage-without-newline-quiet", "-s t p", [file("t", f5), file("p", "garbage no newline")])]
  out += [
    case(
      "final-no-newline-marker-without-newline",
      "t p",
      [
        file("t", "1\n2\n"),
        file("p", "--- f\n+++ f\n@@ -1,2 +1,2 @@\n 1\n-2\n+X\n\\ No newline at end of file"),
      ],
    ),
  ]
  out += [
    case("carriage-return-only-line-ends", "t p", [file("t", f5), file("p", "--- f\r+++ f\r@@ -1 +1 @@\r-1\r+X\r")]),
  ]
  out += [
    case(
      "hunk-with-more-context-than-file",
      "t p",
      [
        file("t", f5),
        file("p", "--- f\n+++ f\n@@ -1,5 +1,5 @@\n 1\n 2\n-3\n+X\n 4\n 5\n 6\n 7\n"),
      ],
    ),
  ]
  out += [
    case(
      "duplicate-context-first-match-wins",
      "t p",
      [
        file("t", "a\nb\na\nb\n"),
        file("p", "--- d\n+++ d\n@@ -3,2 +3,2 @@\n a\n-b\n+B\n"),
      ],
    ),
  ]
  out += [
    case(
      "duplicate-context-nearest-wins",
      "t p",
      [
        file("t", "x\na\nb\na\nb\n"),
        file("p", "--- d\n+++ d\n@@ -1,2 +1,2 @@\n a\n-b\n+B\n"),
      ],
    ),
  ]
  out += [
    case("hunk-beyond-end-of-file", "t p", [file("t", f5), file("p", "--- f\n+++ f\n@@ -9,2 +9,2 @@\n 9\n-10\n+TEN\n")]),
  ]
  out += [
    case(
      "hunk-trailing-context-beyond-end",
      "t p",
      [
        file("t", f5),
        file("p", "--- f\n+++ f\n@@ -4,3 +4,3 @@\n 4\n-5\n+FIVE\n 6\n"),
      ],
    ),
  ]
  out += [case("empty-patch-file-named", "t p", [file("t", f5), file("p", "")])]
  out += [case("name-with-trailing-slash", "-p1", [file("f", f5)], stdin: "--- a/f/\n+++ a/f/\n@@ -1 +1 @@\n-1\n+X\n")]
  out += [case("name-non-ascii", "", [file("é", "1\n")], stdin: "--- \"é\"\n+++ \"é\"\n@@ -1 +1 @@\n-1\n+2\n")]
  out += [
    case(
      "name-with-double-quote",
      "",
      [
        file("q\"uote", "1\n"),
      ],
      stdin: "--- \"q\\\"uote\"\n+++ \"q\\\"uote\"\n@@ -1 +1 @@\n-1\n+2\n",
    ),
  ]
  out += [
    case(
      "name-with-apostrophe",
      "",
      [
        file("ap'ostrophe", "1\n"),
      ],
      stdin: "--- \"ap'ostrophe\"\n+++ \"ap'ostrophe\"\n@@ -1 +1 @@\n-1\n+2\n",
    ),
  ]
  out += [
    case(
      "name-with-dollar",
      "",
      [
        file("dollar$x", "1\n"),
      ],
      stdin: "--- \"dollar$x\"\n+++ \"dollar$x\"\n@@ -1 +1 @@\n-1\n+2\n",
    ),
  ]
  out += [
    case(
      "name-with-octal-escape",
      "",
      [
        file("aé", "1\n"),
      ],
      stdin: "--- \"a\\303\\251\"\n+++ \"a\\303\\251\"\n@@ -1 +1 @@\n-1\n+2\n",
    ),
  ]
  out
}

# CRLF patches, quiet mode, and rejects
pure crlf_patches() -> List[Case] {
  var out: List[Case] = []
  let cpc = "*** f\n--- f\n***************\n*** 1,12 ****\n  1\n  2\n  3\n  4\n! 5\n  6\n  7\n  8\n- 9\n  10\n  11\n  12\n--- 1,12 ----\n  1\n  2\n  3\n+ new three\n  4\n! FIVE\n  6\n  7\n  8\n  10\n  11\n  12\n".replace(
    "\n",
    with: "\r\n",
  )
  let bad_target = lines("1", "2", "3", "zz", "5", "6", "7", "8", "yy", "10", "11", "12")
  out += [case("reject-context-from-crlf-patch", "t p", [file("t", bad_target), file("p", cpc)])]
  out += [case("reject-context-from-crlf-patch-binary", "--binary t p", [file("t", bad_target), file("p", cpc)])]
  out += [
    case(
      "reject-context-crlf-target-and-patch",
      "--binary t p",
      [
        file("t", bad_target.replace("\n", with: "\r\n")),
        file("p", cpc),
      ],
    ),
  ]
  out += [
    case("reject-unified-from-crlf-patch", "t p", [file("t", bad_target), file("p", pu.replace("\n", with: "\r\n"))]),
  ]
  out += [case("verbose-crlf-patch", "--verbose t p", [file("t", base), file("p", pu.replace("\n", with: "\r\n"))])]
  out += [case("crlf-patch-quiet", "-s t p", [file("t", base), file("p", pu.replace("\n", with: "\r\n"))])]
  out += [case("reverse-detected-quiet", "-s t p", [file("t", edited), file("p", pu)])]
  out += [case("create-over-content-quiet", "-s", [file("n", "old\n")], stdin: pcreate)]
  out += [case("delete-missing-quiet", "-s", stdin: pdelete)]
  out
}

## Every case, in the order of the old table.
export pure all() -> List[Case] {
  [
    @formats_and_operand_forms(),
    @offsets_and_fuzz(),
    @rejects(),
    @reversed_patches(),
    @file_name_selection(),
    @create_and_delete(),
    @backups(),
    @miscellaneous_options(),
    @prereq(),
    @line_endings(),
    @malformed_patches(),
    @special_files(),
    @timestamps(),
    @git_patches(),
    @edge_cases(),
    @more_git_patches(),
    @patch_text_oddities(),
    @crlf_patches(),
  ]
}
