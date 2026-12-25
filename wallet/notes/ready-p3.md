<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# P3: hand-over to the lead

Branch `feat/p3-business`: `business` (0340 to 0347, 42 of 79 `WIP`), `marketplace` (0336 to 0339, 66 of 67, of them 26 new), `insights` (0300 to 0309, 37 of 40). The notes `w6-04`, `w6-04b`, `w6-04c`, `w6-05` and `w7-01` hold the details.

## Not built, all still `SPEC` and refused

The work was cut short on purpose: the user asked to finish at once. The order `o-business-5.md` describes the rest.

- Business, sign-in and rights: `BUS-003`, `BUS-015` to `BUS-019`, `BUS-110`, `BUS-111`, `BUS-113` to `BUS-116`. Of these the second administrator and the waiting time of a single owner are built and tested in part.
- Business, orders and suppliers: `BUS-021`, `BUS-023`, `BUS-025`, `BUS-027`, `BUS-061`, `BUS-062`.
- Business, files and salaries: `BUS-030` (only the own template is read, not `pain001` or a spreadsheet), `BUS-031`, `BUS-032`, `BUS-037` (a line can be left out, not changed), `BUS-042` to `BUS-045` (state `scheduled`, answer file, repeat of failed lines, stop) and `BUS-050` to `BUS-052` (salaries).
- Business, charge of a collection: `BUS-084`, `BUS-085`. Technical users: `BUS-100` to `BUS-102`. Closing, change of owner and USSD: `BUS-120` to `BUS-122`.
- Marketplace: `MKT-125`; paid places of `MKT-060` (`paid` is always false).
- Insights: `INS-061`, `INS-062`, `INS-071`.

## Questions, each with the recommendation

| No | Question | Recommendation |
|---|---|---|
| 1 | `RemoveUser` is in no row of business.md §10.2: add it to `company.user`? | Yes |
| 2 | §2.3 names no service for the right `company.debits` | Add one |
| 3 | `support.UploadFile` is written with its module in §10.2, because the bare name opened `business.UploadFile` to every active user. Keep? | Yes |
| 4 | How does a company come back to `single_owner`? No operation does it except `ResetAdministrator` | An own operation under `BUS-015` |
| 5 | Dates and ages are counted in UTC: a time zone setting? | Yes |
| 6 | `BUS-021`, `027`, `061`, `062` need fields and events that the interface lacks | Add them |
| 7 | `BUS-084`, `085`: is a charge a file of the kind collections with the approvals of a payment file? | Yes |
| 8 | The link of a cancelled invoice stays readable for 90 days, as `BUS-076` says. Keep? | Yes |
| 9 | Who sells and sets a paid place, and where do the ranking rules stand? | Two of the staff, by an own operation |
| 10 | `MKT-125`: which standard, and as a program of its own? It clashes with `MKT-038` | An own module after a decision record |
| 11 | May staff add a key for a partner? Refused now. A new key needs a second person of the partner beside `approve+` | Keep both |
| 12 | `market.ResumeOffer` for a paused offer, with two of the staff? | Yes |
| 13 | Service levels are set only with the approval of a partner. An operation to change them? | Yes, two of the staff |
| 14 | What gives a referral? Built: the offer for the movement type `referral` | Keep |
| 15 | May a second factor alone read and change insights? Built as the documents say | Name the level in `insights.md` |
| 16 | A restriction of processing refuses but keeps the results; a replaced consent record deletes them. Right? | Yes |
| 17 | `INS-061`: an operation `insight.DismissTip`? | Yes |
| 18 | Which error code for the score of a minor? Now `WLT-0005` | An own code |
| 19 | Delete the stored score view when the consent for the bureau ends? Now it is kept and hidden | Delete |

## Weak spots

- Nothing is joined: every other module is a trait with a stand-in, and what is not joined refuses. The jobs and the entry points for events are called by tests only.
- The database cannot check a movement, a consent, a staff ID, a rate or an incoming payment that a taken-over module names. It keeps sums, states, second persons and single use.
- `movement.DecideApproval` does not accept evidence of `business` yet, so no order is really carried out. `movement` and `guard` have to check the approvers again at a repeated release.
- Approvers of a delivery target see its kind and hash only.
- `account.ListEntries` lacks fields that insights need: merchant category, biller, refund link and mark of an own transfer.
- At most 200 offers for each movement type; a refund of a refund is followed one level; a refund that arrives while its cashback is being paid is not taken back.
- `market.partner_call` grows until a job of the platform clears it.
- The six file operations are tested in `tests/server/files.rs`, not by the shared suite: its samples name uploads that cannot be made. The real `FileWork` must send one container for each file ID and refuse a repeat of another content.
- A taken-over `business` can report line results and incoming payments that never were, and price a file wrongly; it cannot send a file without the approvals for its account, wallet, currency, total and content.
- `business.TryRules` is thinly tested. Of the rules of the partner keys none was broken by hand.
- `clippy -p marketplace-fake` alone fails in `kit/flow/src/boundary.rs:84`, as before.

## Last run

On this branch, joined with `plux3_cld` `ed1fed54`, all without a fault: `business` 11 + 2 + 70 tests, `marketplace` 1 + 2 + 83, `insights` 8 + 1 + 50, their fakes 1 each, `consent the_register` 1, crash register 3 (1 ignored as before; `lacking.txt` unchanged at 540 lines), clippy of the three modules, `make wallet-registers-check` and `make wallet-fakes-check`.
Not run: load tests and tests over joined modules.
