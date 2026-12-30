<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Decisions of W-0021 and six event fields

## State
Done: 1 PIN content only through proofs; 2 six event fields; 3 `card.GetMasked` for `messages`.
Open: 4 `settlement.EndPayoutAccount` (no code); 5 interface of `watch` (no code).

## Not proven, red
- `kit-events --test schemas` is red for `market.pointsExpiring.date` and
  `lending.instalmentDue.date`: should be `business date`; their modules were not owned here.
- `messages` cannot reach `cards` in a running program: `kit/request` `fixed()` (table.rs) and
  `PASSED_HERE` (peer.rs) do not open it. Until then every message takes the neutral word.
- The whole `cards` suite was not run again after the last change of one test line.

## Next, part 4
- Migration 0171: `payout_account.guard_pending`; while it is true `ended` stays true and
  `put_account.sql` must not revive the row. Guard job in `resume`.
- One transaction: lock all counterparty rows, end, hold `closed` and `approved` batches that pay
  to an account, publish `payoutAccountChanged` ENDED; then `Outside::end_destination`.
- `account()` falls back to older accounts: after an end they must wait for a new confirmation.
- `recover` sends again on `NotSent`: it must not send to an ended account.
- Owner: `person_role()` of the calling module and `party()` equal to the row's `party_id`.
- `FOR SHARE` on the account row in `guard_payout`.

## Traps for part 4
- `kit/contract/src/testing.rs` gives a calling module no session (`Principal::for_person`), so
  the suite answers WLT-0003 until it does.
- The module sees no operation of the pass. `kit/request` `belongs` accepts the pass of any
  changing operation of `merchants` or `agents` for the end: W-0021 point 1 needs a rule there.
- The nonce is noted through `Host::record`, which `settlement` does not have.
- A new `transaction` needs `step_boundary` (`kit-flow`); `Stops` alone does not count.

## Traps for part 5
- See `wallet/notes/w0-13-6.md`; drafts in `wallet/areas/drafts/watch`.
