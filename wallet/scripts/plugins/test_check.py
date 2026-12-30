# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Each rule of the checker has a wrong example that it refuses."""

import json
import shutil
import tempfile
import unittest
from pathlib import Path

import check
from project import walk

PLUGINS = check.WALLET / "plugins"
TRUTH = check.read_truth()
NEW_ID = "01d0c450-6c00-7000-9000-ffffffffffff"


class Case(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name) / "plugins"
        shutil.copytree(PLUGINS, self.root)

    def edit(self, name, change):
        path = self.root / name
        document = json.loads(path.read_text())
        change(document)
        path.write_text(json.dumps(document))

    def add_node(self, page, node):
        def change(document):
            body = document["root"]["slots"]["body"]["slots"]["child"]["slots"]["child"]
            body["children"].append({"id": NEW_ID, **node})

        self.edit(page, change)

    def refuses(self, rule, part, live=False):
        faults = check.check(self.root, TRUTH, live)
        self.assertTrue(any(r == rule and part in m for r, m in faults), f"{rule} {part}: {faults}")


ACCESS = "plugins/access/plugin.json"
HOME = "plugins/home/pages/overview.page.json"
HOME_PLUGIN = "plugins/home/plugin.json"
DEVICES = "plugins/security/pages/devices.page.json"


class Calls(Case):
    def test_the_delivered_plugins_pass(self):
        self.assertEqual(check.check(self.root, TRUTH), [])

    # Verifies: PLT-007.
    # Example: PLT-007/a.
    def test_refuses_an_unsealed_call_and_names_file_and_source(self):
        self.edit(ACCESS, lambda d: d["dataSources"][0].pop("x-transport"))
        self.refuses("sealed", f"{ACCESS}: data source devices")

    # Verifies: PLT-007.
    def test_refuses_a_direct_way_and_another_address(self):
        self.edit(ACCESS, lambda d: d["dataSources"][0].update(route="direct"))
        self.edit(ACCESS, lambda d: d["dataSources"][1]["config"].update(baseUrl="otherUrl"))
        self.refuses("sealed", "data source devices")
        self.refuses("sealed", "data source questions")

    # Verifies: PLT-007.
    def test_refuses_an_operation_of_staff(self):
        path = "/wallet.v1.IdentityService/UnblockAccess"
        self.edit(ACCESS, lambda d: d["dataSources"][0]["config"].update(path=path))
        self.refuses("operation", "identity.UnblockAccess")

    def test_refuses_an_unknown_operation_and_field(self):
        self.edit(ACCESS, lambda d: d["dataSources"][0]["config"].update(path="/wallet.v1.IdentityService/ListAll"))
        self.edit(HOME_PLUGIN, lambda d: d["types"][0]["fields"].append({"name": "secretSum", "type": "string"}))
        self.refuses("operation", "no operation")
        self.refuses("contract", "has no field secretSum")

    # Verifies: PLT-085.
    def test_refuses_a_call_that_needs_a_confirmation_without_one(self):
        def change(page):
            for item in walk(page):
                item.pop("x-confirm", None)

        self.edit("plugins/access/pages/payer-code.page.json", change)
        self.refuses("confirm", "needs a confirmation")


class Pages(Case):
    # Verifies: PLT-024.
    def test_refuses_a_pin_field(self):
        for widget in ("SecurePinPad", "SecureTextField", "TextFormField"):
            self.add_node("plugins/access/pages/sign-in.page.json", {"type": widget})
            self.refuses("widget", widget)

    def test_refuses_a_code_field_that_takes_a_pin(self):
        event = {"steps": [{"action": "setState", "id": "w", "input": {"path": "page.pin", "value": {"$expr": "event"}}}]}
        self.add_node("plugins/access/pages/sign-in.page.json", {"type": "OtpInput", "events": {"onCompleted": event}})
        self.refuses("pin", "OtpInput may only fill")

    # Verifies: PLT-033.
    def test_refuses_a_balance_that_is_not_sensitive(self):
        def change(plugin):
            for item in walk(plugin["types"]):
                if item.get("name") == "totals":
                    del item["sensitive"]

        self.edit(HOME_PLUGIN, change)
        self.refuses("sensitive", "totals")

    def test_refuses_a_full_card_number(self):
        self.add_node(HOME, {"type": "Text", "props": {"data": {"$expr": '"4111 1111 1111 1111"'}}})
        self.add_node(DEVICES, {"type": "Text", "props": {"data": {"$expr": "item.cardNumber"}}})
        self.refuses("card", "full card number")
        self.refuses("card", "reads a secret or a card number")

    # Verifies: PLT-032.
    def test_refuses_a_page_that_is_not_secure(self):
        self.edit(DEVICES, lambda d: d.pop("security"))
        self.refuses("secure", "devices")

    # Verifies: PLT-034.
    def test_refuses_a_page_without_one_of_the_states(self):
        for test in ("state-loading", "state-empty", "state-error", "state-offline", "state-denied"):
            shutil.copy(PLUGINS / DEVICES, self.root / DEVICES)

            def change(page, test=test):
                for item in walk(page):
                    if item.get("testId") == test:
                        item["testId"] = "other"

            self.edit(DEVICES, change)
            self.refuses("states", test)

    # Verifies: PLT-063.
    def test_refuses_money_actions_that_work_offline(self):
        def change(page):
            for item in walk(page):
                if item.get("x-movesMoney"):
                    item["props"].pop("enabled")

        self.edit(HOME, change)
        self.refuses("offline", "moves money")

    def test_refuses_an_amount_computed_on_the_phone(self):
        self.add_node(HOME, {"type": "Text", "props": {"data": {"$expr": "string(item.total + item.total)"}}})
        self.refuses("compute", "computes")

    def test_refuses_a_sentence_outside_the_translations(self):
        self.add_node(HOME, {"type": "Text", "props": {"data": "Pay now"}})
        self.add_node(DEVICES, {"type": "Text", "props": {"data": {"$expr": '"All is well"'}}})
        self.refuses("text", "data holds a sentence")
        self.refuses("text", "expression holds a sentence")

    def test_refuses_a_language_with_a_missing_text(self):
        self.edit("translations/ar.json", lambda d: d["messages"].popitem())
        self.refuses("text", "has no text")


class Release(Case):
    # Verifies: PLT-037.
    def test_refuses_a_variant_that_hides_a_fee(self):
        self.edit("translations/keys.json", lambda d: d["keys"].append({"id": NEW_ID, "key": "home.fee"}))
        for locale in ("en", "ar"):
            self.edit(f"translations/{locale}.json", lambda d: d["messages"].update({NEW_ID: "Fee"}))
        fee = {"id": NEW_ID[:-1] + "e", "type": "Text", "props": {"data": {"$t": NEW_ID}}}
        self.add_node(HOME, {"type": "Column", "children": [fee], "variants": [{"key": "b"}]})
        self.refuses("variant", "marked element")

    # Verifies: PLT-025.
    def test_refuses_a_push_text_with_a_name(self):
        row = {"id": NEW_ID, "key": "push.news"}
        self.edit("translations/keys.json", lambda d: d["keys"].append(row))
        for locale in ("en", "ar"):
            text = "There is news from {app} for {name}"
            self.edit(f"translations/{locale}.json", lambda d: d["messages"].update({NEW_ID: text}))
        self.refuses("push", "news")

    def test_refuses_a_link_to_a_foreign_address(self):
        step = {"action": "openUrl", "id": "o", "input": {"url": "https://elsewhere.invalid"}}
        self.add_node(HOME, {"type": "TextButton", "events": {"onPressed": {"steps": [step]}}})
        self.edit(HOME_PLUGIN, lambda d: d["capabilities"].update(networkDomains=["elsewhere.invalid"]))
        self.refuses("link", "action openUrl")
        self.refuses("link", "holds an address")
        self.refuses("link", "another address")

    # Verifies: PLT-031.
    def test_refuses_a_plugin_without_an_interface_version(self):
        self.edit(ACCESS, lambda d: d.pop("x-interfaceVersion"))
        self.refuses("version", "interface version")

    def test_refuses_for_live_what_the_platform_does_not_carry_out(self):
        for function in ("sealed-calls", "secret-input", "confirmation", "money-form"):
            self.refuses("live", f"waits for {function}", live=True)

    def test_refuses_a_declaration_without_its_file(self):
        (self.root / "platform/secret-input.json").unlink()
        self.refuses("live", "secret-input has no declaration")

    def test_a_flag_in_a_file_does_not_open_live(self):
        self.edit("platform/sealed-calls.json", lambda d: d.update(available=True))
        self.refuses("live", "waits for sealed-calls", live=True)


if __name__ == "__main__":
    unittest.main()
