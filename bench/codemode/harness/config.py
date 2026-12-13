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
PREREGISTRATIONS = {"pre": BENCH / "preregistration.json", "pre2": BENCH / "preregistration-2.json"}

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
        "xsh": "b7247ece324c2388b885c6cd60e28a14df654c8df8d3d5dd728488acb76e5b90",
        "xsht": "51e12e5dd6612a2f601945e1a0d4e0037bd577d04ef222d2b44227264b509ea0",
    },
    "aarch64": {
        "xsh": "bc87d03c814ea607599d33714c89b3f8f289e89612c3f1558acefae79ce41616",
        "xsht": "3f7f0f8a91a6da4d5dae044a73f1da52bf53ca3bd89c8debc0ef529955b1bb78",
    },
}
LANE_BASE = "ded677340"
TOOLCHAIN_REVISION = "659195fe0332645e541c2680f5abb0613ea14dfb"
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
