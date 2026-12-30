<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# P3: hand-over to the lead

Branch `feat/p3-business`: `business` (0340 to 0349, 74 of 79 `WIP`), `marketplace` (0336 to 0339, 66 of 67), `insights` (0300 to 0309, 38 of 40). The state `965c2a4c` is already in `plux3_cld`; new since then is the last section "Added on 2026-12-26". The notes `w6-04`, `w6-04b`, `w6-04c`, `w6-05` and `w7-01` hold the details.

## Not built, all still `SPEC` and refused

- `BUS-084`: the charge is built, but no operation lets a company upload a mandate (question 43).
- `BUS-016`: only a daily limit of software above zero is missing; it waits for `BUS-102`, payments of software without a person, which waits for the joining with `guard`.
- `BUS-019` (rights of a company in other modules) and `BUS-110` (portal sign-in) need modules of the lead.
- `MKT-125` needs the standard and a decision record.
- `INS-062`: the module gives closed codes only; the catalogue of their texts does not exist. `INS-071` and `QLT-010` need the reference installation.

## Questions, each with the recommendation

| No | Question | Recommendation |
|---|---|---|
| 1 | `RemoveUser` is in no row of business.md §10.2: add it to `company.user`? | Yes |
| 2 | §2.3 names no service for the right `company.debits` | Add one |
| 3 | `support.UploadFile` is written with its module in §10.2, because the bare name opened `business.UploadFile` to every active user. Keep? | Yes |
| 4 | How does a company come back to `single_owner`? No operation does it except `ResetAdministrator` | An own operation under `BUS-015` |
| 5 | Dates and ages are counted in UTC: a time zone setting? | Yes |
| 6 | Fields and events were added to the interface of `business` for `BUS-021`, `023`, `027`, `042`, `043`, `050`, `062` (rows in §14). Right? | Yes |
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
| 20 | `BUS-110`: portal sign-in by QR code or passkey, and the end of a session: which module keeps the session? Nothing is built | `identity`; `business` sets only the idle time |
| 21 | Company users are refused in other modules, because §10.2 is read for `business` only (`BUS-019`). Read it for all? | Yes |
| 22 | No operation withdraws a closing; a company stays `closing` | An operation for an owner with `approve+` |
| 23 | `paid_recently` tells a user without the right on `salary` that a salary has the same receiver and amount (`BUS-035` against `BUS-050`) | Privacy: show it only with the right |
| 24 | An approver without `view` of `salary` does not see a salary order; `BUS-050/a` expects lines and total | Show these two numbers |
| 25 | Does revoking software withdraw its waiting orders? Now persons decide them | Yes, withdraw |
| 26 | The allowed time difference of a signed call (5 minutes) has no key in §9 | Add one |
| 27 | `BUS-102`: build payments of software without a person now, or after `guard` is joined? | After the joining |
| 28 | Who sends a payment file of company software for approval? Nobody can now | A person with `create`, who then may not approve it |
| 29 | An order that a sole owner approved keeps that one approval if the company becomes a team before the release. Return it to `draft`? | Yes |
| 30 | How long does the closing keep new owners waiting: does `business.ownerChangeDelay` apply to a change of owner? Now not | Keep, `onboarding` has checked them |
| 31 | A late refund of a paid cashback: may the system reverse it by itself? Now staff are told and do it with two persons (`MOV-042`) | Keep it by hand |
| 32 | Points taken back for a refund stay gone if that refund is reversed. Give them back? | Yes, with an own movement type |
| 33 | A test key of a partner takes no server call now. An own address for test calls? | Yes |
| 34 | May staff add a partner key (refused now)? What gives a referral (built: the offer for the movement type `referral`)? Does `approve+` of a key need more than the second person? How are service levels changed later? | No; as built; as built; an own operation |
| 35 | `BUS-014`: a substitute's vote is checked again at release, and the order waits again if the dates have ended. Right? | Yes |
| 36 | `BUS-016`: a lowered own value does not bind orders that wait already. Right? | Bind them |
| 37 | `BUS-025`: should `TryRules` also name a substitute who may release above the own ceiling? | Yes |
| 38 | No operation dismisses a tip (`INS-061`): add `insight.DismissTip`? | Yes |
| 39 | Which code refuses the score of a minor? Now `WLT-0005` | Keep |
| 40 | Delete the stored score view when the consent `bureau_request` ends? | Yes |
| 41 | Do the 300 ms of `INS-071` hold for `Export` (501 ms measured)? | No, it is a download |
| 42 | `SetBudget` has no field for a partial sum and answers `WLT-2351` until the history is read. Add a field? | Yes |
| 43 | Who uploads a direct debit mandate of a company, and with which approval (`BUS-084`)? | `company.files.create`, in force after a second person with `company.files.approve` |
| 44 | Who settles a debt from a returned debit? Closing the company waits until then | The next incoming money of the company, else two of the staff |
| 45 | `market.PutPaidPlace` uses the right `wallet.market.partner`. Right? | Yes, two persons are needed besides |
| 46 | Mini apps have no region, so a paid place cannot be limited by one. Add it? | Not before it is needed |
| 47 | The reasons of a credit score are five closed codes, another code makes the report unusable. Will the bureau send these? | Translate them in the connector of the bureau |

Answered by the maintainer's order of 2026-12-26 to decide them, and built: 7 (a charge is a file with the approvals of a payment file), 9 (paid places by two of the staff), 17 and 38 (`insight.DismissTip`), and the operation `RemoveUser` for the own person (1).

## Hardening after the first hand-over

Each module was attacked as a taken-over module, a partner or a user without the right. Repaired, the worst first:

- Business: a missing decision counted as one; a wallet of another company was accepted; a return heard early was booked as paid; a person who is no user proposed or confirmed suppliers; one staff person was enough to restore an account; a staff reset could give rights; a lapsed substitute still counted at release.
- Marketplace: a test key took live server calls; one person was enough for a partner key if the second value was empty; a missing answer freed reserved money; late refunds and refunds of refunds were lost; offers above the bound were cut silently.
- Insights: budgets showed and alerted on half a history; a silent consent hung a call; forecast and year answered after the consent had ended meanwhile; the role could delete young forecasts and repeat an alert.

Migrations 0301 to 0349 of these modules were edited in place: a database that has run them must be built anew.

## Added on 2026-12-26

- `BUS-003`: every user ends the own access at once; the last administrator and the last active owner cannot. Two existing tests now seed a second owner for this reason.
- `BUS-084` in part, `BUS-085`: a charge is a file of kind `collections`, sent once per line, on its day, after its announcement and with a mandate. A share of each debit stays reserved; a return is booked once, from the reserve first. Debits are off until the trait `Debits` is joined and the pack and the feature are on.
- Repaired in the review: money that settles after debits were switched off is recorded, with the refund days of the sending; a damaged debit no longer holds up the others.
- An own reminder plan of a company (part of `BUS-016`).
- `MKT-060`: `market.PutPaidPlace` (staff, `four-eyes+reason`), the mark `paid` made by the database, `market.paidPlacesMax` and `market.rankingRule` as settings; 5,000 mini apps take about 50 ms a page.
- `INS-061`: `insight.DismissTip`. `Export` needs 220 ms instead of 450 ms in the same load test. Three repairs of insights that were never seen red now were.

## Weak spots

- Nothing is joined: every other module is a trait with a stand-in, and what is not joined refuses. The jobs and the entry points for events are called by tests only.
- The database cannot check a movement, a consent, a staff ID, a rate or an incoming payment that a taken-over module names. It keeps sums, states, second persons and single use.
- `movement.DecideApproval` does not accept evidence of `business` yet, so no order is really carried out. `movement` and `guard` have to check the approvers again at a repeated release.
- Approvers of a delivery target see its kind and hash only.
- `account.ListEntries` lacks fields that insights need: merchant category, biller, refund link and mark of an own transfer.
- The operations on files and software are tested in `tests/server/files.rs` and `software.rs`, not by the shared suite: its samples name uploads that cannot be made. The real `FileWork` must send one container for each file ID and refuse a repeat of another content.
- A taken-over `business` can report line results and incoming payments that never were, and price a file wrongly; it cannot send a file without the approvals for its account, wallet, currency, total and content.
- The database trusts the module for the owners that `onboarding` names and for the mark that a vote came by USSD.
- The attention list names every person who may add suppliers and pay, also where a team asks for a second person; sign-ins are asked for at most 100 users.
- Test removed: `the_operations_of_later_parts_are_switched_off` of `business`, because no operation of a later part is left.
- Several repairs were never seen red without the repair: most of the first hardening of business, some of marketplace (the notes name them). The new flows across the parts of business have no stop at every step; the suspension while a file is sent is raced at `start_release` only.
- Coupon use and redemption are thinly reached by the generated histories of marketplace.
- 0342, 0343, 0345 and 0347 are longer than 500 lines.
- A new order of the list of mini apps other than by ID sorts all entries. The bound of paid places and the age come from the module.
- The terms, outcomes and coverage that the trait `Debits` answers are believed.
- `clippy -p marketplace-fake` alone fails in `kit/flow/src/boundary.rs:84`, as before.

## Last run

On the joined branch, which contains `plux3_cld` `33f7948b`, all without a fault: `business` 15 + 2 + 155 tests, `marketplace` 1 + 2 + 107, `insights` 11 + 1 + 65 (one load test each of `business` and `insights` is ignored), their fakes 1 each, `consent the_register` 1, crash register 3 (1 ignored as before; `lacking.txt` 283 lines, the same as `plux3_cld`), clippy of the three modules, `make wallet-registers-check` and `make wallet-fakes-check`.

Load, measured before the joining with stand-ins, a debug build and a shared machine: a file of 10,000 lines is checked in 2.5 to 3.2 s and its results are booked in 42 to 44 s (`QLT-010`); the pages of insights need 24 to 262 ms at the 95th percentile (`INS-071`). Both stay `SPEC`: the reference installation and the effect on other customers were not measured. The load tests are ignored in a normal run.

Not run: tests over joined modules.
