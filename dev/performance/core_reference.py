"""Standard-library implementations of the core text workload oracles."""

import sys


def main(family: str, path: str) -> None:
    with open(path, 'rb') as source:
        if family == 'wc':
            count = sum(chunk.count(b'\n') for chunk in iter(lambda: source.read(256 * 1024), b''))
            print(count, path)
        elif family == 'sort':
            sys.stdout.buffer.writelines(sorted(source, key=lambda line: int(line.split(b'\t', 2)[1])))
        elif family == 'awk':
            groups = {}
            count = total = 0
            for line in source:
                _, value, key = line.split()
                total += int(value)
                groups[key] = groups.get(key, 0) + 1
                count += 1
            print(count, total, groups[b'0'], groups[b'12'])
        else:
            raise ValueError(f'unsupported family: {family}')


if __name__ == '__main__':
    main(*sys.argv[1:])
