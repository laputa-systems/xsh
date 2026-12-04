"""Check and sample the backend adapter without CLI startup or data generation in the timers."""
import argparse
from contextlib import nullcontext
import gzip
import hashlib
import json
from pathlib import Path
from subprocess import CompletedProcess
import sys
from tempfile import TemporaryDirectory

from dev.performance import core_bench
from dev.performance.compression import corpus

modes = ('archive', 'archive-buffered', 'raw-fresh', 'raw-reused')
levels = {'gzip': (1, 6, 9), 'zstd': (1, 3, 6, 9)}
repetitions = {'tiny-recipe': 41, 'mixed-logs': 7, 'mesa-tar-prefix': 4,
               'source-package': 7, 'mesa-packed': 5}


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def capture(arguments: tuple[Path | str, ...], cwd: Path, timeout: int, *,
            cpu: int | None = None) -> CompletedProcess[bytes]:
    command = core_bench.Command(Path(arguments[0]).name, b'', tuple(map(str, arguments)))
    with core_bench.pin_cpu(cpu):
        _, process = core_bench.execute('', command, cwd, timeout)
    return process


def invoke(probe: Path, codec: str, op: str, mode: str, level: int,
           src: Path, plain: Path, dest: Path, count: int, *, cpu: int) -> dict[str, object]:
    process = capture((probe, codec, op, mode, str(level), src, plain, dest, str(count)),
                      dest.parent, 180, cpu=cpu)
    if process.returncode or process.stderr:
        raise ValueError(f'{codec} {op} {mode} at level {level} failed: {process.stderr[:200]!r}')
    row = json.loads(process.stdout)
    if len(row['warm_ns']) != count - 1 or row['input_bytes'] != src.stat().st_size:
        raise ValueError('the archive example did not report the requested input and iterations')
    return row


def validate_encoded(codec: str, packed: Path, plaintext: bytes, reference: Path) -> None:
    if codec == 'gzip':
        if gzip.decompress(packed.read_bytes()) != plaintext:
            raise ValueError('Python gzip decoded different plaintext')
    else:
        with TemporaryDirectory(dir=packed.parent) as verification:
            output = Path(verification) / 'plain'
            process = capture((reference, 'decompress', packed, output), output.parent, 30)
            if process.returncode or output.read_bytes() != plaintext:
                raise ValueError(f'ruzstd did not verify the frame: {process.stderr[:200]!r}')
    header = packed.read_bytes()
    if codec == 'zstd' and (header[:4] != bytes.fromhex('28b52ffd') or not header[4] & 4):
        raise ValueError('the zstd output requires a frame with a checksum')
    if codec == 'gzip' and header[:3] != bytes.fromhex('1f8b08'):
        raise ValueError('the gzip output requires a gzip member')


def reject_incomplete_or_corrupt(probe: Path, codec: str, level: int,
                                 plain: Path, packed: Path, directory: Path, *, cpu: int) -> None:
    good = packed.read_bytes()
    cut = good[:-1]
    damaged = bytearray(good)
    # Gzip carries CRC32 followed by ISIZE. Zstd's final four bytes are
    # its configured content checksum.
    damaged[-8 if codec == 'gzip' else -4] ^= 1
    source = directory / 'invalid'
    dest = directory / 'rejected'
    for malformed in (cut, damaged):
        source.write_bytes(malformed)
        for mode in modes:
            if codec == 'gzip' and mode == 'raw-reused':
                continue
            process = capture((probe, codec, 'decode', mode, str(level), source, plain, dest, '1'),
                              directory, 30, cpu=cpu)
            if process.returncode == 0 or dest.exists():
                raise ValueError(f'{codec} {mode} failed to reject a malformed trailer')


def readiness(path: Path) -> int:
    process = capture(('perf-gate-ready', '-1'), path.parent, 30)
    path.write_bytes(process.stdout + process.stderr)
    return process.returncode


def run(args: argparse.Namespace) -> None:
    host_affinity = sorted(core_bench.available_cpus(args.cpu))
    args.out.mkdir()
    window = nullcontext() if args.smoke else core_bench.window(args.lock)
    with TemporaryDirectory(dir=args.out) as temporary, window:
        preflight = None if args.smoke else readiness(args.out / 'ready-before')
        print(json.dumps(dict(probe=str(args.probe.resolve()),
                              probe_sha256=digest(args.probe.read_bytes()),
                              independent_decoder=str(args.ruzstd.resolve()),
                              independent_decoder_sha256=digest(args.ruzstd.read_bytes()),
                              preflight=preflight, cpu=args.cpu, host_affinity=host_affinity)), flush=True)
        temporary = Path(temporary)
        directory = temporary / 'inputs'
        manifest = corpus.materialize(directory, args.xsh, args.laputa)
        if args.smoke:
            manifest = {name: row for name, row in manifest.items() if name in ('tiny-recipe', 'mesa-packed')}
        print(json.dumps(dict(corpus=manifest)), flush=True)
        dest = temporary / 'result'
        for name, fact in manifest.items():
            plain = directory / name
            plaintext = plain.read_bytes()
            for codec, values in levels.items():
                for level in values:
                    packed = temporary / 'packed'
                    invoke(args.probe, codec, 'encode', 'archive', level, plain, plain, packed, 1, cpu=args.cpu)
                    validate_encoded(codec, packed, plaintext, args.ruzstd)
                    packed_data = packed.read_bytes()
                    if name == 'tiny-recipe' and level == values[0]:
                        reject_incomplete_or_corrupt(args.probe, codec, level, plain, packed, temporary, cpu=args.cpu)
                    for pass_number in range(1 if args.smoke else 3):
                        for direction, source in [('encode', plain), ('decode', packed)]:
                            sequence = modes if pass_number % 2 == 0 else modes[::-1]
                            for mode in sequence:
                                if codec == 'gzip' and direction == 'decode' and mode == 'raw-reused':
                                    continue
                                count = 3 if args.smoke else repetitions[name]
                                row = invoke(args.probe, codec, direction, mode, level, source, plain, dest, count, cpu=args.cpu)
                                if direction == 'encode':
                                    validate_encoded(codec, dest, plaintext, args.ruzstd)
                                elif dest.read_bytes() != plaintext:
                                    raise ValueError(f'{codec} {mode} decoded different plaintext')
                                print(json.dumps(dict(row, name=name, held_out=fact['held_out'], iterations=count,
                                                      artifact_sha256=digest(dest.read_bytes()),
                                                      input_sha256=fact['sha256'] if direction == 'encode' else digest(packed_data),
                                                      codec=codec, direction=direction, level=level,
                                                      mode=mode, pass_number=pass_number)), flush=True)
        print(json.dumps(dict(postflight=None if args.smoke else readiness(args.out / 'ready-after'))), flush=True)


def main() -> int:
    def absolute_path(value: str) -> Path:
        return Path(value).resolve()

    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog=f'{core_bench.INTERRUPT_HELP} See crates/xsh-archive/examples/README.md for build and invocation.',
    )
    parser.add_argument('--xsh', type=absolute_path, required=True, help='XSH Git checkout')
    parser.add_argument('--laputa', type=absolute_path, required=True, help='Laputa Git checkout')
    parser.add_argument('--probe', type=absolute_path, required=True, help='archive_codec_probe executable')
    parser.add_argument('--ruzstd', type=absolute_path, required=True, help='independent ruzstd-cli executable')
    parser.add_argument('--cpu', type=int, required=True, help='physical CPU for the archive probe')
    parser.add_argument('--out', type=absolute_path, required=True, help='new directory for readiness logs')
    parser.add_argument('--lock', type=absolute_path, help='common performance window lock')
    parser.add_argument('--smoke', action='store_true', help='run functional controls on two fixtures')
    if len(sys.argv) == 1:
        parser.print_help()
        return 0
    args = parser.parse_args()
    if not args.smoke and args.lock is None:
        parser.error('--lock is required for measurement')
    run(args)
    return 0


if __name__ == '__main__':
    raise SystemExit(core_bench.cli(main))
