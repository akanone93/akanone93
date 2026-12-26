<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary -->

# people-3: rest of P1

State: order people-8 stopped at its limit of calls: parts 1 (IDN-130) and 3 (IDN-131) built,
parts 2 and 4 not begun.

## Done and proven (`../scripts/orders/t.sh -f identity`, `cargo test -p crash --test register`)

- Signed lists (IDN-051, IDN-054), `BlockAccess` by a trusted phone's key, both staff signatures
  kept for the PIN service.
- IDN-130 (`guardian.rs`, migration 0399): a child's new phone and recovery need the guardian's
  signature over `phone_add` of those keys; used once; the database refuses without it. The PIN
  service gets it as the proof `guardian`.
- IDN-131: `configuration` calls `check_factors` for a pack; run-time tests for face, code by
  message, passkey (`flows/factors.rs`) and branch (`flows/code_owner.rs`).

## Not done, next

- IDN-079: `ListOpenApprovals` gives no browser and no place; `PrepareApproval` asks also about
  a browser that cannot be named. IDN-093, IDN-094: no tests of their own.
- W-0022 P1 10: nothing releases a held phone or change. A held change also ends after 5 min.
- W-0022 P1 11, 12 (IDN-120): no event. The network address needs a field of `Call` (kit).
- Stop tests of flows with several steps: identity (the guardian's too), onboarding, staff,
  risk, consent.
- First PIN (`SetPin`), so also that of a child, is not built.
- No program publishes the signed lists: `kit_sandbox::Rules` lets a program write nothing.
- Scanned-code sign-in: `Admitted::check` drops handed facts of a public operation.

## Traps

- `configuration` test `samples` is red (event samples; not changed by this order).
- `staff` test `documents` was red (four permissions missing in the list of staff).
- A token needs a listed key in `identity.token_key`; without one nobody signs in.
- The program must supply `related_to`, `masked_name` (identity), `led_by` (risk).
- STF-015 in `risk` and `identity` reads the lists that each was given, not those of `staff`.
- `identity.guard_child` guards passkeys too; phones have `guard_child_phone`.
- Over 500 lines: `identity` `approval.rs`, `complete.rs`, `newphone.rs`, `verify.rs`,
  `web_session.rs`.
