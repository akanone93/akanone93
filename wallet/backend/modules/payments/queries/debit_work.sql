-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.id FROM payment.debit d
WHERE (d.state = 'announced' AND (NOT d.told_coming OR $4::text IS NULL
        OR d.day <= greatest($4::text::date, (to_timestamp($1::bigint / 1000.0) AT TIME ZONE 'UTC')::date + $2::int)))
    OR (d.state IN ('executed', 'refused') AND NOT d.told_end)
    OR (d.state = 'executed' AND d.claimed_on IS NOT NULL)
ORDER BY d.day, d.id LIMIT $3
