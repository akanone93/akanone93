<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# people-3: rest of P1

State: order people-5 stopped at its limit of calls: parts 1 and 2 done, part 3 begun.

## Done and proven (`../scripts/orders/t.sh -f <crate>`)

- Consent: a call under the lock of holds ends after 5 s and counts as not done (38 tests).
- Staff: `DeclareRelative`, `ConfirmRelative` (STF-015), event `staff.rightEndsSoon` (STF-023),
  old lists allow only reading and stopping (STF-025), `take_ceremony_list` (STF-060, 061),
  migration 0381 (49 tests, staff-fake 1).
- Identity: attack with 10 000 sign-in tries (IDN-120), no secret operation for staff or agents
  (IDN-104); `protection::` 10 tests, the rest of the crate was not run.

## Not done, next

- Identity: IDN-130, 131, 079, 093, 094; IDN-120 events to `risk` (W-0022 P1 11, 12); P1 10.
- Onboarding: ONB-062 with P2 18, ONB-078.
- Approved abilities (W-0022, "Abilities of staff"): P1 9, P1 15, P2 16, none begun.
- Stop tests of the flows with several steps in all five modules; none written.
- Stay refused: STF-007 (request layer and token cannot mark a screen session), W-0022 P1 2, 6, 8.

## Traps

- STF-015 holds only for changes of `staff`; other modules have no way to ask for relatives.
- STF-020: `GetLists` still has no key entries (no signature statements from the request layer).
- IDN-131: the documents name no list of factor words but `sms_code`; decide them first.
- A deletion or retention call dropped after 5 s may still run in the module that was called.
- Over 500 lines: `identity` `approval.rs`, `complete.rs`, `newphone.rs`, `verify.rs`.
- The crash tool needs no new entry; `staff.TakeCeremonyList` has its boundary.
