-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.reported_account SET told_at = transaction_timestamp()
WHERE entry_id = $1 AND state = 'withdrawn' AND told_at IS NULL
