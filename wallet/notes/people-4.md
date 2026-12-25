<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary -->

# people-4: rest of support and trust

## State

- Step boundaries for both modules, with stop tests; their lines left `tools/crash/lacking.txt`.
- W-0022 answers for P2 built, and the block after five wrong call codes.
- Trust server side: TRS-032..037, 044..046, 054, 071, 075 (`WIP`). TRS-020 is not built.
- Support: SUP-001, 004, 006, 011, 083, 084, 088, 089 (`WIP`).
- Abilities of staff P2 no. 8, 9, 10, 14 as operations with rights of their own.

## Proven (each run on this branch)

- `t.sh -f support`, `-f trust`, both fake suites, `crash --test register`: green.
- `make wallet-registers-check`, `wallet-gen-check`, `wallet-fakes-check`, `wallet-fmt-check`: green.
- `kit-events --test schemas`: no finding for support or trust; savings findings remain.
- Not run: the whole workspace, `make wallet-check`.

## Next

- The program wires the new ports (`role_limit`, trusted rule, first payment rule, notices,
  help report, satisfaction) into movement, configuration and the start page of the app.
- Without `role_limit` wired, every provisional credit and compensation is refused.
- TRS-020 needs the module of schedules.
- W-0022 P2 no. 2 only partly: the kit hands on staff identifiers, no signature bytes for
  `risk` and `watch`.
- No step boundaries on reads; the two reading abilities record before they answer.

## Traps

- `provisional_credit` and `compensate` are private: only the signed operations reach them.
- A `waiting` payment answer is stored for its key; asking again needs a new key.
- `World::set` disables triggers: a given row needs its `cause_id`.
- Staff texts with seven or more digits, spelled or written, are refused.
- The test suites of support and trust take 2 to 6 minutes each, above the one minute aimed at.
- `consent` counts the entries of the register: a new personal field changes that number.
