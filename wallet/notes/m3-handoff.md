<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Hand-off of the task M3: partners

State of 2026-12-29, branch `feat/m3-partners`, based on `feat/m2-services` (not merged then).

| Module | Built | Not built |
|---|---|---|
| `settlement` | all but one row | `STL-014`: needs `MOV-103` of `movement` |
| `merchants` | all but one row | `MER-100`: tax papers of a shop belong to `business` |
| `agents` | all but two rows | `AGT-081`, `AGT-082`: see questions |

Every built row is `WIP`: `DONE` needs a review by a separate session (`VER-013`), and the codes E
(simulators), L (RI-1) and A have nowhere to run yet.

The outlet page `assist` has the help text for USSD. Its other half waits for the questions.

## Questions to the maintainer

1. `payment.Prepare*` and `transfer.Prepare*` refuse the caller `agent` (`WLT-0004`), as whom an agent
   acts for is not specified. May an agent with right `assist` pay from the float of the own outlet?
2. The stop code of a customer on an outlet's screen: the plugin check allows no field for it, and
   the protected input (`CR-0012`) does not exist. Wait for it?
3. A library for PDF: batches, posters of merchants, statements of accounts.
4. `settlement.EndPayoutAccount`: which approval?

## For the lead

- The interface of `settlement` grew by `deliveredToWatch`; registers and pictures are new.
- `movement-fake` is red as before, only `movement.Replay`, refused on purpose.
