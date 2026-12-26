# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""What the checker compares the plugins with: the proto files, the module documents and the acts register."""

import json
import re
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class Field:
    type: str
    repeated: bool
    personal: bool


@dataclass(frozen=True)
class Operation:
    request: str
    response: str
    needs_approval: bool


def camel(name):
    head, *rest = name.split("_")
    return head + "".join(word.title() for word in rest)


def message_fields(body):
    fields, comment = {}, ""
    for line in body.splitlines():
        if line.strip().startswith("//"):
            comment += line
            continue
        personal, comment = bool(re.search(r"Type: (personal|secret)", comment)), ""
        found = re.match(r"\s*(repeated |optional )?([\w.]+) (\w+) = \d+", line)
        if found:
            fields[camel(found[3])] = Field(found[2], found[1] == "repeated ", personal)
    return fields


def read_proto(wallet):
    text = "".join(f.read_text() for f in sorted((wallet / "proto/wallet/v1").glob("*.proto")))
    text = re.sub(r"^message (\w+) \{\}$", "message \\1 {\n}", text, flags=re.M)
    messages = {m[1]: message_fields(m[2]) for m in re.finditer(r"^message (\w+) \{(.*?)^\}", text, re.M | re.S)}
    operations = {}
    for service in re.finditer(r"^service (\w+) \{(.*?)^\}", text, re.M | re.S):
        parts = re.split(r"^  rpc ", service[2], flags=re.M)[1:]
        for part in parts:
            found = re.match(r"(\w+)\((\w+)\) returns \((?:stream )?(\w+)\)", part)
            needs = "APPROVAL_REQUIREMENT_REQUIRED" in part
            operations[(service[1], found[1])] = Operation(found[2], found[3], needs)
    return messages, operations


def read_callers(wallet):
    """Operation name to the set of callers that the Operations tables of the module documents name."""
    callers = {}
    for doc in sorted((wallet / "docs/modules").glob("*.md")):
        for line in doc.read_text().splitlines():
            cells = [cell.strip() for cell in line.split("|")]
            if len(cells) < 4 or not re.match(r"`[a-z]+\.[A-Z]", cells[1]):
                continue
            module = ""
            for name in re.findall(r"`([\w.]+)`", cells[1]):
                if "." in name:
                    module, name = name.split(".", 1)
                found = set(re.findall(r"`([a-z]+)`", cells[2]))
                callers.setdefault(f"{module}.{name}", set()).update(found)
    return callers


def read_acts(wallet):
    register = json.loads((wallet / "registers/acts.json").read_text())
    return {row["operation"]: set(row["acts"]) for row in register["operations"]}
