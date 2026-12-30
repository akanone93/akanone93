<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Frame part 17: sign-in through the real programs (side A)

State: NOT complete. Point 3 done. Points 1, 2 and 4 not begun: no `tests/signin`.

## Proven
- `Outside::register_key` takes `KeyEnrolment` (both keys, confirmation); `identity` flows pass
  and check what the guard is given for a new phone.
- `parts/identity` sends `guard.RegisterKey`; only `WLT-2662` is a no (unit tests).
- The calls of `parts/identity` stand behind step boundaries.

## Not proven
- No call of a real `wallet-guard`: the wire members are checked against `guard.proto` and
  `wire.rs` by reading and by a unit test only.

## Blocks of point 1 (seen in the code)
- `parts/identity`: `attested`, `face`, `sim` and `send_code` answer nothing. Without them no
  phone is registered and no code is sent (`IDN-023`: no SIM answer means `WLT-1362`).
- `parts/identity` `setup.rs`: `releases` is empty, so no confirmation of a phone holds. The
  releases belong to `configuration`.
- `parts/service`: `messages` has no book of rules (`NoBook`); nothing is sent.
- The real guard needs staff keys, releases and a policy over the wire before it enters a key.

## Open
- From reading, not run: the guard refuses a second enrolment that names a phone key it already
  holds, so `identity.ReplaceKey` would be refused by the real guard (`guard/src/service/keys.rs`
  `entered`). Needs a decision in `guard.md`.
- `crash --test register` fails on `guard/door/src/client.rs` alone (not owned here).

## Next
- Ports of `identity` to the connectors (attestation, SIM, face, SMS), releases and rules from
  `configuration`, then `tests/signin`.
