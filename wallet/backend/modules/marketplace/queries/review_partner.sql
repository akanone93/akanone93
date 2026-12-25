-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.partner SET changed_by = $2, changed_second = $3, reason_code = $4,
    reviewed_at = date_trunc('milliseconds', transaction_timestamp()),
    next_review = date_trunc('milliseconds', transaction_timestamp())
        + make_interval(days => ($5::bigint)::integer)
WHERE id = $1 AND state = 'active'
