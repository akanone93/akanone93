-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, l.relation FROM (
    SELECT k.other_id AS id, k.relation FROM risk.case_link AS k WHERE k.case_id = $1
    UNION SELECT k.case_id, k.relation FROM risk.case_link AS k WHERE k.other_id = $1) AS l
JOIN risk.case_file AS c ON c.id = l.id AND c.kind NOT IN ('aml', 'insider')
ORDER BY c.id LIMIT 100
