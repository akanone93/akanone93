#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Refuses every library that is not on the approved list (SCR-100, SCR-113).

cargo-deny looks at licences, weaknesses and sources. It cannot express that a
direct dependency needs a row in approved.toml, that a folder has a shorter
list, or that the name of an indirect one was never seen before. This does.
"""

import argparse
import sys
from pathlib import Path, PurePosixPath

from supply import HERE, WALLET, Refused, find, load, lock_problems

TABLES = {"dependencies": False, "build-dependencies": False, "dev-dependencies": True}


def dependency_tables(manifest):
    """Yields (table, only for tests, name in the file, entry) of a manifest."""
    places = [("", manifest)]
    places += [(f"target.{k}.", v) for k, v in manifest.get("target", {}).items()]
    for prefix, place in places:
        for table, for_tests in TABLES.items():
            for key, entry in place.get(table, {}).items():
                yield prefix + table, for_tests, key, entry


def inherited(root, path, key):
    """The entry of the workspace that a crate takes over with `workspace = true`."""
    for folder in path.parent.parents:
        above = folder / "Cargo.toml"
        if above.is_file():
            entry = load(above).get("workspace", {}).get("dependencies", {}).get(key)
            if entry is not None:
                return entry
        if folder == root:
            break
    raise Refused(f"{path.relative_to(root)}: `{key}` is not in the workspace")


def is_inside(folder, places):
    """Whether the folder is one of the places or lies below one."""
    parts = PurePosixPath(folder).parts
    return any(parts[: len(p)] == p for p in (PurePosixPath(x).parts for x in places))


def resolved_versions(root, path, package):
    """The versions of a package in the lock file that belongs to a manifest."""
    for folder in path.parents:
        lock = folder / "Cargo.lock"
        if lock.is_file():
            entries = load(lock).get("package", [])
            own = load(path).get("package", {}).get("name")
            asked = {d for e in entries if e["name"] == own for d in e.get("dependencies", [])}
            found = [e["version"] for e in entries if e["name"] == package]
            exact = [v for v in found if f"{package} {v}" in asked]
            return exact or found
        if folder == root:
            break
    return []


def place_problem(rule, name, folder, for_tests, short_list):
    """Why this library may not be used in this folder, or None."""
    if rule["at"] == "tool":
        return "is a program for generating code, never a dependency"
    if for_tests:
        return None
    if rule["at"] == "test":
        return "is only for tests; it belongs under [dev-dependencies]"
    if "only_in" in rule and not is_inside(folder, rule["only_in"]):
        return f"may only be used in {', '.join(rule['only_in'])}"
    if is_inside(folder, rule.get("not_in", [])):
        return "may not be used in this folder (wallet/supply-chain/README.md §3)"
    if short_list is not None and name not in short_list:
        return "is not on the shorter list of this folder (ADR W-0013 §5)"
    return None


def entry_problems(rule, entry):
    """What is wrong with the way a manifest names an approved library."""
    if not isinstance(entry, dict) or entry.get("default-features") is not False:
        yield "needs `default-features = false` and only the functions that are used"
    features = entry.get("features", []) if isinstance(entry, dict) else []
    for feature in sorted(set(features) & set(rule.get("no_features", []))):
        yield f"must not switch on `{feature}`"


def version_problems(rule, versions):
    """Which resolved versions the approved list does not cover."""
    if not versions:
        yield "is not in a Cargo.lock; its version is not pinned"
    for version in versions:
        covered = any(f"{version}.".startswith(f"{v}.") for v in rule["versions"])
        if not covered or version in rule.get("not_versions", []):
            yield f"{version} is not an approved version ({', '.join(rule['versions'])})"


def library_problems(root, path, approved, found):
    """All reasons against one dependency of one manifest."""
    for_tests, key, entry = found
    if isinstance(entry, dict) and entry.get("workspace") is True:
        base = inherited(root, path, key)
        base = dict(base) if isinstance(base, dict) else {"version": base}
        base["features"] = base.get("features", []) + entry.get("features", [])
        entry = base
    detail = entry if isinstance(entry, dict) else {}
    name = detail.get("package", key)
    if "git" in detail or "registry" in detail or "registry-index" in detail:
        return [f"`{name}` does not come from crates.io"]
    if "path" in detail:
        target = (path.parent / detail["path"]).resolve()
        inside = target.is_relative_to(root.resolve())
        return [] if inside else [f"`{name}` lies outside of wallet/"]
    if name in approved["replaced"]:
        return [f"`{name}` did not pass the safety check: {approved['replaced'][name]}"]
    rule = approved["libraries"].get(name)
    if rule is None:
        return [f"`{name}` is not on the approved list (ADR W-0013)"]
    folder = path.parent.relative_to(root).as_posix()
    folders = approved["folders"].items()
    short = next((r["only"] for f, r in folders if is_inside(folder, [f])), None)
    reasons = [place_problem(rule, name, folder, for_tests, short)]
    reasons += entry_problems(rule, entry)
    reasons += version_problems(rule, resolved_versions(root, path, name))
    return [f"`{name}` {reason}" for reason in reasons if reason]


def manifest_problems(root, path, approved):
    """All reasons against the dependencies of one Cargo.toml."""
    manifest, where = load(path), path.relative_to(root)
    problems = []
    for table, for_tests, key, entry in dependency_tables(manifest):
        for reason in library_problems(root, path, approved, (for_tests, key, entry)):
            problems.append(f"{where} [{table}]: {reason}")
    for section in ("patch", "replace"):
        if manifest.get(section):
            problems.append(f"{where}: [{section}] exchanges a library unseen; not allowed")
    return problems


def setting_problems(root):
    """Settings of cargo below the folder that would exchange libraries unseen."""
    problems = []
    for name in ("config.toml", "config"):
        for path in find(root, name):
            if path.parent.name != ".cargo" or not path.is_file():
                continue
            for key in sorted({"source", "paths", "patch", "registries"} & set(load(path))):
                problems.append(f"{path.relative_to(root)}: `{key}` is not allowed")
    return problems


def unknown_names(root, lock, known):
    """The packages of a lock file whose name nobody has looked at yet."""
    names = {e["name"] for e in load(lock).get("package", []) if e.get("source")}
    where = lock.relative_to(root)
    return [
        f"{where}: `{name}` was never used here before; look at it at crates.io, then "
        f"run `make wallet-supply-learn` and read what it adds to known.toml"
        for name in sorted(names - known)
    ]


def check(root, lists):
    """All problems of the folder, as sentences; empty when everything is approved."""
    approved = load(lists / "approved.toml")
    known = set(load(lists / "known.toml")["crates"])
    problems = setting_problems(root)
    for path in find(root, "Cargo.toml"):
        problems += manifest_problems(root, path, approved)
    for lock in find(root, "Cargo.lock"):
        problems += lock_problems(root, lock) + unknown_names(root, lock, known)
    return problems


def main():
    """Prints every problem and fails when there is one."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=WALLET, help="folder to check")
    root = parser.parse_args().root.resolve()
    try:
        problems = check(root, HERE)
    except Refused as error:
        problems = [str(error)]
    for problem in problems:
        print(f"✗ {problem}", file=sys.stderr)
    if problems:
        return 1
    print(f"✓ {len(find(root, 'Cargo.toml'))} manifests use approved libraries only")
    return 0


if __name__ == "__main__":
    sys.exit(main())
