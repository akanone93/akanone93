-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.hypercare (day, success_ppm, complaints_ppm, money_differences, support_ppm)
SELECT (transaction_timestamp() AT TIME ZONE 'UTC')::date, r.success_ppm, r.complaints_ppm,
    r.money_differences, r.support_ppm
FROM migration.wave AS w, (SELECT x.success_ppm, x.complaints_ppm, x.money_differences, x.support_ppm, x.taken_at
    FROM migration.reading AS x ORDER BY x.id DESC LIMIT 1) AS r
WHERE w.number = 7 AND w.opened_at IS NOT NULL
    AND (w.done_at IS NULL OR w.done_at + make_interval(days => $1) > transaction_timestamp())
    AND r.taken_at >= transaction_timestamp() - interval '5 minutes'
ON CONFLICT DO NOTHING
