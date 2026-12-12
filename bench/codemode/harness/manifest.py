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
    TOOLCHAIN_REVISION,
    LUNA_AUTHOR_TIMEOUT_S,
    LUNA_OUTPUT_TOKEN_LIMIT,
    LUNA_ROUTE,
    MAX_PROGRAMS,
    MODEL,
    NATIVE_ARCH,
    PI,
    PI_ISOLATION,
    ROOT,
    SYSTEM_PROMPT,
    SX_REVISION,
    THINKING,
    TOOLCHAIN,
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


def luna_plan(tasks: list[Task]) -> dict:
    if not tasks or any(task.id not in LUNA_DEV_TASKS or task.data["split"] != "dev" for task in tasks):
        raise ValueError("the Luna development plan only accepts the registered development tasks")
    conditions = prompts.LUNA_CONDITIONS
    provider, model, reasoning = LUNA_ROUTE
    return {
        "schema": LUNA_SCHEMA,
        "purpose": "development-only",
        "split": "dev",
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
        "contexts": {
            name: {"file": condition.context, "sha256": prompts.context_digest(condition)}
            for name, condition in conditions.items()
        },
        "tasks": {task.id: task.digest() for task in tasks},
        "samples": 1,
        "jobs": 1,
        "seed": 20261211,
        "schedule": schedule(tasks, list(conditions), 1, 20261211),
    }


def log_event(out: Path, event: dict) -> None:
    with (out / "events.jsonl").open("a") as sink:
        sink.write(json.dumps({"at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), **event}) + "\n")
