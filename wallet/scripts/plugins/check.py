#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Checker of the wallet plugins. It refuses; it changes nothing."""

import argparse
import json
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

import calls
import rows
import rules
import sources
from project import load, walk

WALLET = Path(__file__).resolve().parents[2]
CELL = ["cell.invalid"]
PUSH_TEXT = "There is news from {app}"
CHANNELS = {"smsTemplates", "channels", "push"}
DECLARED = {"x-transport": "sealed-calls", "x-secretInput": "secret-input", "x-confirm": "confirmation", "x-faceCapture": "face-capture", "x-noContract": "pricing-contract"}


@dataclass
class Truth:
    messages: dict
    operations: dict
    callers: dict
    acts: dict
    rows: set = field(default_factory=set)
    open_rows: set = field(default_factory=set)


def read_truth(wallet=WALLET):
    messages, operations = sources.read_proto(wallet)
    open_rows = rows.read_open(Path(__file__).resolve().parent / "open_rows.txt")
    return Truth(messages, operations, sources.read_callers(wallet), sources.read_acts(wallet),
                 rows.read_rows(wallet), open_rows)


def check_app(project, faults):
    app = project.app
    security = app.get("security", {}).get("settings", {})
    if app.get("securityProfile") != "maximum" or security.get("allowDirectDataSources") is not False:
        faults.append(("sealed", "app.json: the profile is not maximum or direct calls are allowed"))
    if app.get("dataSources"):
        faults.append(("sealed", "app.json: the app declares no data source"))
    if app.get("capabilities", {}).get("networkDomains") != CELL:
        faults.append(("link", "app.json: only the cell may be reached"))
    for environment in app.get("environments", []):
        if environment.get("values") != {"cellUrl": f"https://{CELL[0]}"}:
            faults.append(("link", "app.json: an environment leads elsewhere"))
    if not re.fullmatch(r"\d+\.\d+\.\d+", app.get("minRuntimeVersion", "")):
        faults.append(("version", "app.json: no smallest runtime version"))
    for name in project.stray:
        faults.append(("widget", f"{name}: a file of no known kind"))


def check_translations(project, faults):
    if project.app.get("defaultLocale") != "en" or not {"en", "ar"} <= set(project.locales):
        faults.append(("text", "translations: a first language and a right-to-left one are needed"))
    for locale, messages in project.locales.items():
        for key, row in project.keys.items():
            if not messages.get(key, "").strip():
                faults.append(("text", f"translations/{locale}.json: {row['key']} has no text"))


def check_confirm_words(project, faults):
    words = {row["key"] for row in project.keys.values()}
    for _, name, page in project.pages():
        for item in walk(page):
            for act in item.get("x-confirm", {}).get("acts", []):
                if "confirm." + act.replace("_", "-").replace(":", ".") not in words:
                    faults.append(("confirm", f"{name}: no words for the act {act}"))


def check_push(project, faults):
    for key, row in project.keys.items():
        if not row["key"].startswith("push."):
            continue
        for locale, messages in project.locales.items():
            text = messages.get(key, "")
            wrong = locale == "en" and text != PUSH_TEXT
            if row["key"] != "push.news" or wrong or re.findall(r"\{[^}]*\}", text) != ["{app}"]:
                faults.append(("push", f"translations/{locale}.json: a push text says more than that there is news"))
    for name, document in project.documents.items():
        if document is not None and any(CHANNELS & set(item) for item in walk(document)):
            faults.append(("push", f"{name}: declares a message of its own"))


def check_plugin(truth, project, plugin, routes, faults):
    where = f"plugins/{plugin.key}/plugin.json"
    if not re.fullmatch(r"\d+\.\d+", str(plugin.document.get("x-interfaceVersion", ""))):
        faults.append(("version", f"{where}: no smallest interface version"))
    if plugin.document.get("capabilities", {}).get("networkDomains", CELL) != CELL:
        faults.append(("link", f"{where}: asks for another address"))
    for declared in plugin.document.get("types", []):
        rules.check_sensitive(where, truth, declared["fields"], faults)
    called, declared_sources = calls.check_plugin_sources(truth, plugin, faults)
    rules.check_links(where, plugin.document, routes, faults)
    for name, page in plugin.pages.items():
        rules.check_vocabulary(name, page, faults)
        rules.check_secrets(name, plugin.document, page, faults)
        rules.check_sensitive(name, truth, [*page.get("state", []), *page.get("params", [])], faults)
        rules.check_secure(name, plugin, page, faults)
        rules.check_states(name, plugin.document, page, faults)
        rules.check_money(name, project, page, faults)
        rules.check_variants(name, project, page, faults)
        rules.check_texts(name, page, faults)
        rules.check_links(name, page, routes, faults)
        rows.check_length(name, project, page, faults)
        rows.check_asks(name, project, page, faults)
        rows.check_repeat(name, page, faults)
        calls.check_page_calls(truth, name, page, called, declared_sources, faults)


def check_live(project, live, faults):
    """A declaration of a function that the platform does not carry out keeps a release out of `live`."""
    for name, document in project.documents.items():
        if document is None or name.startswith("platform/"):
            continue
        for item in walk(document):
            used = [DECLARED[key] for key in DECLARED.keys() & set(item)]
            if str(item.get("type", "")).removeprefix("list<").startswith("money"):
                used.append("money-form")
            for function in used:
                declared = project.functions.get(function)
                if declared is None or declared.get("function") != function:
                    faults.append(("live", f"{name}: {function} has no declaration in platform/"))
                elif live:
                    faults.append(("live", f"{name}: waits for {function} ({declared.get('request')})"))


def check(root, truth, live=False):
    project = load(root)
    faults = []
    routes = {page.get("route") for _, _, page in project.pages()}
    check_app(project, faults)
    check_translations(project, faults)
    check_confirm_words(project, faults)
    rows.check_confirm_rows(project, faults)
    rows.check_rows(project, truth.rows, truth.open_rows, faults)
    check_push(project, faults)
    check_live(project, live, faults)
    for name, document in project.documents.items():
        if document is not None:
            rules.check_cards(name, document, faults)
    for plugin in project.plugins:
        check_plugin(truth, project, plugin, routes, faults)
    return list(dict.fromkeys(faults))


def check_tool(tool, root):
    """The platform's own validation. Its warnings count, except unreferenced words of the confirmation sheet."""
    run = subprocess.run([tool, "validate", str(root)], capture_output=True, text=True, check=False)
    keys = json.loads((root / "translations/keys.json").read_text())["keys"]
    sheet = {f"translations/keys.json#/keys/{i}:" for i, k in enumerate(keys) if k["key"].startswith("confirm.")}
    faults = []
    for line in (run.stdout + run.stderr).splitlines():
        warning = ": warning " in line and not ("PLX-1608" in line and line.split(" ")[0] in sheet)
        if warning or ": error " in line:
            faults.append(("platform", line))
    if run.returncode != 0 and not faults:
        faults.append(("platform", f"plux validate ended with {run.returncode}"))
    return faults


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--live", action="store_true")
    parser.add_argument("--tool", help="the plux binary; its validation is then part of the check")
    args = parser.parse_args()
    faults = check(args.root, read_truth(), args.live)
    if args.tool:
        faults += check_tool(args.tool, args.root)
    for rule, message in faults:
        print(f"[{rule}] {message}")
    print(f"{len(faults)} faults")
    return 1 if faults else 0


if __name__ == "__main__":
    sys.exit(main())
