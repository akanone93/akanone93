<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# tail-1: last open rows of the finished modules

## State (rows now WIP)
PTY-093, CNS-005, RPT-057, SUP-002, INS-062, SAV-069, LED-090.

## Proven
Crate tests with clippy for parties, reporting, support, insights and savings; the new tests
alone for consent and ledger.

## Not built (the order's call limit)
- CRD-066: the processor's request has no rate, fee or margin, and no document names a
  customer operation that shows them. Waits for both.
- ONB-057: USSD start stays refused; the request layer hands no operator number.
- Not started: LND-121, LND-152, LED-091, LED-064, TRS-020, STF-051, BUS-019, BUS-016.

## Next
- SAV-069: join the ports `private_pages` and `ussd_pin` with `identity`; refused until then.
- parties.md section 3.1 does not draw `deceased` to `restricted` (`party.CancelDeath`).
- The app has to call `support.SearchHelp` with `error_code`.

## Traps
- `cargo test -p crash --test register` fails on two calls in `wallet/guard/door/src/client.rs`.
- The savings server tests take about six minutes.
- `make wallet-registers` regenerates the interfaces; run from the repository root.
