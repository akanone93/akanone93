<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Open findings, kept for the reviews

The independent reviews are parked until the functions of a group are built (maintainer,
2026-12-24). Nothing here is dropped: a finding leaves this list only with the commit that
closes it. No real money moves before the list is empty and the reviews are done.

| Part | Finding | Goes into |
|---|---|---|
| every part | Independent review, mutation run, load measurement, `suite::run` on the real module | end of the group |
| guard | Owner notice only recorded; company rules refused; the signed permit holds the unkeyed `to_hash`; the gate has no transport, no lifts and does not compare the number of the outlet; second review | guard, next part |
| watch, gate, PIN service, tap | No `main`: transport, key service and archive are missing, so they refuse to start | frame, next part |
| movement | Does not call `tx.seal_proof` yet: the watch gives no proof for real movements | area money |
| every module | No module calls `record` for a used pass yet: a pass counts more than once within its 60 s | each module |
| proofs | 29 changes of the code that no test notices | review of proofs |
| movement | Joint wallet refused for jobs, mandates and second persons; the booking names `movement`, not the customer | wallets and movement, next part |
| risk | One person releases any amount; a rule check became looser; fixed deadlines; screening decisions untested | risk part 3 (ordered) |
| staff | The right of the signers of settings is not checked | staff part 3 (ordered) |
| staff | No way for the certificate of the computer; limits count per person, not per network | portal part |
| ussd | The menu page `1 Change PIN` (reach.md §15) asks for a word that proofs.md §2.5 keeps off every page without a signed content: the page is refused until the maintainer rewords one of them. The program and image `ussd` (`PLT-089`) belong to the platform | maintainer, platform |
| configuration | `risk` may not call `config.PutTrial`, so releases with `risk_rules` stay refused; no operation shows pack differences; no program wires `PersonValues`; fee schedules and `minor:XXX` pack units are missing | maintainer (access), pricing-limits |
| configuration | Ed25519 stands in for the security keys of staff | with staff |
| connectors | Every country's weekend is taken as Saturday and Sunday, holidays are unknown: the business days must come from the calendar of the country pack | connectors part 3 |
| cards | Day and month of a card limit are those of UTC, not of the institution's calendar; a hold that ends (`CRD-017`), the 5 s of `CRD-030` and the race of a late answer (`CRD-042`) are not proven; no adapters for its ports | cards part 2 |
| connectors | A delivery names no target, so any active target of the caller counts (field in `connector.StoreCall`); a changed line of a file comes without its earlier value; no queue and breaker for each target (`CNX-076`); reports, lists and conformance runs not built; the real module does not run the suite | connectors part 3 |
| messages | The words of each language are not yet delivered with the text packs | configuration and reach |
| consent | Few tests (`suite::run`, repeats, deadlines, approval) | consent part 2 (ordered) |
| parties | `PTY-001` not met: `account.link.nickname` and `message.message.values` are `personal` in `core` | accounts, messages, maintainer |

Waiting for the maintainer: undoing a wrongly recorded death (`PTY-093`), the purpose `permit` of
`identity.GetEvidence` (`IDN-078`), who may call `consent.SubmitPart`.

## PIN service: an old reading of the enrolment (found 2026-12-24)

- `guard/pin/src/content.rs`, `with_entry`: since `proofs` knows the member `hash` of `phone_add`, this second reading is not needed. It still accepts an enrolment with `hash` whose reference is no registration, which [proofs](../docs/contracts/proofs.md) (row `phone_add`) refuses. Remove it; a test must show the refusal. Waits for the maintainer (`wallet/AGENTS.md`: changes to PIN).

## Permissions that only widen an answer (found 2026-12-24)

- `wallet.ops.view.protected`, `wallet.report.confidential` and `wallet.report.secret` stand in the documents, but no declaration can name a permission that only widens the answer of an operation. The modules read them from the signed rights; if the frame signs only declared permissions, these records and reports stay refused. Teach the declaration such a permission (frame, next order).

## Guard: size (found 2026-12-24)

- The guard has 7,822 of 8,000 lines (`GRD-044`). Company rules, `GRD-061` and the learning after a restore (`GRD-053`) are missing and need more; a larger program needs a decision record.
