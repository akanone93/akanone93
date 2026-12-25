<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Area money: `feat/wallet-money`

Modules: ledger, wallets, movement, pricing-limits, guard, connectors, watch, settlement, accounts,
transfers, payments, agents, merchants, cards, lending, savings; the crate `tests/payment`.

Last green: `10d7bf13` (before the split). First task: the first two orders, which were stopped half-way.

| No. | Order | Worktree, migrations | Steps | Open rows |
|---|---|---|---|---|
| 1 | `money-3` (half-finished) | `w1-05`, 0070 | first complete payment | — |
| 2 | `accounts-1` (half-finished) | `w3-03`, 0160 | W3-03.1 to .5 | 37 |
| 3 | `settlement-1` | `w4-01`, 0170 | W4-01.1 to .4 | 24 |
| 4 | `wallets-6` | `w1-03`, 0060 | W1-03.1, .3 to .8 | 33 |
| 5 | `connectors-1` | `w1-06`, 0180 | W1-06.1 to .5 | 33 |
| 6 | `watch-1` to write; interface in `drafts/watch` | `w1-10`, 0190 | W1-10.1 to .6 | 29 |
| 7 | `transfers-1` to write | `w3-04`, 0200 | W3-04 | 62 |
| 8 | `payments-1` to write | `w4-02`, 0210 | W4-02 | 60 |
| 9 | `agents-1` to write | `w4-03`, 0220 | W4-03 | 67 |
| 10 | `merchants-1` to write | `w4-04`, 0230 | W4-04 | 71 |
| 11 | second parts: movement, connectors, settlement, accounts, guard, watch, pricing | as above | W1-05, W1-06, W4-01, W3-03, W1-09, W1-10, W1-04 | 170 |
| 12 | cards, lending, savings, agents and merchants (no. 9, 10) are taken by the lead | — | — | — |

An order holds 25 to 35 rows. A module without an interface begins with it:
`wallet/docs/interfaces-howto.md`, then `new-module.py`.

## Needs from the other area

| Need | For | State |
|---|---|---|
| `party`: name and level of a person by ID, for `Directory` | `money-3` | served: `party.GetMasked` (masked name, level) admits `movement` |
| `configuration`: fees and limits as released settings | `money-3` | done: `Reader::limit`, `Reader::fee_ceiling` (`w1-07`); fee schedules need the schema of the kind `fees` from pricing-limits |
