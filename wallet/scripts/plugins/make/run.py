# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Writes wallet/plugins from the descriptions, or with --compare tells where they differ."""

import argparse
import importlib
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent), str(HERE / 'desc')]


def generate(root):
    import book
    book.shared()
    for name in ('access', 'security', 'starter', 'home', 'words'):
        importlib.import_module(name)
    import emit
    emit.emit(root)


def files(root):
    return {p.relative_to(root).as_posix(): p.read_bytes() for p in root.rglob('*')
            if p.is_file() and p.relative_to(root).parts[0] != 'platform'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root', type=Path)
    parser.add_argument('--compare', action='store_true')
    args = parser.parse_args()
    if not args.compare:
        for name in files(args.root):
            (args.root / name).unlink()
        generate(args.root)
        return 0
    with tempfile.TemporaryDirectory() as tmp:
        generate(Path(tmp))
        made, kept = files(Path(tmp)), files(args.root)
    wrong = sorted(n for n in made.keys() | kept.keys() if made.get(n) != kept.get(n))
    for name in wrong:
        print(f'[made] {name}: differs from what its description writes')
    print(f'{len(wrong)} files differ')
    return 1 if wrong else 0


if __name__ == '__main__':
    sys.exit(main())
