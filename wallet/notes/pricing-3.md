<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->
# pricing-3

State: interface, module over the stored part, its tests on a database, notice for every rise a
customer pays, and one test with the real price owner from draft to active. Rows stay WIP.

Proven: `t.sh` of `pricing-limits`, `pricing-limits-fake`, `configuration`; crash register;
`make wallet-registers-check`. Not run: whole workspace.

Missing, so that prices come from the snapshot (nothing implements `Surroundings` or `Cell`
outside tests, and the host registers no `configuration::Prices`):
- `products` documents say no movement types, channels, roles or amounts: `Allowed` cannot be
  read from them. The maintainer decides their form.
- Country packs give setting values only; no format for taxes, limits and largest fees of `Packs`.
- No source of the movements of the last 30 days or of reference data for the trial.
- The host that builds `configuration` and `PricingModule` is in `parts`.

Also open: `TrialRules` answers FeatureDisabled; `pricing.limitReached` and rate events are not
written; a rise in a first version of a document, with no version before, asks for no notice.

Parked:
- speed: fee list and rates are computed on each call.
- rare states: CancelLimitRaise ignores `group` and cancels all (stricter); a rate entered by hand
  ends where the request says.
- further trials: none.

Traps: internal error is `PricingFault`; proto files are `pricing-limits*.proto`, as the generator
reads the module name. System operations of the interface answer FeatureDisabled: `movement`
calls the crate. In the document, `system (movement)` became `system` (`movement`).
