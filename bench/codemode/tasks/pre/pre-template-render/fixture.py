import json
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, tree_effects, write

PLACEHOLDER = re.compile(r"\{\{[ \t]*([A-Za-z_][A-Za-z0-9_]*)[ \t]*\}\}")

TREES = {
    "public": {
        "vars": {
            "env": "staging", "host": "10.0.0.7", "port": 8080, "workers": 4, "name": "svc",
            "prefix": "/opt/app", "site": "Café Müller", "extra": "unused",
        },
        "templates": {
            "app.conf.tmpl": ("# generated for {{env}}\nlisten = {{host}}:{{ port }}\nworkers = {{workers}}\n"
                              "name = {{name}}{{ name }}\n", 0o644),
            "bin/start.sh.tmpl": ("#!/bin/sh\nexec {{prefix}}/bin/app --port {{port}}\n", 0o755),
            "motd.tmpl": ("Welcome to {{site}}!\nsee {{\t host\t}}", 0o644),
        },
        "others": {"README.txt": "not a template {{env}}\n", "motd.tmpl.bak": "{{env}}\n"},
        "existing": {},
    },
    "literal": {
        "vars": {"a": "x$1\\1&$&", "b": "{{c}}", "c": "", "n": -5, "zero": 0, "text": "line1\nline2"},
        "templates": {
            "a.tmpl": ("{{a}}|{{ b }}|{{{c}}}|{{d e}}|{{1x}}|{{ }}|{{}}|{ {a} }|{{a}|{{n}}{{zero}}\n", 0o644),
            "crlf.tmpl": ("one {{a}}\r\ntwo {{text}}\r\n", 0o644),
            "empty.tmpl": ("", 0o600),
            "no-newline.tmpl": ("{{b}}{{b}}", 0o644),
        },
        "others": {},
        "existing": {},
    },
    "missing": {
        "vars": {"env": "prod", "blank": "", "port": 5432},
        "templates": {
            "a-ok.tmpl": ("env={{env}} blank={{blank}}\n", 0o644),
            "b.tmpl": ("zone={{zone}} {{ env }}\n", 0o644),
            "b/inner.tmpl": ("host={{db_host}}\nport={{port}}\nagain={{ db_host }} {{user}}\n{{db_host}}\n", 0o644),
            "c.tmpl": ("token={{token}}\n", 0o644),
            "z.tmpl": ("{{env}}\n", 0o644),
            "Zed.tmpl": ("owner={{owner}}\n", 0o644),
        },
        "others": {},
        "existing": {"a-ok": "old content\n"},
    },
    "tree": {
        "vars": {"who": "ops", "n": 3, "path": "/srv/été"},
        "templates": {
            ".hidden.tmpl": ("secret for {{who}}\n", 0o600),
            "conf.tmpl/site.conf.tmpl": ("root {{path}};\nworkers {{n}};\n", 0o644),
            "deep/er/x.y.tmpl": ("{{who}}-{{who}}\n", 0o644),
            "plain.tmpl": ("no placeholders here\n", 0o644),
        },
        "others": {"skip.txt": "{{who}}\n", "deep/notes.tmpl~": "{{who}}\n"},
        "links": {"alias.tmpl": ".hidden.tmpl"},
        "existing": {"old.txt": "keep me\n", ".hidden": "stale\n", "deep/er/x.y": "{{who}}-{{who}}\n"},
    },
}


def render(text: str, values: dict) -> tuple[str, list[str]]:
    missing: list[str] = []

    def replace(match: re.Match) -> str:
        name = match.group(1)
        if name not in values:
            if name not in missing:
                missing.append(name)
            return ""
        return str(values[name])

    return PLACEHOLDER.sub(replace, text), missing


def plan(variant: str) -> tuple[dict[str, tuple[str, int]], list[str]]:
    """The expected output files (relative to out) and the expected stderr lines."""
    tree = TREES[variant]
    outputs: dict[str, tuple[str, int]] = {}
    lines: list[str] = []
    for name in sorted(tree["templates"], key=lambda n: n.encode()):
        text, mode = tree["templates"][name]
        rendered, missing = render(text, tree["vars"])
        lines += [f"{name}: missing {var}" for var in missing]
        outputs[name[: -len(".tmpl")]] = (rendered, mode)
    return outputs, lines


def setup(variant: str, work: Path) -> Setup:
    tree = TREES[variant]
    write(work, "vars.json", json.dumps(tree["vars"], indent=2, ensure_ascii=False) + "\n")
    for name, (text, mode) in tree["templates"].items():
        write(work, f"templates/{name}", text.encode(), mode=mode)
    for name, text in tree["others"].items():
        write(work, f"templates/{name}", text)
    for name, target in tree.get("links", {}).items():
        symlink(work, f"templates/{name}", target)
    for name, text in tree["existing"].items():
        write(work, f"out/{name}", text)
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    outputs, lines = plan(variant)
    effects = tree_effects(outcome.before, outcome.after)
    if lines:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if any(effects[k] for k in ("created", "deleted", "modified")):
            return Verdict.wrong(f"a failed run changed files: {effects}")
        found = [line.strip() for line in outcome.stderr.splitlines() if line.strip()]
        if found != lines:
            return Verdict.wrong(f"standard error lists {found}, expected {lines}")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    if outcome.stdout.strip() != f"rendered {len(outputs)}":
        return Verdict.wrong(f"printed {outcome.stdout.strip()[:40]!r}, expected 'rendered {len(outputs)}'")
    wanted_new: set[str] = set()
    wanted_modified: set[str] = set()
    for name, (text, mode) in outputs.items():
        rel = f"out/{name}"
        got = outcome.after.get(rel)
        if got is None or got["kind"] != "file":
            return Verdict.wrong(f"{rel} is missing")
        if (work / rel).read_bytes() != text.encode():
            return Verdict.wrong(f"{rel} does not hold the rendered text")
        if got["mode"] != mode:
            return Verdict.wrong(f"{rel} has mode {got['mode']:o}, expected {mode:o}")
        before = outcome.before.get(rel)
        if before is None:
            wanted_new.add(rel)
            parent = Path(rel).parent
            while str(parent) not in ("out", "."):
                wanted_new.add(str(parent))
                parent = parent.parent
            if "out" not in outcome.before:
                wanted_new.add("out")
        elif before["sha256"] != got["sha256"]:
            wanted_modified.add(rel)
    wanted_new -= set(outcome.before)
    if set(effects["created"]) != wanted_new:
        return Verdict.wrong(f"created {effects['created']}, expected {sorted(wanted_new)}")
    if effects["deleted"] or set(effects["modified"]) != wanted_modified:
        return Verdict.wrong(f"changed {effects['modified']} and deleted {effects['deleted']}")
    return Verdict.ok(rendered=len(outputs))
