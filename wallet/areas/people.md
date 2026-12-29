<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Area people: `feat/wallet-people`

Modules: parties, identity, pin, consent, risk, staff, configuration, messages, onboarding, support,
operations, insights, trust, reach, reporting, marketplace, business, migration.

Last green: `10d7bf13` (before the split). First task: the first three orders, which were stopped half-way.

| No. | Order | Worktree, migrations | Steps | Open rows |
|---|---|---|---|---|
| 1 | `onboarding-1` (half-finished) | `w2-06`, 0150 | W2-06.1 to .4 | 37 |
| 2 | `identity-6` (half-finished) | `w2-03`, 0080 | W2-03.6, .8 to .14 | 35 |
| 3 | `consent-2` (half-finished) | `w2-02`, 0130 | W2-02.4 to .6 | 24 |
| 4 | `risk-3` | `w2-04`, 0140 | W2-04.7 to .9 | 21 |
| 5 | `staff-3` | `w1-08`, 0110 | W1-08.4 to .7 | 24 |
| 6 | `config-messages-1` to write: findings of configuration, messages, parties; the needs of the area money | `w1-07`, 0100, 0120, 0090 | `open-findings.md` | few |
| 7 | `support-1` to write | `w3-06`, 0270 | W3-06 | 35 |
| 8 | `operations-1` to write | `w3-05`, 0280 | W3-05 | 65 |
| 9 | `trust-1` to write | `w7-02`, 0290 | W7-02 | 57 |
| 10 | `onboarding-2` to write | `w2-06`, 0150 | W2-06.5 to .8 | 23 |
| 11 | `insights-1`, `reporting-1` to write | 0300, 0310 | W7-01, W7-05 | 83 |
| 12 | `reach-1`, `business-1`, `migration-1`, `support-2` | 0320, 0340, 0350, 0270 | W3-07 and W7-04, W6-04, W8-01, W7-03 | 223 |
| — | `market-1` and the rest of the marketplace: built by the lead session, not by this area | `w6-05`, 0330 | W6-05 | 67 |

An order holds 25 to 35 rows. A module without an interface begins with it:
`wallet/docs/interfaces-howto.md`, then `new-module.py`.

## Needs from the other area

| Need | For | State |
|---|---|---|
| `movement`: in the transaction that completes a movement resting on a person's approval, call `tx.seal_proof(movement, sealed)` of `kit-db` with the evidence of [proofs](../docs/contracts/proofs.md) §2.2 sealed to the proof key of the watch | The watch judges a completed movement without it as `unproven` and stops its accounts (`SAF-010`, `SAF-019`) | open |
