<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# people-3: rest of P1

State: order people-6 stopped near its limit of calls: parts 1, 3 and 4 built, part 2 not begun.

## Done and proven (`../scripts/orders/t.sh <crate>`)

- people-5: consent ends a call under the lock of holds after 5 s; staff relatives, notice of
  unused rights, old lists, ceremony list (STF-015, 023, 025, 060, 061); IDN-104, IDN-120 attack.
- Abilities of W-0022: `identity.GetCodeOwner` (P1 9), `risk.OpenCase` with `open_aml` and
  `open_insider` (P1 15), `onboarding.ApproveDataReview` (P2 16, stopped at every boundary).
- IDN-131: `check_factors` and `Forbidden`; run time filters sets, codes, face, methods, staff
  and agent confirmations, passkeys.
- ONB-062, ONB-078: `GetRequirements` gives `adult_steps` or `data_review`.
- `cargo test -p crash --test register` and `make wallet-registers-check` pass.

## Not done, next

- IDN-130: a child with a guardian is still refused. The PIN interface has the proof kind
  `guardian`; the question to the guardian and the evidence are to be built.
- IDN-079, IDN-093, IDN-094 (server side): rows stay SPEC, not examined.
- W-0022 P1 11, 12 (event to `risk` for IDN-120; no network address in `Call`), P1 10.
- ONB-062: nothing proves that an upgrade asks every adult step of the pack (W-0022, P2 18).
- Stop tests of the older flows with several steps in all five modules.
- Stay refused: STF-007, W-0022 P1 2, 6, 8.

## Traps

- The program must supply `related_to`, `masked_name` (identity), `led_by` (risk, `None` by
  default, then no case `insider` is opened or worked on).
- The pack check of `configuration` does not call `identity::check_factors` yet.
- IDN-131: a forbidden `sms_code` keeps the code to a new number; USSD PIN entry was not
  examined apart from the check of the proof; only the branch case has a flow test.
- STF-015 in `risk` and `identity` reads the lists that each was given, not those of `staff`.
- `onboarding.review_approved` is gone: a review is approved by the operation only.
- Over 500 lines: `identity` `approval.rs`, `complete.rs`, `newphone.rs`, `verify.rs`, `web_session.rs`.
