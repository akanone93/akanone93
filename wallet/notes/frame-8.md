<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary -->
# Frame part 8: modules in their programs (W0-09, ARC-001)

State: NOT complete. Served: `risk` (program `risk-program`), `trust`, `support`, `reach`, `insights`
(part `service`; `insights` takes `currency` from its settings), beside what part 7 served. Shared: `kit_program::part::module_keys`.

## Proven (`../scripts/orders/t.sh -f` of service-part, risk-part, kit-program, `api --test network`)

- Each starts on its own database user, refuses who is not allowed, and again after a hard stop.
- A program with the user of another module, an unknown module or no currency does not start.
- `api::set_network` drops a sent `wallet-network` and sets the keyed hash of the connection.
- Crate lists of `risk`, `service`, `identity`, `staff-access`; `watch` cannot prepare a staff change.

## Refused, because the other side is missing

- All outside ports of `trust`, `support`, `reach`, `risk`. No client over kit-request, no events, no
  jobs, no snapshots of `configuration` (risk takes currency and country from its settings).
- `Peers::staff_decision`: stays `Down`. Below the pass of a person of staff the request layer takes a
  module only with a line of the register and both staff signatures (`kit/program/src/admission.rs`),
  and most sensitive actions carry none; `risk.Decide` declares no staff caller, and the port gets no
  pass. A line in the register alone would open nothing, so none was added. Needed: a decision of the
  maintainer on that rule, not a weaker check here.
- Sign-in: `identity` and `staff-access` have no PIN service, token signing, settings or attestation.

## Open

- Not in a program: parties, consent, onboarding, wallets, pricing-limits, cards, lending,
  savings, agents, marketplace, business, connectors (9 to 40 port methods each to refuse or join).
- No edge program calls `set_network` yet. No test of a job cut off or an event delivered twice.
- The good call of an allowed caller ends in a refusal of its empty body, not in an effect.
- `cargo test -p reqcheck` has four failing workspace tests; none names a file of this order.
