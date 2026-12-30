<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Frame part 21: one call reaches a connector program and comes back (side A)

State: the goal is reached.

## Proven (`tests/signin`, real `wallet-watch`, `wallet-connector`, `connector-sample`)
- The request and reading of `wallet-identity` (its `sim.rs`): unchanged SIM = a code may
  leave; changed, not in use, not known, no answer, answer to another request = refused.
- An SMS sent twice under one key stands once in the outbox of the simulator.
- Part away = refused; restarted part and restarted program work again.
- A program with the simulator's name and a certificate of a foreign issuer is not reached.
- A release with a missing or foreign signature, or changed, and `live`: no start.
- Stop order `connector:sample`: refused at most 1.1 s after its row in the watch.

## Not proven
- `wallet-identity` itself was not started: the test applies its rule with its settings.
- `CNX-038` "within 1 s of arrival": measured only from the watch, bound 2 s.
- `live` case proves only that nothing starts, not for which of two reasons.

## Missing
- Program and gate are not told of a stop order (decision in connectors.md); no enquiry,
  callbacks, files, credential changes over the transport; no owners; no attestation.

## Next
- Start `wallet-identity` in this test; kit hands signed stop orders to the module.

## Traps
- The fields of a purpose rule cut the answer: `class,contentParts`.
- An effect counts as done only with a reference, a refusal only with a code.
- A connector needs a gate name that differs from the program's.
- `built()` uses the workspace target folder; a second one filled the disk.
