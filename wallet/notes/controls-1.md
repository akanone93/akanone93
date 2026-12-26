<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->
# controls-1: stopped early, to save tokens

State: only `PRL-052` advanced (WIP): `CheckedFees::check_notice`, proven by unit tests.
Open in `PRL-052`: no validator of the kind `fees` calls `check_notice` yet; customers are not informed.

Not done, all still SPEC (seen in the code, not proven):
- `RSK-100`: `operations` never asks `risk` with `staff_action`.
- `RSK-101`: cases hide persons concerned; other staff actions are not checked.
- `RSK-102/103`: `risk.GetRuleQuality` is declared; check its build. `RSK-104`, `RSK-110`: not looked at in full.
- `PRL-050`, `PRL-051`, `PRL-053`: not looked at beyond the types.
- `STF-007`: `StartDisplay` is unbuilt. `STF-050`, `STF-051`: not proven.
- `OPS-002`: not looked at. `OPS-111`: `PutFilter` is unbuilt; it must refuse codes that can hold personal values.
- `AGT-081`, `AGT-082`: no use of `claim_transfer` or the emergency stop seen in `agents`.
