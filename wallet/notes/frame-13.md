<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Frame part 13: programs `people` and `engine`

State: NOT complete. Point 1 (`parts/people`) is built; points 2 (`wallet-engine`) and 3 are not begun.

## Proven (`parts/people/tests`)

- The real program with the real watch: `identity` and `risk` read with a purpose, a part not named is refused, the same after a hard stop, `part:people` stopped refuses both.
- Without an answer of the watch a write is refused; a read still passes (rule of the kit).
- Keys: `keys/module`, `keys/persons` (`<version> <64 hex>`), `keys/purposes`.

## Found and repaired

- `0090_party` took INSERT, UPDATE and DELETE on every table of the schema from `party_write`, also the kit's: no event, record or key of a request could be written. `0099_party_kit_rights` gives back what the kit had granted, on kit tables alone.

## Not proven

- A write through the program that succeeds; any call of `consent` (only its health port); its jobs are not run; its ports all answer "not known", `holders` is empty.
- Key openings are fixed at 60 a minute for each kind; `party.contactRate` and `party.protectedRate` do not reach the program.

## Next (`engine`)

- `movement::Configuration` and `Directory` have no real source: snapshots of `configuration` reach no program, so no quote can reach `completed`. Do not take fee or limit rules from a local file.
- `Screening::screen` gets no movement ID and runs inside the transaction: it cannot store the step or key it by movement (ARC-098) without a change of the port in `movement`.
