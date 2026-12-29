<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Frame part 18: rights of staff in every program; approval of another phone

## State and proven

- `kit/program/src/staffed`: every program takes keys from the key ceremony (files `site`,
  `custodians`, `staff-keys` of the folder of keys) and assignments from `staff.WatchLists`,
  checks each entry and keeps what passes in `kit_staff_*` of its own schema.
- Real programs (`parts/staffing/tests/real.rs`): 403 without the right, 200 with it, taken away
  within 5 s, both also after a hard stop of the reading program.
- `kit/program/src/approved.rs`: `Marked` declares the content, `Identity` asks over the wire;
  from the door to the module against a listener that answers as `identity`.

## Open

- First access administrators of a cell: not decided; tests write them as test data.
- No acting program declares `Common::marked` yet, so no real operation gets an approval.
- A program needs `staff-keys`, `custodians`, `site` in its keys folder, and `staff.address` and
  `identity.address`; the installation files are not generated.
- The purposes of `identity` need one rule per acting module and operation for
  `identity.VerifyApproval` with the fields `approvalId`, `partyId`, `level`.
- `identity` does not see the session of an approval (no line in the register of calls).
- Further keys of persons reach no part; `STF-022`/`STF-026` are not checked again by parts.
- `staff.listAge` and `staff.loosenWait` are fixed at 10 min and 24 h in the parts.
- `tools/crash` register fails for files outside this order (`parts/identity/src/remote.rs`,
  `guard/door/src/client.rs`).

## Traps

- The content that `staff` signs for an assignment is the `jsonb` text of
  `staff.assignment_text`; `staffed/check.rs` makes the same text again.
- A module call to the vault without a person needs a purpose rule and `Audit::read`.
