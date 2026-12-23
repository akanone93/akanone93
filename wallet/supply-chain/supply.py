# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""What the checks of the supply chain share: the lists and the lock files."""

import re
import tomllib
from dataclasses import dataclass
from pathlib import Path

HERE = Path(__file__).resolve().parent
WALLET = HERE.parent
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
SKIPPED = {"target", ".store", "node_modules"}
NAME = re.compile(r"[A-Za-z][A-Za-z0-9_-]{0,63}")
VERSION = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+[0-9A-Za-z.+-]{0,64}")
SHA256 = re.compile(r"[0-9a-f]{64}")


class Refused(Exception):
    """A list or file that cannot be read safely; nothing may go on with it."""


@dataclass(frozen=True, order=True)
class Package:
    """One package from crates.io as a lock file pins it: name, version, hash."""

    name: str
    version: str
    checksum: str


def load(path):
    """Reads a TOML file, or refuses with the reason."""
    try:
        return tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
        raise Refused(f"{path}: cannot be read: {error}") from error


def find(root, file_name):
    """All files of this name below the folder, without build output and store."""
    found = root.rglob(file_name)
    return sorted(p for p in found if not SKIPPED & set(p.relative_to(root).parts))


def lock_problems(root, lock):
    """What a lock file holds that is not a crates.io package pinned by a hash."""
    where = lock.relative_to(root)
    problems = []
    for entry in load(lock).get("package", []):
        source = entry.get("source")
        label = f"{where}: `{entry['name']}` {entry['version']}"
        if source is None:
            continue
        if source != CRATES_IO:
            problems.append(f"{label} comes from {source}; only crates.io is allowed")
        elif not SHA256.fullmatch(entry.get("checksum", "")):
            problems.append(f"{label} is not pinned by a hash")
        elif not NAME.fullmatch(entry["name"]) or not VERSION.fullmatch(entry["version"]):
            problems.append(f"{label} has a name or version of an unknown form")
    return problems


def locked_packages(root):
    """Every crates.io package of every lock file; refuses a file with a problem."""
    packages = set()
    for lock in find(root, "Cargo.lock"):
        problems = lock_problems(root, lock)
        if problems:
            raise Refused("; ".join(problems))
        for entry in load(lock).get("package", []):
            if entry.get("source"):
                packages.add(Package(entry["name"], entry["version"], entry["checksum"]))
    return sorted(packages)
