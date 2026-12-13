import os
import platform
from pathlib import Path

HARNESS = Path(__file__).resolve().parent
BENCH = HARNESS.parent
ROOT = BENCH.parent.parent
RUNS = Path(os.environ.get("CODEMODE_RUNS", ROOT / ".work" / "codemode-runs"))
TOOLCHAIN = Path(os.environ.get("CODEMODE_TOOLCHAIN", RUNS / "toolchain"))
TASKS = BENCH / "tasks"
CONTEXTS = BENCH / "contexts"
PREREGISTRATIONS = {"pre": BENCH / "preregistration.json", "pre2": BENCH / "preregistration-2.json",
                    "pre3": BENCH / "preregistration-3.json"}

XSH_IMAGE = "oci.17166969.xyz/xsh/test@sha256:fed05abfa97c947798fd88621278a2ecd9c7334a840ac638a2c7719b461bb0c6"
TS_BASE_IMAGE = "node@sha256:6bd9ab43c0ec0190ca7b2d193906cb8b7edf6e7f4afa43ddeccd6452710bffb5"
TS_IMAGE_TAG = "xsh-codemode-ts:local"
# An image ID carries build timestamps, so the TypeScript image is pinned by its base image and the
# SHA-256 of `/opt/ts` (see manifest.ts_tree_digest), which a rebuild from the lockfile reproduces.
# Both pins are per architecture: TypeScript 7 ships a native package per platform
# (`typescript-linux-x64` versus `typescript-linux-arm64`), so the trees differ by exactly that package.
try:
    NATIVE_ARCH = {"x86_64": "x86_64", "aarch64": "aarch64", "arm64": "aarch64"}[platform.machine()]
except KeyError:
    raise RuntimeError(f"the codemode boundary has no pins for {platform.machine()}")
TS_TREE_SHA256 = {
    "x86_64": "102ca75a7ecd2f4726209f5557c3dba10b76b312bc1378564d25238150f7ae47",
    "aarch64": "527522bb08cbe468e5c00c41777f9acd5cc4b15c9ddfe1aec1f517a02ac37827",
}
TOOLCHAIN_SHA256 = {
    "x86_64": {
        "xsh": "1113823161f21e7e675928e69e26bba8ad89f0a40b784e76419f9abc91622cbf",
        "xsht": "b8a3f8ce679e93498d47321bb3e9501ca5d9cc4c438b0bafa9b38aa840dad101",
    },
    "aarch64": {
        "xsh": "59faa549236922cd47d875f4b254599e0444e0240bf61c7b83383ccffc19d56b",
        "xsht": "1da8c7884bc6e4253e58a1963de6ac41c511f3859bbfc8389c0c3c01e58d22f3",
    },
}
LANE_BASE = "ded677340"
TOOLCHAIN_REVISION = "c1d3318a1b8fe5b3e1fee2d4e42b6359186b379f"
SX_REVISION = "9e9e4e5bf3fcb834748eafedd227e22f5c95b527"

MASKED_INTERPRETERS = ("/usr/bin/python3.14", "/usr/bin/perl", "/usr/bin/perl5.44.0")
SERVICE_PORT = 8080
CONTAINER_CPUS = "4"
CONTAINER_MEMORY = "2g"
CONTAINER_PIDS = "512"

PI = Path.home() / ".local" / "bin" / "pi"
MODEL = "opencode-go/hy4-flash-free"
THINKING = "medium"
LUNA_ROUTE = ("openai", "gpt-6-luna", "medium")
SYSTEM_PROMPT = "You write one program that solves the task you are given. Reply with the program only."
PI_ISOLATION = (
    "--no-session", "--no-tools", "--no-extensions", "--no-mcp", "--no-skills", "--no-context-files",
    "--no-prompt-templates", "--offline",
)
LUNA_OUTPUT_TOKEN_LIMIT = 8192
LUNA_AUTHOR_TIMEOUT_S = 180
MAX_PROGRAMS = 3
FEEDBACK_LINES = 60
FEEDBACK_CHARS = 6000
