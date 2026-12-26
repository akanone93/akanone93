# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Rows of the module documents, confirmations, and the attacks on the pages of the services."""

import json
import unittest

import check
from test_check import Case, NEW_ID, TRUTH

OPEN_AT_MOST = 35
LOAN = "plugins/loans/pages/loan.page.json"
CARD = "plugins/cards/pages/card.page.json"
CONVERSATION = "plugins/inbox/pages/conversation.page.json"
DEPOSIT = "plugins/save/pages/deposit.page.json"
YEAR = "plugins/insights/pages/year.page.json"


def body(document):
    return document["root"]["slots"]["body"]["slots"]["child"]["slots"]["child"]["children"]


def buttons(document):
    found = [n for n in body(document) if n.get("type", "").endswith("Button")]
    return found + [document["root"]["slots"]["bottomNavigationBar"]["slots"]["child"]["slots"]["child"]["slots"]["child"]]


class Rows(Case):
    def test_the_list_of_open_rows_only_gets_shorter(self):
        self.assertLessEqual(len(TRUTH.open_rows), OPEN_AT_MOST)

    def test_refuses_a_page_without_its_row(self):
        self.edit(CARD, lambda d: d.update(key="secrets"))
        self.refuses("rows", "cards/secrets: no row")
        self.refuses("rows", "cards/card: a row without a page")

    def test_refuses_an_open_row_that_is_built(self):
        truth = check.read_truth()
        truth.open_rows = truth.open_rows | {("cards", "card")}
        self.assertIn(("rows", "cards/card: listed as open but it is built or unknown"), check.check(self.root, truth))

    def test_refuses_a_confirmation_row_without_a_label(self):
        def change(d):
            next(b for b in buttons(d) if "x-confirm" in b)["x-confirm"]["rows"] = [{"key": "nothing", "value": "x"}]

        self.edit(DEPOSIT, change)
        self.refuses("confirm", "the row nothing has no label")

    def test_refuses_a_long_text_on_a_button_or_title(self):
        self.edit("translations/en.json", lambda d: d["messages"].update({k: "word " * 30 for k in d["messages"]}))
        self.refuses("text", "more than 120 characters")


    def test_a_service_shows_only_when_the_capabilities_name_it(self):
        home = json.loads((self.root / "plugins/home/pages/overview.page.json").read_text())
        services = [n for n in body(home) if str(n.get("testId", "")).startswith("service-")]
        self.assertTrue(services)
        for node in services:
            self.assertIn("data.capabilities.value?.features", node["visible"]["$expr"])


class Roles(Case):
    def test_refuses_an_operation_of_an_agent_in_a_plugin_of_customers(self):
        path = "/wallet.v1.AgentService/OpenShift"
        self.edit("plugins/home/plugin.json", lambda d: d["dataSources"][0]["config"].update(path=path))
        self.refuses("operation", "agent.OpenShift")


class Attacks(Case):
    def test_refuses_a_loan_page_that_computes_a_rate(self):
        self.add_node(LOAN, {"type": "Text", "props": {"data": {"$expr": "params.cost * 12 / params.amount"}}})
        self.refuses("compute", "loan.page.json")

    def test_refuses_a_card_page_that_shows_a_full_number(self):
        self.add_node(CARD, {"type": "Text", "props": {"data": {"$expr": "page.fullNumber"}}})
        self.refuses("card", "a secret or a card number")

    def test_refuses_a_card_number_revealed_outside_the_sealed_view(self):
        self.add_node(CARD, {"type": "MaskedText", "props": {"value": "1234", "revealable": True}})
        self.refuses("card", "outside the sealed view")

    def test_refuses_a_support_page_that_asks_for_a_pin(self):
        def change(d):
            key = next(n for n in body(d) if n.get("type") == "TextField")["props"]["decoration"]["labelText"]["$t"]
            self.edit("translations/en.json", lambda t: t["messages"].update({key: "Your PIN"}))

        self.edit(CONVERSATION, change)
        self.refuses("pin", "asks for a secret")

    def test_refuses_a_savings_payment_that_can_be_repeated_after_a_lost_answer(self):
        def change(d):
            for button in buttons(d):
                button.get("props", {}).pop("enabled", None)

        self.edit(DEPOSIT, change)
        self.refuses("repeat", "sent again after a lost answer")

    def test_refuses_a_payment_that_a_retry_sends_on_its_own(self):
        def change(d):
            steps = next(b for b in buttons(d) if "x-confirm" in b)["events"]["onPressed"]["steps"]
            error = next(n for n in body(d) if n.get("testId") == "state-error")
            error["events"] = {"onRetry": {"steps": steps}}

        self.edit(DEPOSIT, change)
        self.refuses("repeat", "without the person")

    def test_refuses_a_tip_that_opens_a_foreign_address(self):
        step = {"action": "openUrl", "id": NEW_ID, "input": {"url": "https://tips.invalid/more"}}
        self.add_node(YEAR, {"type": "TextButton", "events": {"onPressed": {"steps": [step]}}})
        self.refuses("link", "action openUrl")
        self.refuses("link", "holds an address")


if __name__ == "__main__":
    unittest.main()
