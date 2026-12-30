-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The files of this program beside what the database has applied.
SELECT coalesce(applied.number, known.number), applied.number IS NOT NULL,
    coalesce(applied.name = known.name AND applied.hash = sha256(convert_to(known.sql, 'UTF8')),
        false)
FROM kit.migrations AS applied
FULL JOIN unnest($1::int4[], $2::text[], $3::text[]) AS known (number, name, sql)
    ON known.number = applied.number
ORDER BY 1
