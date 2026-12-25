-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.satisfaction (subject_id, owner)
SELECT s.id, s.owner FROM (
    SELECT c.id, c.owner FROM support.conversation AS c
    WHERE c.id = $1 AND c.state IN ('solved', 'closed')
    UNION ALL
    SELECT p.id, p.owner FROM support.complaint AS p
    WHERE p.id = $1 AND p.state IN ('answered', 'closed')
    UNION ALL
    SELECT d.id, d.owner FROM support.dispute AS d WHERE d.id = $1 AND d.state = 'closed'
) AS s
WHERE s.owner = $2
ON CONFLICT DO NOTHING
