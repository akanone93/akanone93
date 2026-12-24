-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT CASE WHEN coalesce(bool_or(c.kind = 'aml' AND c.result = 'suspicion'), false) THEN 'suspicion'
        WHEN coalesce(bool_or(c.result = 'confirmed'), false) THEN 'raised'
        WHEN coalesce(bool_or(c.kind = 'aml' AND c.result = 'watch'), false) THEN 'watch'
        ELSE 'usual' END,
    EXISTS (SELECT 1 FROM risk.screening AS s WHERE s.subject = $1 AND s.state = 'match'
        AND s.at > coalesce((SELECT r.lifted_at FROM risk.rating AS r WHERE r.party = $1),
            '-infinity'))
FROM risk.case_file AS c
WHERE c.party = $1 AND c.state = 'decided'
    AND c.decided_at > transaction_timestamp() - $2::int * interval '1 day'
LIMIT 1
