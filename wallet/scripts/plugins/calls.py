# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Rules of the data sources and operations: sealed, known, allowed to a customer, fields as in the proto."""

import re

from project import nodes, steps

SEALED = {"function": "sealed-calls", "transport": "sealed"}
PATH = re.compile(r"/wallet\.v1\.(\w+Service)/(\w+)")
CONFIG = {"auth", "baseUrl", "path", "operations", "cache", "select", "pagination"}
CUSTOMER = {"customer", "public"}
# The plugins of a role may call what the document gives to that role, and nothing else gains it.
ROLES = {"agent-tools": {"agent"}, "business-tools": {"business"}, "merchant-tools": {"merchant"}}


def lower_first(name):
    return name[:1].lower() + name[1:]


def module_of(service):
    name = service.removesuffix("Service").lower()
    return {"config": "config", "message": "message"}.get(name, name)


def check_source(where, source, faults):
    name = source.get("name")
    config = source.get("config", {})
    at = f"{where}: data source {name}"
    if source.get("x-transport") != SEALED or source.get("route") != "plux" or source.get("kind") != "rest":
        faults.append(("sealed", f"{at} is not a sealed call"))
    if source.get("requiresAssurance") != "AL2":
        faults.append(("sealed", f"{at} does not ask for AL2"))
    if config.get("baseUrl") != "cellUrl" or set(config) - CONFIG or config.get("auth") is not True:
        faults.append(("sealed", f"{at} does not go to the cell alone"))
    if config.get("cache") and config["cache"].get("encrypted") is not True:
        faults.append(("sealed", f"{at} keeps an answer unencrypted"))
    for operation in config.get("operations", {}).values():
        if set(operation) - {"auth", "input", "output", "method", "path"} or operation.get("auth") is not True:
            faults.append(("sealed", f"{at} has an operation with another way"))


def check_type(truth, types, where, name, message, faults):
    """A declared type holds only fields of the message, with their kind."""
    declared = types.get(name)
    if declared is None:
        faults.append(("contract", f"{where}: type {name} is not declared"))
        return
    for item in declared["fields"]:
        known = truth.messages.get(message, {}).get(item["name"])
        kind = item["type"].removesuffix("?")
        if known is None:
            if item["name"] != "none":
                faults.append(("contract", f"{where}: {message} has no field {item['name']}"))
            continue
        many = kind.startswith("list<")
        kind = kind.removeprefix("list<").removesuffix(">")
        if many != known.repeated or (known.type == "Money") != (kind == "money"):
            faults.append(("contract", f"{where}: {name}.{item['name']} has another kind than the proto"))
        elif known.type in truth.messages and known.type != "Money":
            check_type(truth, types, where, kind, known.type, faults)


def check_answer(truth, types, where, source, response, faults):
    """A source holds the answer, or with `select` one list of it."""
    kind, message = source.get("type"), response
    selected = source.get("config", {}).get("select")
    if selected:
        known = truth.messages.get(response, {}).get(selected)
        if known is None or not known.repeated or not str(kind).startswith("list<"):
            faults.append(("contract", f"{where}: {response} has no list {selected}"))
            return
        kind, message = kind.removeprefix("list<").removesuffix(">"), known.type
    check_type(truth, types, where, kind, message, faults)


def check_path(truth, where, path, faults, role=frozenset()):
    found = PATH.fullmatch(path or "")
    operation = truth.operations.get((found[1], found[2])) if found else None
    if operation is None:
        faults.append(("operation", f"{where}: {path!r} is no operation of wallet/proto"))
        return None, None
    name = f"{module_of(found[1])}.{found[2]}"
    name = name.replace("accounts.", "account.").replace("parties.", "party.")
    if not truth.callers.get(name, set()) & (CUSTOMER | role):
        faults.append(("operation", f"{where}: {name} is not an operation of a customer or of the public"))
    return name, operation


def check_plugin_sources(truth, plugin, faults):
    """Returns `source.operation` to (name, operation) for the calls that a page can make."""
    where = f"plugins/{plugin.key}/plugin.json"
    role = ROLES.get(plugin.key, frozenset())
    types = {t["name"]: t for t in plugin.document.get("types", [])}
    calls, sources = {}, {}
    for source in plugin.document.get("dataSources", []):
        check_source(where, source, faults)
        config = source.get("config", {})
        sources[source.get("name")] = source
        if "operations" not in config:
            name, operation = check_path(truth, where, config.get("path"), faults, role)
            if operation:
                check_answer(truth, types, where, source, operation.response, faults)
        for key, declared in config.get("operations", {}).items():
            name, operation = check_path(truth, where, declared.get("path"), faults, role)
            if operation is None:
                continue
            if key != lower_first(declared["path"].rsplit("/", 1)[1]):
                faults.append(("operation", f"{where}: {key} is named other than {declared['path']}"))
            check_type(truth, types, where, declared.get("input"), operation.request, faults)
            check_type(truth, types, where, declared.get("output"), operation.response, faults)
            calls[f"{source['name']}.{key}"] = (name, operation)
    return calls, sources


def check_page_calls(truth, where, page, calls, sources, faults):
    confirmed = {}
    for node in nodes(page):
        for step in steps(node.get("events", {})):
            if step["action"] == "apiCall":
                confirmed.setdefault(step["input"].get("operation"), []).append(node.get("x-confirm"))
    for step in steps(page):
        if step["action"] == "apiCall" and step["input"].get("operation") not in calls:
            faults.append(("operation", f"{where}: calls an operation that is not declared"))
        if step["action"] == "refreshData" and step["input"].get("source") not in sources:
            faults.append(("operation", f"{where}: refreshes a source that is not declared"))
    for key, marks in confirmed.items():
        name, operation = calls.get(key, (None, None))
        if operation is None:
            continue
        for mark in marks:
            if operation.needs_approval and not mark:
                faults.append(("confirm", f"{where}: {name} needs a confirmation"))
            if mark and name in truth.acts and not set(mark.get("acts", [])) & truth.acts[name]:
                faults.append(("confirm", f"{where}: the act of {name} is another one than the register names"))
