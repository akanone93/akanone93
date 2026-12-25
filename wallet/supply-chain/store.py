#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Fills the own store of libraries that builds without internet use (SCR-105).

The store is a "local registry" of cargo: the files as crates.io published them
and one line of its index for each. A version enters only if its hash is the one
in Cargo.lock, it is at least 14 days old, it was not withdrawn, and a publisher
known for this library released it (SCR-113). A refused version never enters, so
no build from the store can contain it.
"""

import argparse
import hashlib
import json
import os
import re
import sys
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request
from datetime import UTC, datetime, timedelta
from pathlib import Path

from supply import HERE, NAME, WALLET, Refused, find, load, locked_packages

MINIMUM_AGE = timedelta(days=14)
INDEX = "https://index.crates.io/"
FILES = "https://static.crates.io/crates/"
INTERFACE = "https://crates.io/api/v1/crates/"
HOSTS = {"index.crates.io", "static.crates.io", "crates.io"}
LARGEST_FILE = 64 * 1024 * 1024
# The rules of crates.io ask programs to wait one second between two questions.
PAUSE = 1.0
WEAKNESS = re.compile(r"RUSTSEC-\d{4}-\d{4}|CVE-\d{4}-\d{4,}|GHSA(-[0-9a-z]{4}){3}")


class CratesIo:
    """Reads crates.io; every other address and every redirect away is refused."""

    def __init__(self):
        self._last = 0.0

    def _get(self, address):
        request = urllib.request.Request(address, headers={"User-Agent": "supply-check"})
        try:
            with urllib.request.urlopen(request, timeout=60) as answer:
                place = urllib.parse.urlsplit(answer.url)
                if place.scheme != "https" or place.hostname not in HOSTS:
                    raise Refused(f"{address} leads away from crates.io")
                body = answer.read(LARGEST_FILE + 1)
        except (urllib.error.URLError, TimeoutError) as error:
            raise Refused(f"{address}: no answer: {error}") from error
        if len(body) > LARGEST_FILE:
            raise Refused(f"{address}: larger than allowed")
        return body

    def _ask(self, path):
        time.sleep(max(0.0, self._last + PAUSE - time.monotonic()))
        self._last = time.monotonic()
        return json.loads(self._get(INTERFACE + path))

    def index_lines(self, name):
        """The lines of the index for a library, one for each version."""
        return self._get(INDEX + index_path(name)).decode().splitlines()

    def release(self, name, version):
        """What crates.io says about one version."""
        return self._ask(f"{name}/{version}")["version"]

    def library(self, name):
        """What crates.io says about a library and all its versions."""
        return self._ask(name)

    def file(self, name, version):
        """The published file of one version."""
        return self._get(f"{FILES}{name}/{name}-{version}.crate")


def index_path(name):
    """Where the index of crates.io keeps a library."""
    low = name.lower()
    if len(low) <= 2:
        return f"{len(low)}/{low}"
    if len(low) == 3:
        return f"3/{low[0]}/{low}"
    return f"{low[:2]}/{low[2:4]}/{low}"


def publisher(release):
    """Who released a version: a person, or the release job of a repository.

    crates.io did not record this in its first years; that is a value of its own.
    """
    job = release.get("trustpub_data") or {}
    if job.get("repository"):
        return f"job:{job['repository']}"
    person = release.get("published_by") or {}
    return f"user:{person['login']}" if person.get("login") else "not recorded"


def early_entry(package, exceptions):
    """Whether an exception lets this version in; refuses an incomplete one."""
    for entry in exceptions:
        if (entry.get("name"), entry.get("version")) != (package.name, package.version):
            continue
        readers = {str(r).strip().casefold() for r in entry.get("readers", [])} - {""}
        if len(readers) < 2:
            raise Refused("its exception needs two different readers")
        if not str(entry.get("reason", "")).strip():
            raise Refused("its exception has no reason")
        if not WEAKNESS.fullmatch(str(entry.get("closes", ""))):
            raise Refused("its exception names no published weakness that it closes")
        return True
    return False


def index_line(package, lines):
    """The one line of the index for this version, with the hash of the lock file."""
    found = [e for e in map(json.loads, lines) if e["vers"] == package.version]
    if len(found) != 1:
        raise Refused("is not in the index of crates.io")
    entry = found[0]
    if entry["cksum"] != package.checksum:
        raise Refused("has another hash at crates.io than in Cargo.lock")
    if entry["yanked"]:
        raise Refused("was withdrawn by its publisher")
    return entry


def line_of(version):
    """The part of a version within which cargo counts versions as exchangeable."""
    parts = version.split(".")
    return parts[:1] if parts[0] != "0" else parts[:2]


def older(package, lines, now):
    """How to get the newest exchangeable version that is old enough, as a sentence."""
    fitting = []
    for entry in map(json.loads, lines):
        plain = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)", entry["vers"].split("+")[0])
        if not plain or entry["yanked"] or not entry.get("pubtime"):
            continue
        aged = now - datetime.fromisoformat(entry["pubtime"]) >= MINIMUM_AGE
        if aged and line_of(entry["vers"]) == line_of(package.version):
            fitting.append((tuple(map(int, plain.groups())), entry["vers"]))
    if not fitting:
        return "no older version fits"
    return f"until then: cargo update -p {package.name} --precise {max(fitting)[1]}"


def admit(package, source, known, exceptions, now):
    """Returns the index line and the file of a version that may enter, or refuses."""
    lines = source.index_lines(package.name)
    entry = index_line(package, lines)
    if not entry.get("pubtime"):
        raise Refused("has no date of publication")
    age = now - datetime.fromisoformat(entry["pubtime"])
    if age < MINIMUM_AGE and not early_entry(package, exceptions):
        first = datetime.fromisoformat(entry["pubtime"]) + MINIMUM_AGE
        raise Refused(
            f"is {age.days} days old; it may enter from {first:%Y-%m-%d %H:%M} UTC, "
            f"earlier only with an entry in exceptions.toml; {older(package, lines, now)}"
        )
    who = publisher(source.release(package.name, package.version))
    if who not in known.get(package.name, {}).get("publishers", []):
        raise Refused(f"was released by {who}, who is not a known publisher of it")
    body = source.file(package.name, package.version)
    if hashlib.sha256(body).hexdigest() != package.checksum:
        raise Refused("the file has another hash than Cargo.lock")
    return entry, body


def write(path, body):
    """Writes a file so that nobody ever sees half of it."""
    path.parent.mkdir(parents=True, exist_ok=True)
    draft = path.with_name(f".{path.name}.{os.getpid()}")
    draft.write_bytes(body)
    draft.replace(path)


def stored(store, package):
    """Whether the store holds this version with its hash; removes a changed file."""
    path = store / f"{package.name}-{package.version}.crate"
    if not path.is_file():
        return False
    if hashlib.sha256(path.read_bytes()).hexdigest() == package.checksum:
        return True
    path.unlink()
    raise Refused("was changed in the store after it had entered; it was removed")


def put(store, package, entry, body):
    """Adds a version: first its line in the index, then its file."""
    index = store / "index" / index_path(package.name)
    lines = index.read_text(encoding="utf-8").splitlines() if index.is_file() else []
    kept = [line for line in lines if json.loads(line)["vers"] != package.version]
    text = "\n".join([*kept, json.dumps(entry, separators=(",", ":"))]) + "\n"
    write(index, text.encode())
    write(store / f"{package.name}-{package.version}.crate", body)


def fill(root, lists, store, source, now):
    """Brings every locked version into the store; returns (new, reasons against)."""
    known = load(lists / "known.toml")["crates"]
    exceptions = load(lists / "exceptions.toml").get("exception", [])
    new, problems = 0, []
    (store / "index").mkdir(parents=True, exist_ok=True)
    for package in locked_packages(root):
        try:
            if not stored(store, package):
                put(store, package, *admit(package, source, known, exceptions, now))
                new += 1
        except Refused as reason:
            problems.append(f"`{package.name}` {package.version} {reason}")
    return new, problems


def looks_like(name, others):
    """A known name that differs in one letter, one swap or only in the hyphens."""
    plain = name.lower().replace("_", "-")
    for other in sorted(others):
        near = other.lower().replace("_", "-")
        if near == plain or near.replace("-", "") == plain.replace("-", ""):
            return other
        if len(near) >= 5 and one_step_apart(plain, near):
            return other
    return None


def one_step_apart(one, two):
    """Whether one letter added, removed, changed or swapped makes them equal."""
    if len(one) > len(two):
        one, two = two, one
    at = next((i for i, (a, b) in enumerate(zip(one, two, strict=False)) if a != b), len(one))
    if len(one) != len(two):
        return len(two) - len(one) == 1 and one[at:] == two[at + 1 :]
    swapped = one[at : at + 2] == two[at : at + 2][::-1] and one[at + 2 :] == two[at + 2 :]
    return one[at + 1 :] == two[at + 1 :] or swapped


def known_entry(library, now):
    """What known.toml keeps: the repository and who released old enough versions."""
    old = [
        release
        for release in library["versions"]
        if now - datetime.fromisoformat(release["created_at"]) >= MINIMUM_AGE
    ]
    return {
        "repository": library["crate"].get("repository") or "not found",
        "publishers": sorted({publisher(release) for release in old}),
    }


def learn(root, lists, source, now, different):
    """Adds the names of the lock files that are not known yet; returns reasons against."""
    path = lists / "known.toml"
    known = load(path)["crates"]
    problems = []
    for name in sorted({p.name for p in locked_packages(root)} - set(known)):
        near = looks_like(name, known)
        if near and name not in different:
            problems.append(
                f"`{name}` looks like `{near}`; if it is really another library, "
                f"repeat with --different {name}"
            )
            continue
        known[name] = known_entry(source.library(name), now)
        print(f"  {name}: {known[name]['repository']}, {', '.join(known[name]['publishers'])}")
    head = path.read_text(encoding="utf-8").split("[crates]", 1)[0]
    write(path, (head + known_text(known)).encode())
    return problems


def known_text(known):
    """The table of known names in its one form."""
    lines = ["[crates]"]
    for name, entry in sorted(known.items()):
        if not NAME.fullmatch(name):
            raise Refused(f"`{name}` is not a name of a library")
        repository = json.dumps(entry["repository"], ensure_ascii=True)
        publishers = ", ".join(json.dumps(p, ensure_ascii=True) for p in entry["publishers"])
        lines.append(f"{name} = {{ repository = {repository}, publishers = [{publishers}] }}")
    text = "\n".join(lines) + "\n"
    tomllib.loads(text)
    return text


def main():
    """Fills the store, or learns new names, and fails with every reason against."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("work", choices=["fill", "learn"])
    parser.add_argument("--root", type=Path, default=WALLET, help="folder with lock files")
    parser.add_argument("--store", type=Path, default=WALLET / ".store" / "crates")
    parser.add_argument("--different", action="append", default=[], metavar="NAME")
    given = parser.parse_args()
    root, now = given.root.resolve(), datetime.now(UTC)
    try:
        if given.work == "learn":
            problems = learn(root, HERE, CratesIo(), now, given.different)
            done = "✓ every name is known; read the difference of known.toml before you commit it"
        else:
            new, problems = fill(root, HERE, given.store, CratesIo(), now)
            locks = len(find(root, "Cargo.lock"))
            done = f"✓ the store holds every version of {locks} lock files"
            print(f"  {new} versions are new in the store")
    except Refused as error:
        problems, done = [str(error)], ""
    for problem in problems:
        print(f"✗ {problem}", file=sys.stderr)
    if problems:
        return 1
    print(done)
    return 0


if __name__ == "__main__":
    sys.exit(main())
