import hashlib
import json
import platform
import random
import subprocess
import time
from pathlib import Path

import prompts
from config import (
    CONTAINER_CPUS,
    CONTAINER_MEMORY,
    CONTAINER_PIDS,
    HARNESS,
    LANE_BASE,
    LUNA_AUTHOR_TIMEOUT_S,
    LUNA_OUTPUT_TOKEN_LIMIT,
    LUNA_ROUTE,
    MAX_PROGRAMS,
    MODEL,
    NATIVE_ARCH,
    PI,
    PI_ISOLATION,
    PREREGISTRATIONS,
    ROOT,
    SYSTEM_PROMPT,
    SX_REVISION,
    THINKING,
    TOOLCHAIN,
    TOOLCHAIN_REVISION,
    TOOLCHAIN_SHA256,
    TS_BASE_IMAGE,
    TS_TREE_SHA256,
    TS_IMAGE_TAG,
    XSH_IMAGE,
)
from tasks import Task

SCHEMA = "codemode-manifest/1"
LUNA_SCHEMA = "codemode-luna-plan/1"
LUNA_DEV_TASKS = (
    "dev-audit-errors", "dev-config-set", "dev-config-sync", "dev-file-inventory", "dev-restock", "dev-run-jobs",
)
PREREGISTERED_SPLITS = tuple(PREREGISTRATIONS)
LUNA_SPLITS = ("dev", *PREREGISTERED_SPLITS, "explore")
EXPLORE_SPLITS = ("dev", "held")
EXPLORE_SEED = 20261213
LUNA_HARNESS = (
    "bindings.py", "boundary.py", "codemode.py", "config.py", "evaluate.py", "fixtures.py", "manifest.py", "model.py",
    "prompts.py", "report.py", "service.mjs", "tasks.py", "trial.py",
)


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify_toolchain() -> dict[str, str]:
    expected = TOOLCHAIN_SHA256[NATIVE_ARCH]
    found = {name: sha256(TOOLCHAIN / name) for name in expected}
    if found != expected:
        raise RuntimeError(f"the frozen {NATIVE_ARCH} toolchain changed: {found} != {expected}")
    return found


def image_id(reference: str) -> str:
    completed = subprocess.run(
        ["docker", "image", "inspect", reference, "--format", "{{.Id}}"], capture_output=True, text=True, check=False,
    )
    if completed.returncode != 0:
        raise RuntimeError(f"image {reference} is not loaded: {completed.stderr.strip()}")
    return completed.stdout.strip()


def image_layers(reference: str) -> list[str]:
    completed = subprocess.run(
        ["docker", "image", "inspect", reference, "--format", "{{json .RootFS.Layers}}"],
        capture_output=True, text=True, check=False,
    )
    if completed.returncode != 0:
        raise RuntimeError(f"image {reference} is not loaded: {completed.stderr.strip()}")
    return json.loads(completed.stdout)


def ts_tree_digest() -> str:
    completed = subprocess.run(
        ["docker", "run", "--rm", "--network", "none", TS_IMAGE_TAG, "sh", "-c",
         "cd /opt/ts && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum"],
        capture_output=True, text=True, check=False, timeout=300,
    )
    if completed.returncode != 0:
        raise RuntimeError(f"could not digest /opt/ts in {TS_IMAGE_TAG}: {completed.stderr.strip()}")
    return completed.stdout.split()[0]


def verify_images() -> dict[str, str]:
    base = image_layers(TS_BASE_IMAGE)
    if image_layers(TS_IMAGE_TAG)[:len(base)] != base:
        raise RuntimeError(f"{TS_IMAGE_TAG} is not built on {TS_BASE_IMAGE}; rebuild bench/codemode/ts")
    tree = ts_tree_digest()
    expected = TS_TREE_SHA256[NATIVE_ARCH]
    if tree != expected:
        raise RuntimeError(f"{TS_IMAGE_TAG} holds /opt/ts {tree}, not the pinned {NATIVE_ARCH} {expected}; rebuild bench/codemode/ts")
    return {
        "xsh": XSH_IMAGE, "xsh_id": image_id(XSH_IMAGE), "ts_tag": TS_IMAGE_TAG, "ts_id": image_id(TS_IMAGE_TAG),
        "ts_tree": tree, "ts_base": TS_BASE_IMAGE,
    }


def pi_version() -> str:
    return subprocess.run([str(PI), "--version"], capture_output=True, text=True, check=False).stdout.strip()


def harness_revision() -> dict[str, str]:
    head = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
    dirty = subprocess.run(
        ["git", "-C", str(ROOT), "status", "--porcelain", "--", "bench/codemode"], capture_output=True, text=True,
    ).stdout.strip()
    return {"head": head, "bench_dirty": bool(dirty), "lane_base": LANE_BASE, "toolchain_revision": TOOLCHAIN_REVISION,
            "sx_revision": SX_REVISION}


def schedule(tasks: list[Task], conditions: list[str], samples: int, seed: int) -> list[dict]:
    cells = [
        {"cell": f"{t.id}/{c}/{s}", "task": t.id, "condition": c, "sample": s}
        for t in tasks for c in conditions for s in range(samples)
    ]
    random.Random(seed).shuffle(cells)
    for order, cell in enumerate(cells):
        cell["order"] = order
    return cells


def create(
    out: Path, phase: str, tasks: list[Task], conditions: list[str], samples: int, seed: int, jobs: int, split: str,
) -> dict:
    path = out / "manifest.json"
    if path.exists():
        raise FileExistsError(f"{path} exists; resume it with --resume or pick a new --out")
    out.mkdir(parents=True, exist_ok=True)
    contexts = {}
    for name in conditions:
        condition = prompts.CONDITIONS[name]
        text = prompts.context_text(condition)
        contexts[name] = None if text is None else {
            "file": condition.context, "sha256": hashlib.sha256(text.encode()).hexdigest(), "bytes": len(text.encode()),
        }
    manifest = {
        "schema": SCHEMA,
        "phase": phase,
        "split": split,
        "created": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "model": MODEL,
        "thinking_requested": THINKING,
        "pi_version": pi_version(),
        "toolchain": verify_toolchain(),
        "images": verify_images(),
        "harness": harness_revision(),
        "host": {"platform": platform.platform(), "python": platform.python_version()},
        "extraction_rule": prompts.EXTRACTION_RULE,
        "contexts": contexts,
        "tasks": {t.id: t.digest() for t in tasks},
        "samples": samples,
        "seed": seed,
        "jobs": jobs,
        "schedule": schedule(tasks, conditions, samples, seed),
    }
    path.write_text(json.dumps(manifest, indent=2))
    return manifest


def load(out: Path) -> dict:
    manifest = json.loads((out / "manifest.json").read_text())
    if manifest.get("schema") != SCHEMA:
        raise ValueError(f"{out / 'manifest.json'} is not a {SCHEMA} manifest")
    return manifest


def preregistration(split: str) -> dict:
    return json.loads(PREREGISTRATIONS[split].read_text())


def registered_xsh(split: str) -> str:
    frozen = preregistration(split)["aids"]["xsh"]["file"].removeprefix("contexts/")
    for name, condition in prompts.CONDITIONS.items():
        if condition.arm == "xsh" and condition.context == frozen:
            return name
    raise ValueError(f"the {split} preregistration freezes {frozen}, which no XSH condition reads")


def alternating_schedule(tasks: list[Task], conditions: list[str], samples: int) -> list[dict]:
    xsh, ts = conditions
    cells = []
    for sample in range(samples):
        for index, task in enumerate(sorted(tasks, key=lambda t: t.id)):
            order = (xsh, ts) if (index + sample) % 2 == 0 else (ts, xsh)
            cells += [
                {"cell": f"{task.id}/{c}/{sample}", "task": task.id, "condition": c, "sample": sample} for c in order
            ]
    for order, cell in enumerate(cells):
        cell["order"] = order
    return cells


def preregistered_design(tasks: list[Task], contexts: dict, split: str) -> dict:
    registration = preregistration(split)
    wanted = registration["tasks"]
    tracks = [task.data["track"] for task in tasks]
    if any(task.data["split"] != wanted["split"] for task in tasks):
        raise ValueError(f"the preregistered plan only accepts tasks from the {wanted['split']} split")
    if (tracks.count("native"), tracks.count("shared")) != (wanted["native"], wanted["shared_capability"]):
        raise ValueError(
            f"the preregistration needs {wanted['native']} native and {wanted['shared_capability']} shared tasks, "
            f"found {tracks.count('native')} and {tracks.count('shared')}"
        )
    aids = registration["aids"]
    found = {contexts[name]["file"]: contexts[name]["sha256"] for name in contexts}
    for aid in (aids["xsh"], aids["ts"]):
        name = aid["file"].removeprefix("contexts/")
        if found.get(name) != aid["sha256"]:
            raise ValueError(f"{name} differs from the digest the preregistration froze")
    samples = registration["design"]["samples_per_arm"]
    return {
        "purpose": "preregistered",
        "preregistration": sha256(PREREGISTRATIONS[split]),
        "samples": samples,
        "schedule": alternating_schedule(tasks, list(contexts), samples),
    }


def luna_plan(
    tasks: list[Task], split: str = "dev", *, samples: int = 1, jobs: int = 1, xsh: str = "xsh-luna",
) -> dict:
    if split in PREREGISTERED_SPLITS:
        registered = registered_xsh(split)
        if xsh not in ("xsh-luna", registered):
            raise ValueError(f"the {split} preregistration freezes {registered}")
        xsh = registered
    elif xsh != "xsh-luna" and split != "explore":
        raise ValueError("only an exploratory plan may use another XSH guide")
    conditions = prompts.luna_conditions(xsh)
    contexts = {
        name: {"file": condition.context, "sha256": prompts.context_digest(condition)}
        for name, condition in conditions.items()
    }
    if not tasks:
        raise ValueError("a Luna plan needs at least one task")
    if split == "dev":
        if any(task.id not in LUNA_DEV_TASKS or task.data["split"] != "dev" for task in tasks):
            raise ValueError("the Luna development plan only accepts the registered development tasks")
        design = {
            "purpose": "development-only", "samples": 1, "seed": 20261211,
            "schedule": schedule(tasks, list(conditions), 1, 20261211),
        }
    elif split in PREREGISTERED_SPLITS:
        design = preregistered_design(tasks, contexts, split)
    elif split == "explore":
        if any(task.data["split"] not in EXPLORE_SPLITS for task in tasks):
            raise ValueError(f"an exploratory plan only takes tasks from {', '.join(EXPLORE_SPLITS)}")
        design = {
            "purpose": "exploratory", "samples": samples, "seed": EXPLORE_SEED,
            "schedule": schedule(tasks, list(conditions), samples, EXPLORE_SEED),
        }
    else:
        raise ValueError(f"no Luna plan for the {split} split")
    provider, model, reasoning = LUNA_ROUTE
    return {
        "schema": LUNA_SCHEMA,
        "split": split,
        "requested": {"provider": provider, "model": model, "reasoning": reasoning},
        "required_evidence": "provider-response",
        "system": SYSTEM_PROMPT,
        "isolation": list(PI_ISOLATION),
        "budget": {
            "programs": MAX_PROGRAMS, "cpus": CONTAINER_CPUS, "memory": CONTAINER_MEMORY, "pids": CONTAINER_PIDS,
            "output_tokens_per_call": LUNA_OUTPUT_TOKEN_LIMIT, "author_seconds_per_call": LUNA_AUTHOR_TIMEOUT_S,
        },
        "extraction_rule": prompts.EXTRACTION_RULE,
        "arch": NATIVE_ARCH,
        "toolchain_expected": TOOLCHAIN_SHA256[NATIVE_ARCH],
        "images_expected": {"xsh": XSH_IMAGE, "ts_tree": TS_TREE_SHA256[NATIVE_ARCH], "ts_base": TS_BASE_IMAGE},
        "harness": {name: sha256(HARNESS / name) for name in LUNA_HARNESS},
        "contexts": contexts,
        "tasks": {task.id: task.digest() for task in tasks},
        "jobs": jobs,
        **design,
    }


def log_event(out: Path, event: dict) -> None:
    with (out / "events.jsonl").open("a") as sink:
        sink.write(json.dumps({"at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), **event}) + "\n")
