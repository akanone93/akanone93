<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Frame part 16: program `engine`

State: built and the test of point 3 is green with stand-ins (below); not complete over the wire.

## Proven (`parts/engine/tests/e2e`)

- The real `wallet-engine`: signed pack, snapshot followed over TLS (module `configuration` served
  in the test with really signed releases), ready, hard stop and start anew.
- A changed document under old signatures is not taken. Engine composed in the test: quote to
  completed, fee and tax as lines, ledger sum zero, repeat, other content under the same key,
  two payments from one balance, stop at a boundary and resume.
- The real `wallet-risk` gives no allowing answer, and away: refused, nothing booked.

## Not proven, and stand-ins

- No movement over the wire: no program hands an approval (`kit_program::approved`) to a module.
- `risk.Decide` answers 503 and records `denied`, also with the real watch running (cause not
  found). Completed movements use a screening of the test that allows.
- The queries of `movement` fail the start check of the kit ("is not a changing statement", "has
  no limit"); the program checks ledger, wallets and pricing-limits only.
- Program: no events of ledger and wallets are published; legal stops,
  ends, PIN, guard answer "not known"; institution accounts are not opened by the program.
- Taxes go to one account `2500`: `movement` booking gives no sub-account by name.
- A pack zone without an IANA name cannot run the ledger. `fees.max` and `limits.windows` name no
  currency: the institution's is taken. `p2p_transfer` of the example pack allows no fee.

## Traps

- `movement/quote.rs` now passes the receiver's balance to the limit check.
- Quote lifetime, duplicate window, closing time are the defaults, not read from documents.
