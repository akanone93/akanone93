<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# P2: hand-over to the lead

Branch `feat/p2-care`, built on `feat/p1-access` and holding it: support-1 to -4, trust-1 to -3, onboarding-2 and -3. The notes of the packages (`w3-06`, `w7-02`, `w2-06`) hold the details; the questions of P1 stand in `ready-p1.md`.

## Questions, each with the recommendation

Everything a question touches is refused until it is answered.

| No | Question | Recommendation |
|---|---|---|
| 1 | Is the undo of an emergency stop on the same phone confirmed with `approve` (`trust.md` §4.3) or `approve+` (proofs §10)? Built as `approve` | `approve+` |
| 2 | How do `risk` and the watch get the two staff signatures for a lift in a branch? | Hand the signed evidence on |
| 3 | May a guardian lift a stop from the own phone, or set protections for a ward? | No for the lift, yes for stricter protections |
| 4 | Which right does an employee need to stop, or to lift, for a company? Now `manage` | `manage` |
| 5 | How does `movement` ask who may confirm a payment as trusted person (`TRS-032`)? | A typed function of `trust` |
| 6 | What does `risk.SetProtection` check, when the person confirmed an operation of `trust`? | The content of `trust` |
| 7 | How does a customer pay in the held scope after a trusted person has resigned? | `approve+` and `trust.liftWait`, as `TRS-035` says; needs `movement` |
| 8 | How do staff read the sealed note of a fraud report? | An operation with a right and a reason, recorded |
| 9 | Who may book `provisional_credit` and `compensate`? They check conflicts, no permission | Staff with a right, second person as built |
| 10 | Which operation shows staff the evidence of a dispute? | A new one with a right, recorded |
| 11 | How is a result taken back that was paid and then changed by an appeal? | A second movement by rule, never an edit |
| 12 | How does `trust` name the person when it opens a dispute as `system`? | A field `partyId` for `system` only |
| 13 | Which errors besides `failed_but_charged` count as those of the institution (`SUP-091`)? | A list in the country pack |
| 14 | Operations for: a question to the customer about a complaint, claiming one, naming the staff concerned, giving out a clean file | Add to `support.md` |
| 15 | Who may call `monthly_report`, `retention_due`, `open_cases`? Now functions of the program | The program only |
| 16 | Who approves a data review (`ONB-079`)? Until then a lowered level stays lowered | Staff who review applications |
| 17 | How does a minor begin, how does the guardian join, who proves guardianship (`ONB-060`)? | The guardian begins; staff prove it with a document |
| 18 | Which are the adult steps of `ONB-062`? | Those of the level in the country pack |
| 19 | Who sends the code of the factor `bank_code`? | The bank, through `connectors` |
| 20 | In which states and for which reasons may staff open an image (`ONB-027`)? Now only while the application is open | As built |

## Samples that were corrected

Disputes in `support` follow the requests and answers of the document. In `onboarding`: a second cancel, a second closing and a second capture are refusals; captures name the place; two foreign samples name the party. All of them became stricter.

## Final run on this branch

`cargo fmt --check`, clippy with `-D warnings`, `wallet-registers-check` and `wallet-fakes-check` pass; tests: onboarding 64, trust 77, support 85, fakes 3, none failed. `wallet-errors-check` stays red as described in `ready-p1.md`.

## Weak spots

- Ports of other modules refuse until the program joins them; everything ran against stand-ins. Events that come in (`movement_completed`, `rating_changed`, `case_closed`, card and token events) are not wired.
- The sweeps carry the promise "at once" of `SUP-064`: the program has to run them within seconds.
- `trust` cannot tell a person of a stop before `messages` is joined (`TRS-018`, `TRS-022`).
- Data that an agent captured go to whoever proves the number that the agent typed.
- While a participant is silent, the closing of a customer waits with the wallets restricted, and nobody is alerted.
- The words that look like a secret in `support` have to be configured for every language; there is no limit for the rate of messages.
- `trust/src/lift.rs` has over 500 lines.
