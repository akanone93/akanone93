-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO staff.ceremony (id, challenge, browser_key, expires_at)
VALUES ($1, $2, $3, date_trunc('milliseconds', transaction_timestamp()) + interval '2 minutes')
RETURNING expires_at
