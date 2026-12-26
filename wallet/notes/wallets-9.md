<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# wallets-9: connected mode, safeguarding, death, new currency

## State
- WAL-050, 052, 055, 070, 091: built before this order; tests name the IDs; rows set to WIP.
- WAL-022, 024 to 029 (connected mode): not built; rows stay SPEC.
- WAL-092 (both currencies): not built; row stays SPEC.

## Proven
- `tests/server/safeguarding.rs`, `estates.rs`, `endings.rs`, `replacement.rs`.

## Open
- WAL-091: conversion of own limits and running mandates belongs to other modules.
- WAL-092: needs the period named by the pack, and quotes and receipts of other modules.
- Connected mode needs the connector type `wallet_provider`, the signed `hold`
  statement, instruction and permit of the guard exit `wallet`, and `posting_step`
  with `last_balance` (migrations 0417 to 0420 are unused).

## Next
- Connected mode, starting with the recorded step and `unknown` (WAL-024), then WAL-025.

## Traps
- A connected path must never decide on `last_balance` (WAL-022).
