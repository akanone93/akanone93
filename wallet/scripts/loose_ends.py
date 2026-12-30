#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Lists what the documents define and no program uses: keys of a country pack, settings, events.

Run from the folder `wallet`: `python3 -B scripts/loose_ends.py`. It searches for names only, so
an entry is a question and not a proof. A test that changes the value is the proof (`CFG-113`).
"""

import glob
import re
import subprocess


def read(path):
    with open(path, encoding="utf-8", errors="ignore") as file:
        return file.read()


def section(text, heading):
    found = re.search(r"\n## \d+\. " + heading + r"\n(.*?)\n## ", text, re.S)
    return found[1] if found else ""


def pack_keys():
    keys = []
    for line in section(read("docs/countries/README.md"), "Groups and keys").splitlines():
        if not line.startswith("| `"):
            continue
        stem = ""
        for name in re.findall(r"`([^`]+)`", line.split("|")[1]):
            if name.startswith("."):
                name = stem + name
            elif "." in name:
                stem = name.rsplit(".", 1)[0]
            else:
                continue
            keys.append(name)
    return keys


def used(name, sources):
    # A key of a level is built from parts, so its last word has to do.
    word = name.rsplit(".", 1)[1] if "level" in name and "<n>" in name else name
    return any(word in text for text in sources.values())


def main():
    tracked = subprocess.check_output(["git", "ls-files", "backend", "guard", "watch"], text=True)
    left_out = ("/tests/", "/fakes/", "/samples/", "backend/tools/")
    sources = {
        path: read(path)
        for path in tracked.split()
        if path.endswith((".rs", ".sql")) and not any(part in path for part in left_out)
    }
    readers = {p: t for p, t in sources.items() if "modules/configuration/" not in p}
    keys = pack_keys()
    idle = [key for key in keys if not used(key, readers)]
    print(f"Keys of a country pack without a reader: {len(idle)} of {len(keys)}")
    print("\n".join(f"  {key}" for key in idle))

    settings, still, events, alone = 0, [], 0, []
    for path in sorted(glob.glob("docs/modules/*.md")):
        module, text = path.rsplit("/", 1)[1][:-3], read(path)
        for name in re.findall(r"^\| `([a-z]+\.[A-Za-z0-9]+)`", section(text, "Settings"), re.M):
            settings += 1
            if not any(name in source for source in sources.values()):
                still.append(name)
        for line in section(text, "Events").splitlines():
            for name in re.findall(r"`([a-z]+\.[a-z][A-Za-z]+)`", line.split("|")[1] if line.startswith("| `") else ""):
                events += 1
                others = (t for p, t in sources.items() if f"modules/{module}/" not in p)
                if not any(name in source for source in others):
                    alone.append(name)
    print(f"Settings that no source names: {len(still)} of {settings}")
    print("\n".join(f"  {name}" for name in still))
    print(f"Events that no source outside their module names: {len(alone)} of {events}")

    programs = [t for p, t in sources.items() if re.match(r"backend/parts/|guard/|backend/kit/program/", p)]
    for what, word in (("delivers events", ".delivers::<"), ("runs jobs", "kit_program::jobs!(")):
        print(f"Programs with code that {what}: {sum(word in text for text in programs)}")


if __name__ == "__main__":
    main()
