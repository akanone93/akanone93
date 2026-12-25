-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT business_date::text, encode(control_sum, 'hex'), file, alerted,
    (extract(epoch FROM first_try) * 1000)::bigint
FROM report.gl_delivery
WHERE state = 'queued' AND business_date > coalesce($1::text::date, '-infinity')
ORDER BY business_date
LIMIT 100
