-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT a.id FROM lending.application AS a WHERE a.state = 'checking'
UNION
SELECT o.application_id FROM lending.offer AS o
    JOIN lending.application AS a ON a.id = o.application_id AND a.state = 'offered'
    WHERE o.void AND o.version = (SELECT max(n.version) FROM lending.offer AS n
        WHERE n.application_id = o.application_id)
ORDER BY 1 LIMIT $1
