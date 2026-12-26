<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Frame part 19: the engine with the real fraud check and the real level

## Proven (`parts/engine/tests/e2e`, unit tests in `parts/engine/src/people.rs`, `parts/risk/src/keys.rs`)

- Quote to completed with the real `wallet-risk` and `people`; two payments at once, one completes.
- Cause of the 503 of `risk.Decide`: the program never read a release of rules and trusted no
  signature. It now reads every 4 s and checks both signatures against `keys/trust`.
- `level0` pays and is paid nothing; a lowered level and `people` away refuse; a rise within
  15 min lifts nothing (unit test); an answer about another person counts for nothing (unit test).
- Two taxes of `xt` on their own accounts `2500.tide_tax` and `2500.service_tax`.
- Events of ledger, wallets and movement are in the outbox; the program checks all queries.

## Not done, not proven

- `ARC-098`: the step before the question to `risk` is not stored, and it is asked inside the
  transaction: it did not fit into the line budget of `movement`.
- Residence: no operation gives it to `movement`; every customer counts as resident at home.
- An answer of `risk` names no movement: only the call and its key bind it. Not tested.
- Movement is over 60 added lines (the hook `learn` and the taxes by name).
- Events have no subscribers (no register names one). `pricing-limits` events come only from
  operations that this program does not serve.
- Mandates and `approve_with_pin` ask nothing about the owner first, so they are refused.
- The reader of packs refuses the payer `source` and the amount levy of pack `xt`; the test
  writes `buyer` for `source`.

## Traps

- A program that calls `party.GetMasked` needs `people` to hold `keys/purposes` with a line for
  each purpose, and `people.address` in its own settings.
- Writes to `people` over the wire need a watch; the test writes persons with the module.
- `crash --test register` stays red for `parts/identity/src/remote.rs` (not of this part).
- The level memory is lost at a restart: a rise is then taken at once.
