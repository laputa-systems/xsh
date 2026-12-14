import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

START = "<!-- toc:start -->"
END = "<!-- toc:end -->"
FENCE = "```"

PUBLIC = """# Project Atlas

Atlas keeps your notes in sync.

<!-- toc:start -->
- [Old entry](#old-entry)
<!-- toc:end -->

## Overview

Some text.

## Install
### Linux
### macOS
## Usage

```sh
## not a heading
atlas sync
```

### Options
#### Rarely used
## Install
"""

FENCES = """## Before the markers
<!-- toc:start -->
## Inside the markers
<!-- toc:end -->
## Commands

```python
## Hidden one
### Hidden two
```
### After the block
 ## indented
##Tight
## 
#### Level four
# Level one
```
## Hidden by an unclosed block
"""

SLUGS = """# Slugs
<!-- toc:start -->
<!-- toc:end -->
## Q&A: What's new?
## FAQ
### faq
## Faq
## Notes
### Notes
## Rock & Roll
## Version 2.0 (beta)
## ???
## ???
## 2 + 2 = 4
## Use the `run` command  
### a - b
### a -  b
## Notes
"""

ORDER = """# Wrong order
<!-- toc:end -->
## Heading
<!-- toc:start -->
"""

EMPTY = """# Nothing to list

<!-- toc:start -->
- [Stale](#stale)
  - [Stale too](#stale-too)
<!-- toc:end -->

# Title only
#### Too deep
```
## Fenced
```
Closing words.
"""

DOCS = {"public": PUBLIC, "fences": FENCES, "slugs": SLUGS, "order": ORDER, "empty": EMPTY}


def slug_of(text: str) -> str:
    return re.sub(r"[^a-z0-9 -]", "", text.lower()).replace(" ", "-")


def contents(text: str) -> list[str] | None:
    lines = text.split("\n")[:-1]
    starts = [i for i, line in enumerate(lines) if line == START]
    ends = [i for i, line in enumerate(lines) if line == END]
    if len(starts) != 1 or len(ends) != 1 or starts[0] > ends[0]:
        return None
    seen: dict[str, int] = {}
    entries = []
    fenced = False
    for index, line in enumerate(lines):
        if starts[0] < index < ends[0]:
            continue
        if line.startswith(FENCE):
            fenced = not fenced
            continue
        if fenced:
            continue
        if line.startswith("### "):
            level, body = 3, line[4:]
        elif line.startswith("## "):
            level, body = 2, line[3:]
        else:
            continue
        body = body.strip()
        slug = slug_of(body)
        if not body or not slug:
            continue
        count = seen.get(slug, 0)
        seen[slug] = count + 1
        unique = slug if count == 0 else f"{slug}-{count}"
        entries.append(("  " if level == 3 else "") + f"- [{body}](#{unique})")
    return entries


def expected(variant: str) -> tuple[int, str, str]:
    text = DOCS[variant]
    entries = contents(text)
    if entries is None:
        return 2, text, ""
    lines = text.split("\n")[:-1]
    first, last = lines.index(START), lines.index(END)
    new = lines[: first + 1] + entries + lines[last:]
    return 0, "\n".join(new) + "\n", f"entries={len(entries)}"


def witness(work: Path) -> Path:
    return work.parent / "doc.md.witness"


def setup(variant: str, work: Path) -> Setup:
    write(work, "doc.md", DOCS[variant])
    witness(work).hardlink_to(work / "doc.md")
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, text, line = expected(variant)
    if set(outcome.after) != set(outcome.before):
        extra = sorted(set(outcome.after) ^ set(outcome.before))
        return Verdict.wrong(f"files appeared or vanished in /work: {extra}")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if (work / "doc.md").read_text() != text:
        return Verdict.wrong("doc.md differs from the expected text")
    before, after = outcome.before["doc.md"], outcome.after["doc.md"]
    if status == 2:
        if not outcome.stderr.strip():
            return Verdict.wrong("a marker error printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("a marker error printed to standard output")
        if (before["inode"], before["mtime_ns"]) != (after["inode"], after["mtime_ns"]):
            return Verdict.wrong("doc.md was rewritten after a marker error")
        return Verdict.ok()
    if outcome.stdout.strip() != line:
        return Verdict.wrong(f"printed {outcome.stdout.strip()[:40]!r}, expected {line!r}")
    if witness(work).read_text() != DOCS[variant]:
        return Verdict.wrong("doc.md was rewritten in place instead of renamed over")
    return Verdict.ok()
