<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# W-0024 Answers to the open questions of business banking, marketplace and insights

**Status:** Accepted, 2026-12-26, by the maintainer.

## Context

`feat/p3-business` left 42 questions ([P3](../../notes/ready-p3.md)). The maintainer accepted the recommendations, provided that each is secure and follows the standards. Where a recommendation was weaker than that, the answer below is stricter and marked **stricter**.

## Decision

**Business banking**

| No. | Answer |
|---|---|
| 1 | `RemoveUser` stands under `company.user`. A user may leave a company alone and at once; the last administrator or owner may not |
| 2 | `company.debits` gets its row in §2.3; nobody holds it unless it is given |
| 3 | The full name `support.UploadFile` stays. The generated map takes full names only |
| 4 | Return to `single_owner`: an operation of its own under `BUS-015`. **Stricter:** `approve+` of the owner who stays, only while no other administrator is active and no order waits; it waits `business.ownerChangeDelay` and all administrators of the last 30 days are told |
| 5 | Dates and ages follow the time zone of the institution, the same that the ledger uses. No second setting |
| 6 | The added fields and events stay |
| 7 | A charge is a file of the kind collections with the approvals of a payment file. The feature is off by default; no charge without a mandate of the payer; the reserve holds until the payer can no longer take the money back |
| 8 | As `BUS-076` says. A cancelled invoice shows its state first and offers no payment |
| 20 | `identity` keeps the session of the portal (passkey or scanned code); `business` sets the idle time only. Built by the lead |
| 21 | §10.2 holds for all modules; what no row names is refused (`BUS-019`). Built by the lead in the request layer |
| 22 | An owner may withdraw a closing with `approve+` until the first step that cannot be undone; all owners are told |
| 23 | `paid_recently` is shown only to a user who may see the other payment; anybody else gets the same answer as for no match |
| 24 | An approver without `view` of `salary` sees the number of lines, the total and the currency, never a name or a single amount |
| 25 | Revoking software withdraws its waiting orders in the same transaction |
| 26 | A key `business.softwareClockSkew`. **Stricter:** default 60 s, bounds 10 s to 60 s instead of 5 min; each call counts once, so a copy inside the window is refused. FAPI 2.0 refuses times more than 60 s ahead ([profile](https://openid.net/specs/fapi-security-profile-2_0-final.html)) |
| 27 | `BUS-102` stays refused until the guard holds rule, key, suppliers and daily amount |
| 28 | A person with `create` sends a file of software for approval and may not approve it |
| 29 | An order with the approval of a sole owner returns to `draft` when the company becomes a team before the release |
| 30 | **Stricter:** `business.ownerChangeDelay` holds for a new owner too, before that person may approve or change anything. The owners so far are told at once, and an objection of one of them sends the matter to staff. A taken-over identity check must not open a company account at once |
| 35 | The vote of a substitute is checked again at the release |
| 36 | A lowered own value binds waiting orders too: the stricter of the two holds |
| 37 | `TryRules` names a substitute who may release; only to a user who may see the rules |

**Marketplace**

| No. | Answer |
|---|---|
| 9 | A paid place is set by two members of staff by an own operation, with partner, place, start and end. The mark "paid" is made by the database and cannot be left out. The number of places is a setting; **stricter:** default 0. The rules of the ranking are published in the app |
| 10 | `MKT-125` becomes a module of its own after a decision record; the standard is chosen by place. Refused until then |
| 11, 34 | Staff never add a key for a partner. A new key needs `approve+` of one person and the approval of a second person of the partner |
| 12 | `market.ResumeOffer`: two members of staff with a reason |
| 13 | Service levels change by an own operation of two members of staff; the partner is told before the change holds |
| 14 | A referral is an offer for the movement type `referral` |
| 31 | A paid cashback is taken back by two members of staff (`MOV-042`), never by the system alone |
| 32 | Points come back by a movement type of their own that names the reversal, once |
| 33 | Test calls have an address, keys and data of their own; a test key never reaches a live address, and the other way round |

**Insights**

| No. | Answer |
|---|---|
| 15 | Reading and changing asks for the level AL2, as today; §6 names it. An export asks for `approve` in addition if account history does |
| 16 | A restriction keeps the results and refuses; a replaced consent record deletes them |
| 17, 38 | `insight.DismissTip` with `session`, for own tips only |
| 18, 39 | `WLT-0005` stays. An own code would tell a taken-over partner page that the person is a minor |
| 19, 40 | The stored score view is deleted when the consent for the bureau ends |
| 41 | The 300 ms hold for pages, not for `Export`; the export runs with a bound of its own and must not slow down pages |
| 42 | A field says that a sum is partial; a partial sum never raises a warning |

**Questions 43 to 47, added 2026-12-26**

| No. | Answer |
|---|---|
| 43 | A mandate is uploaded with `company.files.create` and holds only after another person with `company.files.approve` confirmed the same content; under one owner with `approve+` after `business.ownerChangeDelay`. **Stricter:** it carries payer, highest amount, signing day and the signed document. Where the network can ask the payer or the payer's bank, it holds only after their yes. The payer is told of a new mandate where the wallet knows the payer, and can end it at any time |
| 44 | The next money that comes in for the company pays the debt first, by an own movement of `movement`, only if the company accepted this in the terms when it switched debits on. What stays open is settled or written off by two members of staff with a reason. The company sees the debt and each payment on it |
| 45 | Yes, `wallet.market.partner` with four eyes and a reason |
| 46 | No region now; it is added when a place asks for it |
| 47 | The connector of the bureau translates into the five codes. An unknown code is left out and told to operations; it is never shown |

`market.paidPlacesMax` stays 0 by default (no. 9).

## Consequences

- New operations of staff get a right of their own, four eyes, a reason and a record that nobody can change; nobody acts for the own party or a declared relative.
- What depends on another module (no. 10, 20, 21, 27) stays refused until that is built.
