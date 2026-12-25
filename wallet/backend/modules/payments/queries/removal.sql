-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH given AS (
    SELECT g.source, g.external_code FROM jsonb_to_recordset($1::text::jsonb)
        AS g(source text, external_code text))
SELECT count(*), count(*) FILTER (WHERE NOT EXISTS (SELECT 1 FROM given g
        WHERE g.source = b.source AND g.external_code = b.external_code)),
    count(*) FILTER (WHERE b.source = 'connector')
FROM payment.biller b WHERE b.state <> 'stopped'
