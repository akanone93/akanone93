<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Frame part 15: sign-in and approval through the real programs (side A)

State: NOT complete. Point 1 in part, point 5 in part. Points 2, 3, 4 not begun.

## Proven
- `parts/identity` calls `wallet-pin` (all ten operations), `guard.EndKey` and `parties`
  (`FindByValue`, `GetMasked`, `ChangePhone`) over TLS; settings `pin.address`, `guard.address`,
  `people.address`; PIN keys in `keys/pin-proof` (`<name> <hex>`).
- With the real `people`: a number and a masked name are read; a program that is away gives nothing.
- `staff.PrepareChange`/`SignChange` and `AddKey` refuse a counter that does not rise.

## Not proven
- No call of a real `wallet-pin` or `wallet-guard`: the wire to them is checked only by reading
  their doors. Only the error mapping and the address that answers nobody are tested.

## Open (blocks)
- `register_key`: the port gives the enrolment bytes alone; `guard.RegisterKey` needs keys and a
  confirmation. Stays unanswered.
- `check_right`: no document names the right of a role switch. Stays unanswered.
- `party.ChangePhone` is refused (403) for a module call without a person, and needs a `proof`
  that `people` cannot check. A changed number stays unentered.
- The code by SMS has no sender, so no phone can be registered through the programs.

## Next
- Test with `wallet-pin` and `wallet-guard`: their test support lives in `wallet/guard`.
- A refused counter at a change is not recorded (`KEY_COUNTER_BACK` only at sign-in); release of a
  setting (`settings.rs`) and signatures beside a pass are not counted.

## Traps
- A purpose line of `parties` names the members of the answer (`matches`, `party`).
- A change of number waits at least 1 h by a constraint of the database.
