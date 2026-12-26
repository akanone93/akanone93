-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT o.what, o.id FROM (
    SELECT 'loan' AS what, l.id FROM lending.loan AS l
    WHERE l.borrower = $1 AND l.state NOT IN ('repaid', 'cancelled')
    UNION ALL
    SELECT 'guarantee', g.id::text FROM lending.guarantee AS g
    WHERE g.guarantor_party_id = $1 AND g.state = 'accepted'
) AS o ORDER BY o.what, o.id LIMIT 200
