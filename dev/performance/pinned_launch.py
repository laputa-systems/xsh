"""Measure a warm pinned launcher, which checks the runtime's length and SHA-256 before exec, beside direct execution."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
LAUNCHER = ROOT / 'dev/performance/pinned_launch/launch.sh'
SCRIPT = 'print "ok"\n'
EXPECTED = b'ok\n'


def measured(command: list[str], env: dict[str, str], counter: Path) -> dict:
    started = time.monotonic()
    child = subprocess.Popen(['perf', 'stat', '-x,', '-e', 'instructions:u', '-o', str(counter), '--', *command],
                             env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    stdout, stderr = child.communicate(timeout=120)
    wall = time.monotonic() - started
    rows = [line.split(',') for line in counter.read_text().splitlines() if 'instructions:u' in line]
    counter.unlink()
    return {'status': child.returncode, 'stdout': stdout, 'stderr': stderr, 'wall': wall,
            'instructions': int(rows[0][0])}


def check(result: dict, label: str) -> dict:
    if result['status'] or result['stdout'] != EXPECTED or result['stderr']:
        raise ValueError(f'{label}: exit {result["status"]}, stdout {result["stdout"]!r}, stderr {result["stderr"]!r}')
    return {'wall': result['wall'], 'instructions': result['instructions']}


def entries(directory: Path) -> dict[str, tuple[int, int, int]]:
    return {entry.name: (entry.stat().st_size, entry.inode(), entry.stat().st_mtime_ns) for entry in os.scandir(directory)}


def chain(command: list[str], env: dict[str, str], trace: Path) -> list[str]:
    """Untimed: the programs the launch executes, in order."""
    subprocess.run(['strace', '-f', '-qq', '-e', 'trace=execve', '-o', str(trace), *command], env=env,
                   check=True, capture_output=True, timeout=120)
    return [match[1] for match in re.finditer(r'execve\("([^"]+)".*\) = 0$', trace.read_text(), re.M)]


def run(xsh: Path, repeats: int) -> dict:
    scratch = ROOT / '.work/tmp'
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch, prefix='pinned-launch-') as temp:
        root = Path(temp)
        data = xsh.read_bytes()
        digest = hashlib.sha256(data).hexdigest()
        runtime = root / 'runtime'
        runtime.mkdir(mode=0o700)
        product = runtime / digest
        shutil.copyfile(xsh, product)
        product.chmod(0o700)
        lock = root / 'runtime.lock'
        lock.write_text(f'{len(data)} {digest}\n')
        script = root / 'ok.xsh'
        script.write_text(SCRIPT)
        cache = root / 'prepared'
        cache.mkdir(mode=0o700)
        env = {**os.environ, 'XSH_PREPARED_CACHE': str(cache)}
        direct = [str(product), str(script)]
        pinned = [str(LAUNCHER), str(lock), str(product), str(script)]
        check(measured(direct, env, root / 'perf.csv'), 'priming run')
        primed = entries(cache)
        damaged = root / 'damaged.lock'
        damaged.write_text(f'{len(data)} {"0" * 64}\n')
        refused = subprocess.run([str(LAUNCHER), str(damaged), str(product), str(script)], env=env,
                                 capture_output=True, timeout=120)
        if refused.returncode != 1 or refused.stdout or b'corrupt pinned runtime' not in refused.stderr:
            raise ValueError(f'a wrong digest was not refused: {refused}')
        samples: dict[str, list[dict]] = {'direct': [], 'pinned': []}
        for index in range(repeats):
            order = (('direct', direct), ('pinned', pinned)) if index % 2 == 0 else (('pinned', pinned), ('direct', direct))
            for label, command in order:
                samples[label].append(check(measured(command, env, root / 'perf.csv'), label))
        if entries(cache) != primed:
            raise ValueError('the prepared cache changed during timing; samples were not all hits')
        executed = chain(pinned, env, root / 'execve.strace')
    median = {label: statistics.median(sample['instructions'] for sample in rows) for label, rows in samples.items()}
    return {'xsh': str(xsh), 'bytes': len(data), 'sha256': digest, 'shell': os.path.realpath('/bin/sh'),
            'cache_entries': sorted(primed), 'chain': executed, 'samples': samples, 'median_instructions': median,
            'verification_instructions': median['pinned'] - median['direct'],
            'verification_ratio': median['pinned'] / median['direct'],
            'median_wall': {label: statistics.median(sample['wall'] for sample in rows) for label, rows in samples.items()}}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--xsh', type=Path, default=ROOT / 'target/x86_64-unknown-linux-musl/verification/xsh',
                        help='XSH executable to pin and run')
    parser.add_argument('--repeats', type=int, default=5, help='interleaved direct and pinned pairs (default 5)')
    parser.add_argument('--json', type=Path, help='write the samples and summary here')
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error('--repeats must be positive')
    result = run(args.xsh.resolve(), args.repeats)
    for label in ('direct', 'pinned'):
        print(f"{label:<7} {result['median_instructions'][label]:>15,.0f} instructions:u  "
              f"{result['median_wall'][label] * 1000:>8.1f} ms median wall")
    print(f"verification {result['verification_instructions']:,.0f} instructions:u "
          f"({result['verification_ratio']:.2f}x direct) for {result['bytes']:,} bytes; chain {' -> '.join(result['chain'])}")
    if args.json:
        args.json.write_text(json.dumps(result, indent=1, sort_keys=True, default=lambda value: value.decode()) + '\n')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
