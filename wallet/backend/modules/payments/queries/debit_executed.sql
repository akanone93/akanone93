-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.debit SET state = 'executed', movement_id = $3,
    reclaim_until = CASE WHEN class = 'debit'
        THEN greatest(day + $4::int, (day + make_interval(months => $5))::date)
        ELSE day + $4::int END
WHERE id = $2 AND state = 'announced' AND $1::bigint > 0
