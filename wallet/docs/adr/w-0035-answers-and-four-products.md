<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# W-0035 Questions that the documents answer, and rows for four products

**Status:** Accepted for the first table, whose answers stand in accepted documents. The rows of the second table are proposed until the maintainer answers Q-17 of the [sheet](../../notes/questions-1.md).

## Context

The notes of the building sessions name many questions as waiting for the maintainer. By the rule of [W-0026](w-0026-answers-from-the-documents.md) point 5 all documents were searched first. The four products of [W-0028](w-0028-one-running-system.md) were approved without rows.

## Decision

| Question | Answer | Decided by |
|---|---|---|
| May `risk` call `config.PutTrial`? | Yes, and `pricing-limits` too: each owner of a kind hands in the result for its own kind | `CFG-031`; [risk](../modules/risk.md) §6; [configuration](../modules/configuration.md) §15 |
| May the program `callback` call `connector.ReceiveCallback`? | Yes, this one operation and nothing else | [Module map](../module-map.md) §4; [connectors](../modules/connectors.md) §6 |
| Who calls `movement.Replay`? | The procedure `cell.replay` alone, with two persons, while the cell is `closed` | `MOV-118`; [recovery](../recovery.md) §6 |
| The purpose `permit` of `identity.GetEvidence` | It is registered for `movement`, for the movement that used the approval and has not left | `IDN-078` |
| The old reading of an enrolment in the PIN service | It is removed | [W-0021](w-0021-four-open-accesses.md) point 3 |
| Two events that name personal data | Masked number and file reference are taken out | [W-0021](w-0021-four-open-accesses.md) point 4 |
| "Change PIN" in the USSD menu | The text packs use other words; the check of the page stays | [Reach](../modules/reach.md) §14; [proofs](../contracts/proofs.md) §2.5 |
| Stop orders under `read_only` and `closed` | They are delivered and obeyed at every level; only a lift is refused | `OPS-036`, `TRS-084` |
| Undoing a wrongly recorded death | `party.CancelDeath`: one of the staff asks, a second confirms, back to `restricted` | `PTY-093`; [parties](../modules/parties.md) §14 |
| How `merchants` reaches the tax authority | Through its own call to `tax_documents`; it needs no call to `business` | [Connectors](../contracts/connectors.md), table of types, no. 27; module map §1 |
| Where `cards` gets the margin of an exchange | From `movement`, which books the payment and may ask `pricing-limits`; `cards` gets no new call | Module map §1; `MOV-001` |
| Who sells paid places | Two of the staff set them; the system books no price | [W-0024](w-0024-answers-business.md) no. 9 |
| The file for the insurer of `XU` | `XU` is an invented country, so its format is defined with the step that builds `WAL-095` | [XU](../countries/xu.md) |

Rows for the products:

| Product | Rows | Kept safe by |
|---|---|---|
| Cash from a machine without a card | `CRD-080…086` | One code, one amount, one withdrawal; the hold stays while the outcome is unknown |
| One payment for several sellers | `PMT-090…096` | One confirmation over all parts; each part is a movement of its own |
| A program that pays | `PMT-100…106` | Key and mandate of its own; never PIN, session or approval of the person |
| An adult who acts for another | `PTY-120…127` | Own sign-in, closed list of rights, the owner sees everything and ends it at once |

Operations, errors, events and settings of these rows are added by the step that builds them ([W8-09](../waves/w8.md)).

## Consequences

- The thirteen questions of the first table need no answer any more; 17 stand on the sheet.
- The code follows in the tasks FWA-02, FWA-04 and FWA-10 to FWA-21 of the readiness plan.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| All or nothing for a payment to several sellers | `MOV-081`: the items of a container stand for themselves; one blocked seller would stop the others |
| The program uses the session of the person | Whoever takes over the program would have everything the person has |
| A shared sign-in for a helper | Nobody could tell later who has paid |
