<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->
# controls-2

State (all WIP): `PRL-050`, `051`, `053`, caller of `PRL-052`, `RSK-104`, `110`, bounded
period of the `RSK-102` report, own `rights` in `staff.FinishSignIn` and `RenewToken`.
Proven: `t.sh -f` of `configuration`, `pricing-limits`, `risk`, `staff`.
`cargo test -p crash --test register` passes. Not run: `make wallet-gen-check`, whole workspace.

Next, all still SPEC, not started except where said:
- `STF-007`: blocked; the session token and `kit-request` must carry the kind of session, and
  `staff.StartDisplay` is unbuilt.
- `OPS-002`, `STF-050`, `STF-051`, `AGT-081`, `AGT-082`.
- `PRL-050`/`052`: no program implements the owner hook; fee, limit, rate and commission
  documents have no format yet, so without an owner these kinds cannot be drafted.

Traps:
- `config.priceChangeScheduled` is declared by hand in `configuration/src/owner.rs`; add it to
  the event table and the `.proto` file.
- The host must call `RiskModule::recheck` nightly from a fresh start with the watch's root,
  and `fraud_report_sent` when `reporting` has sent the report of a case.
- The ports `fraud_report_due` and `decisions_differ` do nothing by default.
