-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.loan AS l SET day_done = $2::text::date, days_late = r.days,
    arrears_class = nullif(r.class, '')
FROM jsonb_to_recordset($1::text::jsonb) AS r (id text, days integer, class text)
WHERE l.id = r.id
