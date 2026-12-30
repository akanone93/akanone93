# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""The plugin project as loaded from disk, and the walks over it."""

import json
from dataclasses import dataclass, field


def walk(value):
    """Every object inside a document, the document included."""
    if isinstance(value, dict):
        yield value
        for child in value.values():
            yield from walk(child)
    elif isinstance(value, list):
        for child in value:
            yield from walk(child)


def strings(value):
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        for key, child in value.items():
            yield key
            yield from strings(child)
    elif isinstance(value, list):
        for child in value:
            yield from strings(child)


def nodes(page):
    for item in walk(page.get("root", {})):
        if "id" in item and ("type" in item or "component" in item) and "action" not in item:
            yield item


def steps(value):
    return (item for item in walk(value) if "action" in item)


def expressions(value):
    return (item["$expr"] for item in walk(value) if "$expr" in item)


@dataclass
class Plugin:
    key: str
    document: dict
    pages: dict


@dataclass
class Project:
    app: dict
    plugins: list = field(default_factory=list)
    keys: dict = field(default_factory=dict)
    locales: dict = field(default_factory=dict)
    functions: dict = field(default_factory=dict)
    documents: dict = field(default_factory=dict)
    stray: list = field(default_factory=list)

    def pages(self):
        for plugin in self.plugins:
            for name, page in plugin.pages.items():
                yield plugin, name, page


def _place(project, name, doc):
    parts = name.split("/")
    if parts[0] == "translations" and name == "translations/keys.json":
        project.keys = {k["id"]: k for k in doc.get("keys", [])}
    elif parts[0] == "translations":
        project.locales[doc.get("locale")] = doc.get("messages", {})
    elif parts[0] == "platform":
        project.functions[parts[1].removesuffix(".json")] = doc
    elif name not in ("app.json", "theme.json"):
        project.stray.append(name)


def load(root):
    documents = {}
    for path in sorted(root.rglob("*")):
        if path.is_file():
            name = path.relative_to(root).as_posix()
            documents[name] = json.loads(path.read_text()) if name.endswith(".json") else None
    project = Project(app=documents.get("app.json") or {}, documents=documents)
    taken = set()
    for name, doc in documents.items():
        if name.startswith("plugins/") and name.endswith("/plugin.json") and name.count("/") == 2:
            key = name.split("/")[1]
            prefix = f"plugins/{key}/pages/"
            pages = {n: d for n, d in documents.items() if n.startswith(prefix) and n.endswith(".page.json")}
            project.plugins.append(Plugin(key, doc, pages))
            taken |= {name, *pages}
    for name, doc in documents.items():
        if name not in taken:
            _place(project, name, doc) if doc is not None else project.stray.append(name)
    return project
