<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->
# controls-3

State: reqcheck rules met except in `kit/{program,request}`; price documents (schemas, strict
reader, owner check, trial, notice, adapter `configuration::Prices`); core of the sign-in provider
(`STF-050`, migration 0424); delivered roles as content (`OPS-002`). Rows WIP.

Proven: `t.sh` of `configuration`, `pricing-limits`, `staff`, `lending` calculation, `consent`;
`cargo test -p crash --test register`. Not run: whole workspace, `make wallet-gen-check`,
tests of the other modules whose test attributes got a reason.

Next:
- `reqcheck` stays red for `kit/program` (exception without reason, `include!` in `applied.rs`)
  and `kit/request` tests: another helper owned these folders.
- The host implements no `pricing_limits::Surroundings` and does not register `Prices`.
- Provider: HTTP endpoints, `ProviderKeys` (maintainer decides the signing key); `STF-051` not
  started (no operation or assistant exists; reads must be recorded for the person).
- `AGT-081`, `AGT-082`: a cash-in by another person already records the sender (`AGT-052`);
  the `claim_transfer` from the float has no operation in the document and no movement kind in
  the interface of `movement`, so it is not built and needs a decision on who may call.

Traps: `pricing-limits` may not depend on `configuration` (cycle through `movement`).
