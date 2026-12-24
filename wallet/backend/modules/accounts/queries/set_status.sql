-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE accounts.link SET status = $3, reason_class = $4, next_step = $5, limited_at = CASE WHEN $3 = 'limited' THEN coalesce(limited_at, transaction_timestamp()) END WHERE kind = $1 AND ref = $2 AND status <> 'removed'
