-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.data_review SET asked_at = transaction_timestamp()
WHERE id = $1 AND state = 'overdue' AND lowered_to IS NOT NULL AND NOT lowered
    AND (asked_at IS NULL
        OR asked_at <= transaction_timestamp() - $2::bigint * interval '1 millisecond')
RETURNING party_id, level_before, lowered_to
