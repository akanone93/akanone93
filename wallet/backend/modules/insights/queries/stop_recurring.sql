-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE insight.recurring SET state = 'stopped'
WHERE party_id = $1 AND state IN ('detected', 'confirmed')
    AND (next_date + CASE every WHEN 'week' THEN interval '7 days'
        WHEN 'month' THEN interval '1 month' ELSE interval '1 year' END)::date + $3::integer
        < $2::text::date
