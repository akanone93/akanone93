<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->
# pricing-3

State: step 1 committed (interface, .proto, samples, fake, registers). Step 2 in part: module over
the stored part with ports `Cell` and `Outbox`, migration 0425 for repeat keys. Rows stay WIP.

Proven: suite of the fake; earlier tests of `pricing-limits`; crash register.
Not proven: no test runs `PricingModule`; its refusals, repeats, races and events are untested.

Next, in this order:
- Tests of `PricingModule` on a database: own person only, raise waits also after cancel and new
  request, two parallel raises, two persons for a rate, end of a temporary limit.
- `Cell` from the snapshot of `configuration` and reference data; register `configuration::Prices`;
  one test from draft to active with notice. Not started.
- Exchange margin and any new or higher customer charge as fee increase (PRL-052). Not started.
- `TrialRules` answers FeatureDisabled. `pricing.limitReached` and rate events are not written.

Parked:
- speed: fee list and rates are computed on each call.
- rare states: CancelLimitRaise ignores `group` and cancels all (stricter); a rate entered by hand
  ends where the request says.
- further trials: none.

Traps: internal error is `PricingFault`; proto files are `pricing-limits*.proto`, as the generator
reads the module name. System operations of the interface answer FeatureDisabled: `movement`
calls the crate. In the document, `system (movement)` became `system` (`movement`).
