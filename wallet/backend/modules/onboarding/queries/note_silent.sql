-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.closure AS c SET silent = $2, silent_told = CASE
        WHEN c.effective_at + $3::bigint * interval '1 millisecond' <= transaction_timestamp()
        THEN ARRAY(SELECT DISTINCT m FROM unnest(o.silent_told || $2) AS m ORDER BY m)
        ELSE o.silent_told END
FROM (SELECT p.id, p.silent_told FROM onboarding.closure AS p WHERE p.id = $1) AS o
WHERE c.id = o.id
RETURNING ARRAY(SELECT unnest(c.silent_told) EXCEPT SELECT unnest(o.silent_told) ORDER BY 1)
