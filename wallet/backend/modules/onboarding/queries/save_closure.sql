-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.closure SET state = $2, restricted = $3, held = $4, finished = $5,
    checked_at = CASE WHEN $2 = 'closing' AND state = 'waiting'
        THEN transaction_timestamp() ELSE checked_at END,
    history_until = coalesce(history_until, date_trunc('milliseconds', transaction_timestamp())
        + $6::bigint * interval '1 millisecond')
WHERE id = $1
