# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Rules of the pages and texts."""

import re

from project import expressions, nodes, steps, strings, walk

WIDGETS = set(
    "Scaffold AppBar Text SingleChildScrollView Padding Column FilledButton OutlinedButton TextButton SizedBox "
    "SkeletonLoader EmptyState ErrorState OfflineBanner MoneyText ForEach ListTile PhoneInput OtpInput QrScanner "
    "QrCodeView CountdownTimer AmountInput TextField SwitchListTile RadioListTile ConsentCheckbox SafeArea "
    "DualCalendarDatePicker QuantityStepper MaskedText".split()
)
ACTIONS = {"setState", "navigate", "apiCall", "showSnackbar", "refreshData", "stop", "delay"}
EXTENSIONS = {"x-transport", "x-secretInput", "x-confirm", "x-faceCapture", "x-noContract", "x-movesMoney", "x-interfaceVersion", "x-plux-marked"}
INPUTS = {
    "PhoneInput": {"phone", "newPhone", "customerPhone"},
    "OtpInput": {"smsCode", "phoneCode", "payerCode"},
    "AmountInput": set("ceiling amount above contribution limitPayment limitDay limitMonth "
        "openingCount openingCountTyped closingCount closingCountTyped limitPerService limitPerDay floor tip cashEntered cashEnteredTyped".split()),
    "TextField": set(
        "answersRef category code currency deliveryBranchCode designCode details disclosureVersion entryId eventDate "
        "firstPaymentWait groupId hardshipId kind lastFour messageId movementIds nameForm nameRef note partyId "
        "policyId preferredName productCode purpose query quoteRef reasonCode recordId recurringId relationId "
        "requestId search sourceRef terms textId textVersion tipCode topic trustedPartyId voteId walletId windowCode "
        "budgetId quoteId agentId accountId businessDate classCode codeId envelopeNumber fileId invoiceId "
        "mandateId movementId points outletId outletNumber period requestId shiftId target toOutletId "
        "accountNumber walletNumber bankCode receiverName country method payeeId purposeCode relationCode reference "
        "productId till receiptCode shopName shopAddress publicNameForm".split()
    ),
}
SECRET_NAME = re.compile(r"(?i)pin(?!State|SetAt)([A-Z_]|$)|passw|passcode|secret|cvv|cvc|card_?number|fullNumber|\bpan\b")
PERSONAL = re.compile(r"(?i)(balance|amount|total|ceiling|phone|smscode|webnumber|digits|^scan$|name|place|browser|number|sessionid|toref|actingfor|credentialid|reference)")
CARD = re.compile(r"(?<![\w-])(?:\d[ -]?){12,18}\d(?![\w-])")
TEXT_PROPS = {"data", "title", "message", "label", "labelText", "hintText", "retryLabel", "semanticLabel", "statusLabel", "semanticsLabel", "invalidMessage", "hint"}
COMPUTE = re.compile(r"[-+*/%]|\b(mul|div|add|sub|decimal|money|int|double|round|sum|amount|floor|ceil|abs)\s*\(")
LITERAL = re.compile(r'"(?:[^"\\]|\\.)*"|\'(?:[^\'\\]|\\.)*\'')
STATES = {"state-loading": "SkeletonLoader", "state-empty": "EmptyState", "state-error": "ErrorState", "state-offline": "OfflineBanner", "state-denied": "EmptyState", "state-unknown": "Text"}
MARKED_KEY = re.compile(r"(^|[.-])(fee|fees|charge|charges|tax|warning|legal|terms|confirm|nobody-asks)([.-]|$)")


def check_vocabulary(where, page, faults):
    for node in nodes(page):
        if node.get("type") not in WIDGETS:
            faults.append(("widget", f"{where}: widget {node.get('type')} is not allowed"))
    for step in steps(page):
        if step["action"] not in ACTIONS:
            faults.append(("link", f"{where}: action {step['action']} is not allowed"))
    for item in walk(page):
        for key in item:
            if key.startswith("x-") and key not in EXTENSIONS:
                faults.append(("widget", f"{where}: {key} is not known"))
    if "forms" in page or "dataSources" in page:
        faults.append(("pin", f"{where}: a page has no form and no data source of its own"))


def check_input(where, node, faults):
    allowed = INPUTS.get(node.get("type"))
    if allowed is None:
        return
    written = {s["input"].get("path", "").removeprefix("page.") for s in steps(node.get("events", {})) if s["action"] == "setState"}
    if not written or written - allowed:
        faults.append(("pin", f"{where}: {node['type']} may only fill {sorted(allowed)}"))


def check_secrets(where, document, page, faults):
    declared = [*page.get("state", []), *page.get("params", [])]
    declared += [f for t in document.get("types", []) for f in t["fields"]]
    for item in declared:
        if SECRET_NAME.search(item["name"]):
            faults.append(("pin", f"{where}: {item['name']} would hold a secret or a card number"))
    for expression in expressions(page):
        if SECRET_NAME.search(LITERAL.sub("", expression)):
            faults.append(("card", f"{where}: an expression reads a secret or a card number"))
    for node in nodes(page):
        check_input(where, node, faults)


def check_cards(name, document, faults):
    if any(CARD.search(text) for text in strings(document)):
        faults.append(("card", f"{name}: holds what looks like a full card number"))


def check_sensitive(where, truth, declared, faults):
    for item in declared:
        kind = item["type"].removesuffix("?").removeprefix("list<").removesuffix(">")
        marked = any(item["name"] in fields and fields[item["name"]].personal for fields in truth.messages.values())
        plain = kind in ("string", "money", "int", "decimal")
        if (kind == "money" or plain and (PERSONAL.search(item["name"]) or marked)) and item.get("sensitive") is not True:
            faults.append(("sensitive", f"{where}: {item['name']} is not marked sensitive"))


def check_secure(where, plugin, page, faults):
    private = plugin.key != "starter" or any(i.get("sensitive") for i in [*page.get("state", []), *page.get("params", [])])
    if private and page.get("security", {}).get("secure") is not True:
        faults.append(("secure", f"{where}: the page is not marked secure"))


def read_sources(page):
    return {m for e in expressions(page) for m in re.findall(r"\bdata\.(\w+)", e)}


def check_states(where, document, page, faults):
    found = {n.get("testId"): n for n in nodes(page)}
    for test, widget in STATES.items():
        node = found.get(test, {})
        props = node.get("props", {})
        shown = node.get("visible") or props.get("visible")
        constant = test == "state-empty" and shown == {"$expr": "false"}
        if node.get("type") != widget or not isinstance(shown, dict) or "$expr" not in shown or (shown["$expr"] == "false" and not constant):
            faults.append(("states", f"{where}: {test} is missing"))
    message = found.get("state-error", {}).get("props", {}).get("message", {})
    if "code" not in message.get("args", {}):
        faults.append(("states", f"{where}: the error state shows no code"))
    types = {t["name"]: {f["name"] for f in t["fields"]} for t in document.get("types", [])}
    sources = {s["name"]: s for s in document.get("dataSources", [])}
    for source in read_sources(page):
        kind = sources.get(source, {}).get("type")
        times = [n.get("props", {}).get("message", {}).get("args", {}).get("time", {}).get("$expr", "") for t, n in found.items() if str(t).startswith("state-offline-at")]
        if "asOf" in types.get(kind, set()) and not any(f"data.{source}.value.asOf" in time.replace("?.", ".") for time in times):
            faults.append(("states", f"{where}: offline shows no time of the last values of {source}"))


def moves_money(node):
    keys = [s["input"].get("operation", "") for s in steps(node.get("events", {})) if s["action"] == "apiCall"]
    return node.get("type", "").endswith("Button") and any(k.startswith("movement.") or k.endswith(".createPayerCode") for k in keys)


def check_money(where, project, page, faults):
    for node in nodes(page):
        label = node.get("slots", {}).get("child", {}).get("props", {}).get("data", {})
        key = project.keys.get(label.get("$t"), {}).get("key") if isinstance(label, dict) else None
        if moves_money(node) or key in ("home.send", "home.pay", "home.cash"):
            enabled = node.get("props", {}).get("enabled", {}).get("$expr", "")
            if node.get("x-movesMoney") is not True or "page.failureKind" not in enabled:
                faults.append(("offline", f"{where}: an action that moves money stays enabled without a connection"))
    for expression in expressions(page):
        if COMPUTE.search(LITERAL.sub("", expression)):
            faults.append(("compute", f"{where}: the phone computes in {expression!r}"))


def marked(project, node):
    for item in walk(node):
        if item.get("type") == "MoneyText" or {"x-confirm", "x-movesMoney", "x-plux-marked"} & set(item):
            return True
        if "$t" in item and MARKED_KEY.search(project.keys.get(item["$t"], {}).get("key", "")):
            return True
    return any(re.search(r"(?i)fee|charge|total|warning", e) for e in expressions(node))


def check_variants(where, project, page, faults):
    for item in walk(page):
        if {"variants", "experiment"} & set(item) and marked(project, item):
            faults.append(("variant", f"{where}: a variant touches a marked element"))


def check_texts(where, page, faults):
    for node in nodes(page):
        for name, value in [*node.get("props", {}).items(), *node.get("semantics", {}).items()]:
            if name in TEXT_PROPS and isinstance(value, str) and node.get("type") != "QrCodeView":
                faults.append(("text", f"{where}: {name} holds a sentence outside the translations"))
    for step in steps(page):
        if step["action"] == "showSnackbar" and "$t" not in step["input"].get("message", {}):
            faults.append(("text", f"{where}: a message is not a translation"))
    for expression in expressions(page):
        if any(re.search(r"\s|[^\x00-\x7f]", text[1:-1]) for text in LITERAL.findall(expression)):
            faults.append(("text", f"{where}: an expression holds a sentence"))


def check_links(where, document, routes, faults):
    if any("://" in text or text.startswith("www.") for text in strings(document)):
        faults.append(("link", f"{where}: holds an address"))
    for step in steps(document):
        if step["action"] == "navigate" and step["input"].get("route") not in routes:
            faults.append(("link", f"{where}: leads to a page that is not part of the app"))
