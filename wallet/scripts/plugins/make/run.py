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


PLUGINS = (('access', 'Access'), ('security', 'Security'), ('starter', 'Starter'), ('home', 'Home'),
           ('cards', 'Cards'), ('loans', 'Loans'), ('save', 'Savings'), ('insights', 'Insights'), ('inbox', 'Inbox'),
           ('onboarding', 'Join'), ('agent-tools', 'Agent tools'), ('send', 'Send'), ('pay', 'Pay'),
           ('business-tools', 'Business'), ('market', 'Market'),
           ('accounts', 'Accounts'), ('merchant-tools', 'Shop tools'))
ORDER = ('access', 'security', 'starter', 'home', 'words', 'cards', 'loans', 'save', 'insights', 'inbox',
         'onboarding', 'agent_tools', 'send', 'pay', 'business_tools', 'market', 'accounts', 'merchant_tools')


def generate(root):
    import book
    book.shared()
    for name in ORDER:
        if (HERE / 'desc' / (name + '.py')).exists():
            importlib.import_module(name)
    import emit
    from pages import pages
    emit.emit(root, [(k, n) for k, n in PLUGINS if k in pages])


def files(root):
    return {p.relative_to(root).as_posix(): p.read_bytes() for p in root.rglob('*')
            if p.is_file() and p.relative_to(root).parts[0] != 'platform'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root', type=Path)
    parser.add_argument('--compare', action='store_true')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        generate(Path(tmp))
        made, kept = files(Path(tmp)), files(args.root)
    if not args.compare:
        # Nothing is touched before every description has been carried out.
        for name in kept.keys() - made.keys():
            (args.root / name).unlink()
        for name, content in made.items():
            (args.root / name).parent.mkdir(parents=True, exist_ok=True)
            (args.root / name).write_bytes(content)
        return 0
    wrong = sorted(n for n in made.keys() | kept.keys() if made.get(n) != kept.get(n))
    for name in wrong:
        print(f'[made] {name}: differs from what its description writes')
    print(f'{len(wrong)} files differ')
    return 1 if wrong else 0


if __name__ == '__main__':
    sys.exit(main())
