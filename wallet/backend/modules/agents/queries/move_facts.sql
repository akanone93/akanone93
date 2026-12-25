-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.location::text, o.move_location::text, EXISTS (SELECT FROM agents.visit AS v
    WHERE v.visit_id::text = $2 AND v.outlet_id = o.outlet_id AND v.kind = 'move'
        AND v.result = 'passed')
FROM agents.outlet AS o WHERE o.outlet_id = $1
LIMIT 1
