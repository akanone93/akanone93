<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary -->

# people-3: rest of P1

State: order people-7 stopped at its limit of calls: parts 1 and 2 built (part 2 but for the
scanned code), parts 3, 4 and 5 not begun.

## Done and proven (`../scripts/orders/t.sh identity`, `cargo test -p crash --test register`)

- Signed lists: `identity::publish_list` and `staff::publish_list` with `add_token_key` and
  `end_token_key` (IDN-051, IDN-054); test: two publishers, the call after a sign-out refused.
- `BlockAccess` by the key of a trusted phone without a session.
- `ConfirmPerson` and `DecideRecovery` keep both staff signatures; the PIN service gets them.
- Staff lists: compiled, query check run; no test of its own that takes a staff list.

## Not done, next

- No program publishes: `kit_sandbox::Rules` lets a program write nothing. The kit needs a
  folder to write; then a job in `parts/` calls `publish_list` with `kit_program` `Publisher`.
- Scanned-code sign-in: `Admitted::check` drops every handed fact of a public operation
  (kit-contract), so `browser_key` never arrives; the module still asks `signed_by_browser`.
- IDN-130; IDN-079, IDN-093, IDN-094; W-0022 P1 10, 11, 12.
- `configuration` calls `check_factors` for a pack (IDN-131); a run-time test per way of proof.
- Stop tests of the older flows with several steps.

## Traps

- `staff` test `documents` is red: `wallet.identity.code_owner`, `onboarding.approve_review`,
  `risk.open_aml`, `risk.open_insider` are not in the right list of staff (from people-5).
- A token now needs a listed key in `identity.token_key`; without one nobody signs in.
- The program must supply `related_to`, `masked_name` (identity), `led_by` (risk).
- STF-015 in `risk` and `identity` reads the lists that each was given, not those of `staff`.
- Over 500 lines: `identity` `approval.rs`, `complete.rs`, `newphone.rs`, `verify.rs`,
  `web_session.rs`.
