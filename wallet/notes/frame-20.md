<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Frame part 20: exits for the registration of a phone (side A)

State: NOT complete. Point 4 done; points 1 and 3 in part; points 2 and 5 not begun.

## Proven (unit and program tests)
- `wallet-identity` takes the approved releases from a file signed by the release line.
- Ports `send_code` (`message.Send`) and `sim` (`connector.CallDirect`): request, key and the
  reading of an answer are unit tested. Settings: `releases.file`, `messages.address`,
  `connector.address`, `sim.connector`; keys `release-line`, `connector-content`.
- Program `wallet-connector` starts, becomes ready and, before the watch has answered,
  takes no call.

## Not proven
- No call between `wallet-identity` and a real `wallet-service` or `wallet-connector`.
- No hard stop between sending a code and its repeat.

## Missing
- `wallet-connector`: no registry, no transport to a connector program (`connector.v1` has no
  Rust types, server or client yet), no owners.
- `connector-sample`, `tests/signin`, ports `face` and `attested`, the rule of `messages` in
  `wallet-service` and its SMS provider.

## Open
- The connector contract has no type and no operation for the attestation of a phone; `attested`
  needs a decision before it can ask `wallet-connector`.

## Traps
- A program may connect only to the ports that its sandbox rules name; `identity` named none of
  the programs that it asks before this part.
