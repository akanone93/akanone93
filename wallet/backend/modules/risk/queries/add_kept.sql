-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.kept (movement, restriction, report, reporter, wallet, amount, currency, ends_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, transaction_timestamp() + $8::int * interval '1 second')
RETURNING ends_at
