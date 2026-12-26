<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->
# controls-1

State (all WIP): `RSK-100`, `101`, `102`, `103`, `OPS-111`, `PRL-052`.
Proven: unit and server tests of `risk`, `operations`, `pricing-limits`.

Next, all still SPEC:
- `PRL-050`, `051`, `053`, caller of `check_notice`, notice to customers: `configuration` needs a
  hook for the validator and trial of an owner; today it answers `trial_missing` for these kinds.
- `STF-007`: the request layer must hold a display session to its four operations.
- `RSK-104`: needs the event of `reporting` that the report was sent. `RSK-110`: not built.
- `STF-050`, `051`, `OPS-002`, `AGT-081`, `082`: not looked at in depth.

Traps:
- `Peers::staff_decision` refuses by default: the host must call `risk.Decide` (`staff_action`)
  before any sensitive action can run.
- The report of `RSK-102` reads all judged acts; it needs a bounded period before large volumes.
- Results of disputes are not attached to rules.
