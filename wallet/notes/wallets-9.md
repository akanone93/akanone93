<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# wallets-9: connected mode, safeguarding, death, new currency

## State
- WAL-022, 024 to 029: `src/connected/`, migration 0417. WAL-092: `src/both.rs`, 0418.
- WAL-050, 052, 055, 070, 091: built before; tests name the IDs. All rows WIP.

## Proven
- `tests/server/connected.rs` against the stand-in `bank.rs`: lost answers, wrong
  statements, guard and provider refusals, a stop at every boundary.

## Open
- `ModalProvider` offers both modes (`tests/server/modes.rs`); in connected mode opening,
  closing, entries, reversal by posting ID and partial release are refused. No `FirstThenBook`.
- `BankSystem`, `WalletExit` and `MovementOwner` are not implemented by connectors, guard or
  movement; nothing builds `ModalProvider` from the setting yet.
- WAL-091: own limits and running mandates belong to other modules.
- WAL-092: the balance, quote and receipt messages have no second amount yet.

## Next
- The real ports, then the refused operations of connected mode.

## Traps
- Amounts have no figure in their debug form: hashed contents are written field by field.
- `last_balance` never decides anything (WAL-022).
