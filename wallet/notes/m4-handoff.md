<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# M4 products: hand-over

Branch `feat/m4-products`. It contains `feat/m3-partners`.

- Loans: `LND-121` (the day-end in pages beside one another) and `LND-152` (one creation at a
  lender) are built, with them the copy of `LND-151` and the quote at a lender; no row of
  `lending.md` is open. See `w6-02.md`.
- Savings, insurance, investments and pricing-limits had no open row.
- Accounts: statements, letters, sharing, top-ups and mini statements. See `accounts-4.md`.
- `kit_db` has `Context::transactions_boxed`: one work for several items, each in a transaction on
  a connection of its own; the context stays borrowed, so no call to outside falls into one.

## Changed interfaces
- `RequestStatement`, `PrepareDocument` and `PrepareTopUp` act outside before they write.
- `GetLoan` and `ListLoans` answer `outdated`; the port `Lender` has `create`, `made` and `copy`,
  `Movements` has `arrived`, `Terms` has `capabilities`, `pays_out` and `copy_seconds`.
- The accounts port `Papers` is new; without it the six operations stay refused.

## Not proven
- Codes L (RI-1) and E (simulators): no such run. The adapters to connectors are not wired.
- No independent review of the new rows.

## Questions
1. Which library makes PDFs, and with which key are statements sealed (`ACC-052`)?
2. Which address does a public check carry, so that `ACC-044` can count by it?
3. `account_bank_link` as a subject of proofs, for `ACC-011` (approvals).
