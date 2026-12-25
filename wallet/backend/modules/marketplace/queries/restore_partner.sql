-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.partner SET state = 'active', changed_by = $2, changed_second = $3,
    reason_code = $4, stoppers = '{}',
    reviewed_at = CASE WHEN $5 THEN date_trunc('milliseconds', transaction_timestamp())
        ELSE reviewed_at END,
    next_review = CASE WHEN $5 THEN date_trunc('milliseconds', transaction_timestamp())
        + make_interval(days => ($6::bigint)::integer) ELSE next_review END
WHERE id = $1 AND state = 'suspended'
