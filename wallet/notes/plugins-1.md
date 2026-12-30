<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Plugins, first step: access, security, starter, home

## State

- `wallet/plugins` is one platform project. The documents are the source and are edited as such.
- Checker: `wallet/scripts/plugins/check.py` (standard library). Tests: `test_check.py`.
- Run: `make -f mk/wallet-plugins.mk wallet-plugins-check PLUX=<plux>`; `wallet-plugins-build`
  takes `WALLET_ENV=test|live`. `live` is refused today.

## Proven

- Validation of the platform without errors, all rules of the checker with a wrong example each.

## Not proven

- No page has run on a device. Accessibility by a person, speed budgets, USSD, simple mode's
  text size and the offer at sign-up (`RCH-043`) are not built or not tested.
- Labels of the rows of a confirmation (`confirm.<key>`) are not checked; titles of acts are.
- Arabic texts are drafts (`translated`, not `approved`).

## Next

- Add `wallet-plugins` to `MK_FRAGMENTS` of the root Makefile and to CI (outside this package).
- Operations of pricing in `wallet/proto`, then `starter/fees` and `security/limits`.
- A customer operation that names the end of the quiet period, for `security/safety`.
- `message.RegisterPushAddress` when the platform names its event for the push address.
- A form of money for the platform (request to write), then remove `money-form.json`.
- Buttons send, pay and cash lead nowhere until those plugins exist.
- `starter/language`, `starter/help`, `home/practice`: later steps.

## Traps

- A new widget, action or `x-` key is refused until it stands in `rules.py`.
- The platform requires every type and mock to be exact; a read with `asOf` needs the offline
  banner that shows it.
