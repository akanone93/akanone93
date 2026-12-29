<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Frame part 11: stop orders and the sign-in of staff

State: main path done. `parts/staffing/tests/real.rs` runs `wallet-watch`, `staff-access` and
`staff-configuration`: first start refused, sign-in, pass taken by the second program, changed
token refused, key stopped, next call and next sign-in refused, both parts confirm.
Forged, changed, other-cell and gapped orders and half-signed lifts: `kit/program` tests.

## Open (parked)

- `identity` port `stops` still refuses: wired, `identity.ListSessions` of its end-to-end test gave 401 (reverted).
- The first list gives keys but no persons: the test writes the person and keys by SQL.
- Staff settings are not read from `configuration`; the test writes `managedComputers=optional` by SQL.
- "Reads the configuration": answers 403, since no part has the rights of staff. Only the pass is proven.
- Gate asks cell, part, module, party; key and account have no caller there, release is not asked.
- A security key counter that goes back is not refused by `staff` (not tried).
- A part that confirms for another: prevented by the certificate, no test with the real watch.
- Watch away later: no end-to-end test.
- Maker certificates, directory reports, lifting keys and the watch's outside sources: no source.
- A sign-in whose token cannot be signed leaves an open session, which counts towards the maximum.
- `watch` test `separation` fails: registers lack `staff.PrepareChange` (seen also in this branch).
- Status columns of the documents not changed.
