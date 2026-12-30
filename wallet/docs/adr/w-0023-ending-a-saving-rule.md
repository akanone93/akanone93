<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# W-0023 Ending a saving rule needs the PIN, pausing does not

**Status:** Accepted, 2026-12-26, by the maintainer.

## Context

`savings.md` §6 left open whether the owner may end a rule with a session alone. The rules of the countries differ:

- India: any change or withdrawal of a standing payment needs a second factor ([RBI, Digital Payments – E-mandate Framework, 2026](https://www.rbi.org.in/Scripts/BS_ViewMasDirections.aspx?id=13374)). Apps for UPI ask for the UPI PIN to revoke a mandate.
- European Union: the technical standard names strong authentication for creating, changing and first starting a series ([2018/389, Article 14](https://www.legislation.gov.uk/eur/2018/389/article/14/data.html)). It does not name ending one, and forbids no second factor there.

These rules speak of payments to others; a saving rule moves money between pots of the same person. The stricter reading is taken, so that one way serves in every country.

## Decision

`savings.EndRule` needs `approve`. Pausing a rule needs a session only and stops the money at once, also while the PIN is locked. Resuming needs `approve`, as before.

## Consequences

- Somebody who holds an open phone cannot delete a rule for good.
- The right to stop at any time is kept by the pause; the app offers it beside "End".
- Closing a goal, the handover at full age and an emergency stop go on ending rules by themselves.
