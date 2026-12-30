<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# W-0027 Answers to the open questions of money, partners and products

**Status:** Accepted, 2026-12-29. Every answer was looked for in the documents first ([W-0026](w-0026-answers-from-the-documents.md) point 5); the place that decides is named. Points marked "stricter" choose the safer reading where the text leaves room; the maintainer can change them.

## Context

The tasks M1 to M4 left questions behind and kept the operations concerned refused. Most of them are answered by documents that the asking task had not read.

## Decision

| # | Question | Answer | Decided by |
|---|---|---|---|
| 1 | May an agent pay for a customer from the outlet's float? | Yes, for bills, airtime and `claim_transfer`. The person has the right `assist`, the service is in the outlet's class, the source is the float of the own outlet and never a wallet of the customer, the limits of the assistant hold, and the agent confirms as for every movement. `transfer.Prepare` takes the caller `agent` for `claim_transfer` alone | `AGT-081`, `AGT-082`; [payments](../modules/payments.md) §6, caller `agent`; [movement](../modules/movement.md) §15, `claim_transfer` |
| 2 | A customer's stop code on an outlet's screen before the protected input exists? | Wait for CR-0012. The check of the plugins is not loosened. Until then the outlet page shows how the customer stops from the own number by USSD or through the help line | [Trust](../modules/trust.md) §4.1; stricter |
| 3 | Which library makes PDFs, which key seals them? | `krilla` and `parley`, with `qrcode`, only in the part `worker` and only after their safety check. The key is K-27: one for each module that issues documents, in the key service, PAdES | [W-0013](w-0013-dependencies.md) §2, §7; [security](../security.md) §3.2 |
| 4 | Which approval ends a payout account? | The owner's session, checked by `settlement` from the pass. Built since 2026-12-25 | [W-0021](w-0021-four-open-accesses.md) point 1 |
| 5 | By which address does `ACC-044` count? | By the keyed hash of the network address that the edge sets (header `wallet-network`). Without it all callers share one count | [W-0022](w-0022-answers-people.md) P1 no. 12 |
| 6 | May `account_bank_link` be confirmed by a person? | Yes, and with it every operation whose declaration names `change:<subject>:<type>`: the closed list of `wallet/proofs` has to be equal to all declarations | [Proofs](../contracts/proofs.md) §2.1 |
| 7 | Who may read a payment that waits for a second holder, or a claim that waits for its receiver? | Whoever is asked to decide, through `movement.Get` and `List`, only while it waits, and only the content to be confirmed | `MOV-052`, `TRF-024` |
| 8 | May a guardian close a child's wallet? | No, only staff | [Wallets](../modules/wallets.md) §14 |
| 9 | How does `wallet.SetHolders` say "no other holder"? | By a new field of its own, never by an empty list; all holders confirm | `WAL-042`, `DLV-005`; stricter |
| 10 | Who may read `movement.GetState`? | The modules named in its row, each only for quotes it asked for | `MOV-096`, [movement](../modules/movement.md) §6 |
| 11 | Which module starts a movement that rests on a rule? | Only the one that the documents name for the type; for `dormancy_transfer` it is `settlement` | [Wallets](../modules/wallets.md) §4 |
| 12 | Which right lets a person act for others, and for whom do `agent`, `business`, `system` act? | The tables of rights: `agents` §2.5, `merchants` §10.2, `business` §10.2, checked with `party.CheckRight`. `system` acts only under a schedule, mandate or permission that the engine holds | `MER-016`, `BUS-019`, `MOV-053` |
| 13 | May a cashier refund? | Yes, with the right `refund`, within the person's limits and with the person's approval | `MER-061` |
| 14 | How does a refusal name several fields? | As a list of at most 20 names from the registers, never free text; a new kind of value in the error, added beside the present ones | `TRF-031`, `ARC-058` |
| 15 | Which cut-off sets the day of execution? | The one of the network that the route uses, from the document `calendar`; without it money to other banks stays refused | `CFG-100`, `MOV-006` |

## Still open; refused until answered

| Question | What was read | Who |
|---|---|---|
| When is a session fresh enough for a pick-up code (`TRF-033`)? | transfers, identity §6 to §9, security | Leading session, with sign-in |
| Which act approves a separate `fee`? | proofs §2, `MOV-105`, `ACC-056`, `CRD-013` | Leading session, with proofs |
| Who may debit a linked bank account (`TRF-028`)? The list of the core names no kind of holding | accounts §2, connector types §2 | Leading session |
| Who owns the claim for money that is gone (`MOV-043`)? | movement, support, settlement §5, cards | Leading session |
| How is the outside account of an heir checked (`WAL-071`)? | wallets §5, connectors, parties | Leading session |

## Consequences

- `transfers.md` and the declaration of `transfer.Prepare` get the caller `agent` with the code of `AGT-082`.
- The answers are built by the tasks of [finish.md](../../areas/finish.md); no. 6 belongs to the leading session, because it changes `wallet/proofs`.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| A field for the stop code on the outlet page now | It teaches customers to give codes to others, and the plugin could read it |
| One document key for the cell | A module taken over could issue documents of all others |
| Letting every holder read all payments of the others | More than `MOV-052` needs |
