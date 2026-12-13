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
        "xsh": "065f3d000dca799fe9e8044667e24e80dd9ba2300802c6200b15353877d3a17e",
        "xsht": "f1ae3a2d031c2a6dc3331e11f9e0214379007b77a31ce758136649e182926400",
    },
    "aarch64": {
        "xsh": "5b430cafd22174263663ae83c906b415de8f0af4564de77696aa61e0d7fd674d",
        "xsht": "f7c294b45a80d0fdf0fe53dc013599a1a915261c591c9b5a73a40297cb71eb32",
    },
}
LANE_BASE = "ded677340"
TOOLCHAIN_REVISION = "468300e4eeb566c6d20983449b180cd80e13882a"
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
