# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Rules that hold pages against the module documents, and words against what a person can read."""

import re

from project import nodes, steps, walk

SECTION = re.compile(r"^## \d+\. App pages$(.*?)(?=^## |\Z)", re.M | re.S)
LONGEST = 120
ASKS = re.compile(r"(?i)\bPIN\b|password|security code|\bCVV\b|card number")
INPUT_WIDGETS = {"TextField", "OtpInput", "PhoneInput", "AmountInput"}


def read_rows(wallet):
    """The (plugin, page) pairs that the "App pages" tables of the module documents name."""
    rows = set()
    for doc in sorted((wallet / "docs/modules").glob("*.md")):
        for section in SECTION.findall(doc.read_text()):
            for line in section.splitlines():
                cells = line.split("|")
                if len(cells) < 3 or "`" not in cells[1] or "/" not in cells[1]:
                    continue
                plugins, pages = cells[1].split("/", 1)
                for plugin in re.findall(r"[a-z_]+", plugins):
                    for page in re.findall(r"[a-z_]+", pages):
                        rows.add((plugin.replace("_", "-"), page.replace("_", "-")))
    return rows


def read_open(path):
    """Rows that have no page yet, one `plugin/page` a line."""
    lines = path.read_text().splitlines() if path.exists() else []
    return {tuple(line.split("/", 1)) for line in lines if line and not line.startswith("#")}


def check_rows(project, rows, open_rows, faults):
    built = {(plugin.key, page.get("key")) for plugin, _, page in project.pages()}
    for plugin, page in sorted(built - rows):
        faults.append(("rows", f"{plugin}/{page}: no row in a module document"))
    for plugin, page in sorted(rows - built - open_rows):
        faults.append(("rows", f"{plugin}/{page}: a row without a page"))
    for plugin, page in sorted(open_rows - (rows - built)):
        faults.append(("rows", f"{plugin}/{page}: listed as open but it is built or unknown"))


def keys_by_name(project):
    return {row["key"]: key for key, row in project.keys.items()}


def labelled(project, key):
    return all(messages.get(key, "").strip() for messages in project.locales.values())


def check_confirm_rows(project, faults):
    names = keys_by_name(project)
    for _, name, page in project.pages():
        for item in walk(page):
            for row in item.get("x-confirm", {}).get("rows", []):
                word = "confirm." + re.sub(r"([A-Z])", r"-\1", row["key"]).lower()
                if word not in names or not labelled(project, names[word]):
                    faults.append(("confirm", f"{name}: the row {row['key']} has no label in every language"))


def short_texts(node):
    """The translations that stand on a button or as a title."""
    if str(node.get("type", "")).endswith("Button"):
        yield node.get("slots", {}).get("child", {}).get("props", {}).get("data")
    if node.get("type") == "AppBar":
        yield node.get("slots", {}).get("title", {}).get("props", {}).get("data")
    yield node.get("props", {}).get("title")


def check_length(where, project, page, faults):
    for node in nodes(page):
        for text in short_texts(node):
            key = text.get("$t") if isinstance(text, dict) else None
            if any(len(messages.get(key, "")) > LONGEST for messages in project.locales.values()):
                faults.append(("text", f"{where}: a button or title has more than {LONGEST} characters"))


def check_asks(where, project, page, faults):
    """No field asks for a secret; a card number shows only in the sealed view of the processor."""
    for node in nodes(page):
        if node.get("type") == "MaskedText" and (node.get("props", {}).get("revealable") or node.get("events")):
            faults.append(("card", f"{where}: a masked value can be revealed outside the sealed view"))
        if node.get("type") not in INPUT_WIDGETS:
            continue
        for item in walk(node):
            message = project.locales.get("en", {}).get(item.get("$t"), "")
            if ASKS.search(message):
                faults.append(("pin", f"{where}: a field asks for a secret"))


def acts(node):
    return "x-confirm" in node or node.get("x-movesMoney") is True


def check_repeat(where, page, faults):
    """After a lost answer nothing that acts is sent again before the state has been asked for."""
    for node in nodes(page):
        calls = [s for s in steps(node.get("events", {})) if s["action"] == "apiCall"]
        enabled = node.get("props", {}).get("enabled", {}).get("$expr", "")
        if calls and acts(node) and "page.failureKind" not in enabled:
            faults.append(("repeat", f"{where}: an action can be sent again after a lost answer"))
    protected = {s["input"].get("operation") for n in nodes(page) if acts(n)
                 for s in steps(n.get("events", {})) if s["action"] == "apiCall"}
    alone = [page.get("lifecycle", {})]
    alone += [n.get("events", {}).get("onRetry", {}) for n in nodes(page)]
    if any(s["input"].get("operation") in protected for s in steps(alone) if s["action"] == "apiCall"):
        faults.append(("repeat", f"{where}: an action is sent without the person"))
