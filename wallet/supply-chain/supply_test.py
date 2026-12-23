# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Tests of the checks of the supply chain, with folders and a registry made up here."""

import contextlib
import hashlib
import io
import json
import tempfile
import unittest
from datetime import UTC, datetime, timedelta
from pathlib import Path

import check
import store
from supply import CRATES_IO, HERE, WALLET, Package, Refused, load

NOW = datetime(2026, 12, 23, 12, 0, tzinfo=UTC)
BODY = b"the published file"
HASH = hashlib.sha256(BODY).hexdigest()
KNOWN = """[crates]
serde = { repository = "https://example.org/serde", publishers = ["user:anna"] }
tokio = { repository = "https://example.org/tokio", publishers = ["job:tokio/tokio"] }
"""
LISTS = """
[libraries]
serde = { versions = ["1.0"], not_versions = ["1.0.9"], at = "program", no_features = ["rc"] }
tokio = { versions = ["1.5"], at = "program", not_in = ["guard"] }
clap = { versions = ["4.6"], at = "program", only_in = ["backend/tools"] }
proptest = { versions = ["1.12"], at = "test" }
generator = { versions = ["1.0"], at = "tool" }
[replaced]
hpke = "use the other one"
[folders.proofs]
only = ["tokio"]
"""


def lock_entry(name, version="1.0.5", source=CRATES_IO, checksum=HASH):
    """One package of a lock file."""
    lines = ["[[package]]", f'name = "{name}"', f'version = "{version}"']
    lines += [f'source = "{source}"'] if source else []
    lines += [f'checksum = "{checksum}"'] if checksum else []
    return "\n".join(lines) + "\n"


class FakeRegistry:
    """A registry with one release of each library, changed by the test."""

    def __init__(self, days=100.0, who="anna", yanked=False, body=BODY, checksum=HASH):
        self.date = (NOW - timedelta(days=days)).isoformat().replace("+00:00", "Z")
        self.who, self.yanked, self.body, self.checksum = who, yanked, body, checksum
        self.asked = 0

    def index_lines(self, name):
        self.asked += 1
        line = {"name": name, "vers": "1.0.5", "deps": [], "cksum": self.checksum}
        return [json.dumps({**line, "yanked": self.yanked, "pubtime": self.date})]

    def release(self, name, version):
        return {"num": version, "created_at": self.date, "published_by": {"login": self.who}}

    def library(self, name):
        return {"crate": {"repository": None}, "versions": [self.release(name, "1.0.5")]}

    def file(self, name, version):
        return self.body


class Folder(unittest.TestCase):
    """A made-up wallet folder with its lists."""

    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = Path(holder.name).resolve() / "wallet"
        self.lists, self.store = self.root / "lists", self.root / ".store"
        self.write("lists/approved.toml", LISTS)
        self.write("lists/known.toml", KNOWN)
        self.write("lists/exceptions.toml", "")

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def crate(self, dependencies, lock="", folder="backend/a"):
        self.write(f"{folder}/Cargo.toml", f'[package]\nname = "a"\n{dependencies}')
        self.write(f"{folder}/Cargo.lock", lock_entry("a", source=None, checksum=None) + lock)

    def problems(self):
        return "\n".join(check.check(self.root, self.lists))

    def fill(self, source):
        return store.fill(self.root, self.lists, self.store, source, NOW)


class ApprovedLibraries(Folder):
    """check.py"""

    # Verifies: SCR-100.
    def test_approved_library_passes(self):
        good = 'serde = { version = "1", default-features = false, features = ["std"] }'
        self.crate(f"[dependencies]\n{good}", lock_entry("serde"))
        self.assertEqual(self.problems(), "")

    # Verifies: SCR-100.
    def test_refuses_what_the_list_does_not_cover(self):
        off = "default-features = false"
        cases = {
            f'left = {{ version = "1", {off} }}': "`left` is not on the approved list",
            f'x = {{ package = "left", version = "1", {off} }}': "`left` is not on the approved",
            f'hpke = {{ version = "0.15", {off} }}': "did not pass the safety check: use the",
            f'serde = {{ git = "https://example.org/s", {off} }}': "does not come from crates.io",
            f'serde = {{ version = "1", registry = "own", {off} }}': "does not come from crates.io",
            'serde = { path = "../../../../outside" }': "lies outside of wallet/",
            'serde = "1"': "needs `default-features = false`",
            f'serde = {{ version = "1", {off}, features = ["rc"] }}': "must not switch on `rc`",
            f'proptest = {{ version = "1", {off} }}': "is only for tests",
            f'generator = {{ version = "1", {off} }}': "never a dependency",
            f'clap = {{ version = "4", {off} }}': "may only be used in backend/tools",
        }
        for line, reason in cases.items():
            for table in ("dependencies", "build-dependencies", "target.'cfg(unix)'.dependencies"):
                with self.subTest(line=line, table=table):
                    self.crate(f"[{table}]\n{line}")
                    self.assertIn(reason, self.problems())

    # Verifies: SCR-100.
    def test_refuses_versions_outside_the_list(self):
        line = '[dependencies]\nserde = { version = "1", default-features = false }'
        for version in ("1.1.0", "1.00.1", "2.0.0", "1.0.9"):
            with self.subTest(version=version):
                self.crate(line, lock_entry("serde", version))
                self.assertIn("is not an approved version", self.problems())
        self.crate(line)
        self.assertIn("its version is not pinned", self.problems())

    # Verifies: SCR-100.
    def test_shorter_lists_bind_programs_and_not_their_tests(self):
        line = 'serde = { version = "1", default-features = false }'
        self.crate(f"[dependencies]\n{line}", lock_entry("serde"), folder="proofs")
        self.assertIn("shorter list", self.problems())
        self.crate(f"[dev-dependencies]\n{line}", lock_entry("serde"), folder="proofs")
        self.assertEqual(self.problems(), "")
        line = 'tokio = { version = "1", default-features = false }'
        self.crate(f"[dependencies]\n{line}", lock_entry("tokio", "1.5.0"), folder="guard/b")
        self.assertIn("may not be used in this folder", self.problems())

    # Verifies: SCR-100.
    def test_follows_entries_of_the_workspace(self):
        self.write("backend/Cargo.toml", '[workspace.dependencies]\nleft = "1"\nserde = "1"\n')
        self.crate("[dependencies]\nleft.workspace = true\nserde.workspace = true")
        self.assertIn("`left` is not on the approved list", self.problems())
        self.assertIn("`serde` needs `default-features = false`", self.problems())

    # Verifies: SCR-100.
    def test_refuses_exchanged_and_unpinned_libraries(self):
        self.crate('[patch.crates-io]\nserde = { path = "../x" }')
        self.assertIn("[patch] exchanges a library unseen", self.problems())
        self.crate("", lock_entry("serde", source="git+https://example.org/serde#1"))
        self.assertIn("only crates.io is allowed", self.problems())
        self.crate("", lock_entry("serde", checksum=None))
        self.assertIn("is not pinned by a hash", self.problems())
        self.crate("")
        self.write("backend/a/.cargo/config.toml", '[source.crates-io]\nreplace-with = "x"')
        self.assertIn("`source` is not allowed", self.problems())

    # Verifies: SCR-113.
    def test_refuses_an_unknown_indirect_name(self):
        self.crate("", lock_entry("serde") + lock_entry("serde-jsom"))
        self.assertIn("`serde-jsom` was never used here before", self.problems())


class OwnStore(Folder):
    """store.py"""

    def setUp(self):
        super().setUp()
        self.crate("", lock_entry("serde"))
        self.file = self.store / "serde-1.0.5.crate"

    def assert_refused(self, source, reason):
        new, problems = self.fill(source)
        self.assertEqual(new, 0)
        self.assertIn(reason, "\n".join(problems))
        self.assertFalse(self.file.exists())
        self.assertEqual([p for p in (self.store / "index").rglob("*") if p.is_file()], [])

    # Verifies: SCR-105.
    def test_a_version_of_14_days_enters_with_its_line_of_the_index(self):
        self.assertEqual(self.fill(FakeRegistry(days=14)), (1, []))
        self.assertEqual(self.file.read_bytes(), BODY)
        line = json.loads((self.store / "index/se/rd/serde").read_text())
        self.assertEqual((line["vers"], line["cksum"]), ("1.0.5", HASH))

    # Verifies: SCR-105.
    def test_a_version_below_14_days_is_refused_with_its_first_day(self):
        self.assert_refused(FakeRegistry(days=13.99), "may enter from 2026-12-23 12:14 UTC")

    # Verifies: SCR-105.
    def test_a_refusal_names_the_newest_version_that_may_be_used(self):
        def line(version, days, yanked=False):
            date = (NOW - timedelta(days=days)).isoformat()
            return json.dumps({"vers": version, "yanked": yanked, "pubtime": date})

        lines = [
            line("0.2.8", 90), line("0.2.9", 40), line("0.2.10", 20), line("0.2.11", 15, True),
            line("0.2.12", 13), line("0.2.11-rc.1", 60), line("0.3.0", 50),
        ]  # fmt: skip
        package = Package("libc", "0.2.13", HASH)
        self.assertTrue(store.older(package, lines, NOW).endswith("--precise 0.2.10"))
        self.assertEqual(store.older(package, lines[4:], NOW), "no older version fits")

    # Example: SCR-105/a.
    def test_a_version_withdrawn_after_3_days_never_enters(self):
        self.assert_refused(FakeRegistry(days=1), "is 1 days old")
        self.assert_refused(FakeRegistry(days=3, yanked=True), "was withdrawn")
        self.assert_refused(FakeRegistry(days=60, yanked=True), "was withdrawn")

    # Verifies: SCR-105.
    def test_an_early_version_needs_weakness_reason_and_two_readers(self):
        whole = {
            "name": "serde", "version": "1.0.5", "closes": "RUSTSEC-2026-0001",
            "reason": "stops a crash", "readers": ["anna", "ben"],
        }  # fmt: skip
        for change, reason in (
            ({"readers": ["anna"]}, "two different readers"),
            ({"readers": ["anna", " Anna "]}, "two different readers"),
            ({"reason": " "}, "has no reason"),
            ({"closes": "we need it"}, "names no published weakness"),
            ({"version": "1.0.6"}, "only with an entry in exceptions.toml"),
        ):
            with self.subTest(change=change):
                self.write_exception({**whole, **change})
                self.assert_refused(FakeRegistry(days=2), reason)
        self.write_exception(whole)
        self.assertEqual(self.fill(FakeRegistry(days=2)), (1, []))

    def write_exception(self, entry):
        lines = [f"{key} = {json.dumps(value)}" for key, value in entry.items()]
        self.write("lists/exceptions.toml", "[[exception]]\n" + "\n".join(lines))

    # Verifies: SCR-100, SCR-105.
    def test_a_wrong_hash_is_refused_at_every_place(self):
        self.assert_refused(FakeRegistry(checksum="0" * 64), "has another hash at crates.io")
        self.assert_refused(FakeRegistry(body=b"other"), "the file has another hash")
        self.fill(FakeRegistry())
        self.file.write_bytes(b"changed later")
        self.assertIn("was changed in the store", self.fill(FakeRegistry())[1][0])
        self.assertFalse(self.file.exists())

    # Verifies: SCR-113.
    def test_an_unknown_publisher_is_refused(self):
        self.assert_refused(FakeRegistry(who="mallory"), "released by user:mallory")

    # Verifies: SCR-105.
    def test_a_stored_version_is_not_asked_for_again(self):
        self.fill(FakeRegistry())
        source = FakeRegistry(days=0)
        self.assertEqual(self.fill(source), (0, []))
        self.assertEqual(source.asked, 0)

    # Verifies: SCR-100.
    def test_a_lock_file_with_a_foreign_source_stops_everything(self):
        self.crate("", lock_entry("serde", source="git+https://example.org/serde#1"))
        with self.assertRaises(Refused):
            self.fill(FakeRegistry())

    # Verifies: SCR-113.
    def test_learning_refuses_a_name_that_looks_like_a_known_one(self):
        for name in ("tokioo", "tokoi", "toki", "tokyo", "to-kio", "Tokio"):
            self.assertEqual(store.looks_like(name, {"serde", "tokio"}), "tokio", name)
        self.assertIsNone(store.looks_like("tokio-util", {"serde", "tokio"}))
        self.crate("", lock_entry("tokyo"))
        problems = store.learn(self.root, self.lists, FakeRegistry(), NOW, [])
        self.assertIn("`tokyo` looks like `tokio`", problems[0])
        with contextlib.redirect_stdout(io.StringIO()):
            problems = store.learn(self.root, self.lists, FakeRegistry(), NOW, ["tokyo"])
        self.assertEqual(problems, [])
        entry = load(self.lists / "known.toml")["crates"]["tokyo"]
        self.assertEqual(entry["publishers"], ["user:anna"])

    # Verifies: SCR-113.
    def test_a_young_release_does_not_make_its_publisher_known(self):
        entry = store.known_entry(FakeRegistry(days=2, who="mallory").library("x"), NOW)
        self.assertEqual(entry["publishers"], [])

    def test_the_index_path_follows_the_rules_of_the_registry(self):
        paths = {"a": "1/a", "h2": "2/h2", "syn": "3/s/syn", "Serde": "se/rd/serde"}
        for name, path in paths.items():
            self.assertEqual(store.index_path(name), path)


class ListsOfThisRepository(unittest.TestCase):
    """The files beside this test."""

    # Verifies: SCR-100, SCR-113.
    def test_every_row_is_complete_and_known(self):
        approved, known = load(HERE / "approved.toml"), load(HERE / "known.toml")["crates"]
        libraries = approved["libraries"]
        self.assertFalse(set(libraries) & set(approved["replaced"]))
        self.assertEqual({n for n in libraries if not known.get(n, {}).get("publishers")}, set())
        for name, rule in libraries.items():
            self.assertIn(rule["at"], ("program", "test", "tool"), name)
            self.assertTrue(rule["versions"], name)
        for folder, rule in approved["folders"].items():
            self.assertEqual(set(rule["only"]) - set(libraries), set(), folder)

    # Verifies: SCR-100.
    def test_the_adr_names_every_approved_library(self):
        text = (WALLET / "docs/adr/w-0013-dependencies.md").read_text(encoding="utf-8")
        missing = [n for n in load(HERE / "approved.toml")["libraries"] if f"`{n}`" not in text]
        self.assertEqual(missing, [])


if __name__ == "__main__":
    unittest.main()
