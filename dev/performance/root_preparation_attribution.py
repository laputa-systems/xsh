"""Reproduce dynamic recipe preparation attribution using the instrumented xsht."""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
import os
from pathlib import Path
import subprocess


SHARED = (
    "alsa-lib", "alsa-utils-minimal", "iptables", "less", "libcap", "libnl3",
    "libudev-zero", "mandoc", "tmux", "tzdata", "wpa_supplicant",
)
PLAN_SHA256 = "18d64ffef25edbc8019bb5e2dff013d788fe33422aa39e43470d98964aeb732b"


def attribution(raw):
    """MS intervals can nest. MU intervals within a given pass are disjoint."""
    roots = {}
    phases = defaultdict(Counter)
    units = defaultdict(lambda: defaultdict(Counter))
    first = defaultdict(set)
    order = defaultdict(list)
    size_by_image = defaultdict(lambda: defaultdict(Counter))
    entries = 0
    for row in raw.splitlines():
        kind, *fields = row.split("\t")
        if kind == "MROOT":
            index, path = fields
            roots[index] = path
        elif kind == "MBODIES" and roots:
            entries += int(fields[0])
        elif kind == "MS":
            index, phase, size, allocations, cpu_ns = fields
            assert index in roots
            phases[phase].update(samples=1, alloc_bytes=int(size), allocations=int(allocations), thread_cpu_ns=int(cpu_ns))
        elif kind == "MU":
            index, phase, path, offset, size, allocations, cpu_ns = fields
            owner = (path, int(offset))
            total = dict(samples=1, alloc_bytes=int(size), allocations=int(allocations), thread_cpu_ns=int(cpu_ns))
            units[phase]["all"].update(total)
            units[phase]["repeat" if owner in first[phase] else "first"].update(total)
            units[phase]["root" if roots[index] == path else "import"].update(total)
            first[phase].add(owner)
            order[phase].append((index, owner))
            if path != roots[index]:
                size_by_image[index][path].update(total)
    assert len(set(roots.values())) == len(roots)
    assert order["lower"] == order["encode"]
    # The lowering span and stored definition span identify the same function
    # from different anchors. Check their one-to-one correspondence in each image.
    linked = set()
    for (image, lower), (verified_image, verified) in zip(order["lower"], order["verify"], strict=True):
        assert image == verified_image and lower[0] == verified[0]
        linked.add((lower, verified))
    assert len(linked) == len(first["lower"]) == len(first["verify"])
    # Images embed a different reachable subset, even when their source imports match.
    selections = defaultdict(lambda: defaultdict(list))
    for image, owner in order["lower"]:
        if roots[image] != owner[0]:
            selections[image][owner[0]].append(owner)
    seen_bundles, seen_modules = set(), set()
    equal_bundles, equal_modules = Counter(), Counter()
    for image, modules in selections.items():
        selection = tuple((path, tuple(owners)) for path, owners in modules.items())
        repeat_bundle = selection in seen_bundles
        seen_bundles.add(selection)
        for module in selection:
            costs = size_by_image[image][module[0]]
            if repeat_bundle:
                equal_bundles.update(costs)
            if module in seen_modules:
                equal_modules.update(costs)
            seen_modules.add(module)
    return dict(roots=len(roots), entry_bodies=entries, phases=phases, units=units,
                same_import_selection=equal_bundles, same_module_selection=equal_modules)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("xsht", type=Path)
    parser.add_argument("laputa", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    laputa, output, xsht = (value.resolve() for value in (args.laputa, args.output, args.xsht))
    core = Path(__file__).resolve().parents[2] / "core"
    output.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, XSH_MODULE_PATH=os.pathsep.join(map(str, (laputa, core))), XSH_PM_OFFLINE="1")

    held_out = output / "shared-recipes.xsh"
    recipes = ",\n".join("    p" + json.dumps(str(laputa / "packages" / name / "PKGBUILD.xsh")) for name in SHARED)
    held_out.write_text(
        "type Package = module { export let name: Str }\n"
        f"for recipe_file in [\n{recipes}\n] {{\n"
        "  let pkg = module.load(recipe_file)?.require(Package)?\n  print $pkg.name\n}\n"
    )
    plan = output / "plan.json"
    workloads = {
        "catalog": ["bench/catalog.xsh"],
        "world": ["pm.xsh", "--", "repo", "plan", "--repo", ".", "--all", "--target", "x86_64-linux-musl", "--output", str(plan)],
        "shared": [str(held_out)],
    }
    for workload, argv in workloads.items():
        stats = output / f"{workload}.json"
        trace = output / f"{workload}.tsv"
        with trace.open("wb") as stderr:
            result = subprocess.run([xsht, "runtime-stats", "--json", stats, *argv], cwd=laputa, env=env,
                                    stdout=subprocess.PIPE, stderr=stderr, check=True, timeout=120)
        assert json.loads(stats.read_text())["status"] == 0
        if workload == "catalog":
            assert result.stdout == b"validated 92 packages including baselayout\n"
        elif workload == "world":
            assert hashlib.sha256(plan.read_bytes()).hexdigest() == PLAN_SHA256
        else:
            assert result.stdout.decode().splitlines() == list(SHARED)
        summary = attribution(trace.read_text())
        assert summary["roots"] == (11 if workload == "shared" else 105)
        (output / f"{workload}-summary.json").write_text(json.dumps(summary, indent=2) + "\n")
        repeat = [summary["units"][phase]["repeat"] for phase in ("lower", "encode", "verify")]
        print(workload, "roots", summary["roots"], "entry bodies", summary["entry_bodies"],
              "repeated units", repeat[0]["samples"], "repeated bytes", sum(row["alloc_bytes"] for row in repeat))


if __name__ == "__main__":
    main()
