# Disposable FX development fixture

This separate arm64 macOS experiment runs one FX task in a fresh RAM-only Linux
guest. It uses Buildlib for VM supervision. Registered Code Mode authors,
fixtures and grading do not use it. Keep the development judge outside the
agent. Never give the guest solutions, oracles, credentials or a home directory
from the host.

## Prepare

Use the [arm64 module toolchain](../README.md#local-development-trials)
at bcdf9b71c45a7617005ab7ddee4e40a87d749646. Set CODEMODE_TOOLCHAIN and
CODEMODE_MODULE_REVISION accordingly. Supply Buildlib's src/buildlib/xsh/vm.xsh
at 3ac11fa2742e3ce4ff78797f3d07bc79e3959ad2, the arm64 ctrs kernel Image
7.3.7, and FX 4b5ab46d83b41f42c7c35a362de2a440dce96111. Use a clean FX
checkout and its locked Zig 0.17.1 release 9572e4f3f4438a9abb2a97fb33c78e8488ad1e25.

```sh
FX_SOUND=0 zig build -Dtarget=aarch64-linux-musl -Dcpu=baseline+aes+sha2 -Doptimize=ReleaseSafe
```

From the XSH checkout with a matching native xsh, Docker and QEMU 11.1.4
installed, use a new private KIT directory. The two arm64 images in
prepare.xsh and config.xsh must already be local. Preparation copies
only the named files and checks their hashes before making boot.xsh
available. Never substitute an unchecked binary or reuse partial output.

```sh
xsh bench/codemode/guest/prepare.xsh -- "$KIT" "$VM_MODULE" "$IMAGE" "$FX"
xsht check "$KIT/boot.xsh"
```

## One task

The controller supplies a private fresh working directory containing
`payload/work/task.md` and `payload/home/probe/.fx/settings.json`. Limit
the latter to an unauthenticated omlx provider on guest loopback port
8000, with no upgrades, session titles, cache warming or cloud routes.
Run `xsh "$KIT/boot.xsh" -- "$SOCKET"` from that directory. Use absolute
paths. Buildlib starts QEMU with exit-with-parent, watches for the terminal
marker for at most 240 seconds, and stops and reaps the guest. The host
must also close the author stream and cancel any ongoing generation when
the guest stops or the controller is interrupted.

There is no guest NIC, mounted host path or block disk. FX runs as UID
1001. BusyBox nc serves its local HTTP endpoint. The only inference
transport is virtio serial port 1, connected by QEMU to a private Unix
socket created by the controller. Each frame begins with the decimal
request byte count, a space and a base64 snapshot of solution.xsh,
followed by LF and exactly that many request bytes. A dash means no
file and an exclamation point means an invalid or empty file. Reject requests above
1 MiB. Treat snapshots above 16 KiB as invalid. The controller replies
with one SSE data line per LF, ending with `data: [DONE]`. The guest
adds HTTP framing and SSE blank lines.

All guest bytes are untrusted. Require a fixed, text-only inference client
that verifies the model and permitted tool schemas and rebuilds the request
from the conversation with a fixed budget. Never pass through headers,
URLs, files, credentials or guest-selected options. A scripted check
must complete before allowing live inference. Grade only a bounded artifact
after shutdown. A zero FX exit and the VM-LINKED marker establish delivery,
not behavioral correctness. The console frame ends with one line consisting
of ARTIFACT, a space and base64 text followed by a VM-LINKED line. Keep
all captures private.

## Paired module edits

For an interface change the controller may supply `payload/pair`
containing one module stem without a newline. Use a lowercase ASCII
letter followed by at most 63 lowercase letters, digits or underscores.
The name `solution` is reserved. Provide the original
`payload/work/NAME.xsh` and `payload/work/NAME_test.xsh`.

For a change across two packages the selector can instead name exactly
two distinct files, each one directory deep under `payload/work/`.
Use the same stem rules for the directory and module names. Separate
the paths by one LF with no trailing newline.

```text
system/image.xsh
installer/rootfs_size.xsh
```

The host reads only those two regular files through the payload root.
It copies them and their relative directory structure into fresh staging
without siblings. Each file must contain 1 to 32,768 bytes. The guest
receives the ordered paths in a read-only `/pair` file.

In this mode every snapshot and the final ARTIFACT carry two separately
base64-encoded fields separated by one space, in selector order. No paths
come back. A dash or exclamation point applies to the whole snapshot.
The guest reads both files as the unprivileged account and refuses
symbolic links or partial pairs. Check the field count, bounds, UTF-8
and absence of NULs in the controller. Grade both files together with
independent original tests and callers. Preserve the ordinary single-file
protocol and limit for every task without a selector.

### Read-only imports

A paired task can also supply up to 12 XSH modules under
`payload/modules/`. Copy only named files from a pinned revision
into a fresh private directory before boot. Keep that directory
unchanged until the archive is built. The guest has no mount of it.

Each file uses a module stem as above and a `.xsh` suffix. Subdirectories,
links, test files, the editable module and `solution.xsh` are refused.
Each import must contain 1 to 32,768 bytes. The guest sets
`XSH_MODULE_PATH=/modules:/work` so the checker can also resolve the
other editable package. The unprivileged account can read
those copies. Only the original pair can be returned. Grade it with
fresh copies of the pinned modules outside the guest.
