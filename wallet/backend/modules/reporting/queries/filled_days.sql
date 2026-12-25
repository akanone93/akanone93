-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Whether every day of the period is filled, and the newest time of them.
SELECT count(*) = ($3::text::date - $2::text::date) + 1,
    (extract(epoch FROM max(as_of)) * 1000)::bigint
FROM report.filled
WHERE data_set = $1 AND day BETWEEN $2::text::date AND $3::text::date
LIMIT 1
