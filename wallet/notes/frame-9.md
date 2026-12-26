<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary -->
# Frame part 9: programs talk to each other (W0-09)

State: NOT complete. Points 1 and 2 of the order are built; points 3, 4 and 5 are not begun.

## Proven (`../scripts/orders/t.sh -f` of risk, kit-program, service-part, risk-part)

- `kit_program::ask`: one typed call with deadline, limits per module, key of the intention, pass
  only with a line of the register. Late, silent, unnamed module and unlisted pass are errors.
- `operations` as itself asks `risk.Decide` alone, and only the kind `staff_action`; no other
  module asks that kind. The row of `risk.Decide` names its modules; registers were generated.
- `risk` asks `party.SetStatus` (setting `people.address`), `service` asks `risk.Decide`
  (setting `risk.address`). Each program writes the request in its own words; a test compares
  them with the declaration and types of the owner.

## Not proven

- No test runs the two calls between two real programs; `parties` has no program yet.

## Next

- Sign-in: there is no program of the part `pin`; `identity` needs a `PinApi` over the
  connection, attestation and settings, and its ports are still `NoPin` and `NoOutside`.
  Nobody signs in through the real programs.
- Events and jobs in the shared form; programs of parties, consent, onboarding.

## Traps

- A call into a program needs its port in `Rules.network.connect`, or the sandbox stops it.
- `ask` passes no body of an error on: the caller sees the status of HTTP alone.
