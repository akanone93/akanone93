-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.debit SET state = 'executed', movement_id = $3,
    reclaim_until = CASE WHEN class = 'debit'
        THEN greatest((to_timestamp($1::bigint / 1000.0) AT TIME ZONE 'UTC')::date + $4::int,
            ((to_timestamp($1::bigint / 1000.0) AT TIME ZONE 'UTC')::date + make_interval(months => $5))::date)
        ELSE (to_timestamp($1::bigint / 1000.0) AT TIME ZONE 'UTC')::date + $4::int END
WHERE id = $2 AND state = 'announced'
