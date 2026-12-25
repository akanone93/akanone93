<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# people-3: rest of P1

State: parts of the order are done; the rest is not begun.

## Done

- Step boundaries in identity, onboarding, staff, risk, consent (`lacking.txt` 600 to 403).
- W-0022 P1 1, 3, 5, 6 (declared accesses), P2 17. No. 7 and 20 already held. IDN-076 `WIP`.
- A legal hold waits for running calls and stops a deletion or retention claim at its next step.

## Not done, next

- Stop tests that repeat the multi-step flows of these modules at every new boundary.
- W-0022 P1 2 and 8: the request layer hands on neither the check of the browser key nor the
  signature statements of staff (`kit-contract`, not owned here); both stay refused.
- P1 6: `BlockAccess` with a pass without session needs the request layer; refused.
- P1 10: no operation decides a held sign-in. P2 18 with ONB-062.
- IDN-079, 093, 094, 104, 120, 130, 131; STF-007, 015, 020, 023, 025, 060, 061; ONB-062, 078.

## Traps

- A deletion or retention call runs inside a database transaction that holds advisory lock
  (7390, 0) shared; `consent.PlaceHold` waits for it. The program must bound those calls.
- Over 500 lines: `identity` `approval.rs`, `complete.rs`, `newphone.rs`, `verify.rs`.
