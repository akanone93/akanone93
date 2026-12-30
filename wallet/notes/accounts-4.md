<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Accounts: statements, letters, sharing, top-ups

Built: `ACC-050` to `057`, `060` to `062`, `066`; `005`, `010`, `040`, `042` on the side of the module.

Proven on a real database (`cargo test -p accounts --all-features`): sums that differ by one unit issue
nothing; one paper and one fee for one request, also at one moment; a fee booked only for a made
letter and released for one that is not; the month once; a changed file is not given out; no password
in any row; the table refuses every other way.

- `papers.rs` is the port of all others; without it the operations answer `FeatureDisabled`.
- Jobs: `make_papers` (often), `begin_monthly` and `expire_papers` (daily). Event of `movement`:
  `letter_paid`. For `messages`: `mini_lines`.
- The suite of the interface runs in six parts, about 45 s each.

Not built, and why:
- `ACC-011`: the subject `account_bank_link` is not declared in `wallet/proofs` (approvals).
- `ACC-015`: the tables of the connectors. `ACC-044`: a call carries no address.
- `ACC-024`, `063` to `065`: pages and the widget of the phone.
- A renderer of PDFs that seals with the document key: a library, and a key that may sign.
