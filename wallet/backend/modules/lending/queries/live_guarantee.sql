-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT g.id::text, g.state, coalesce(g.guarantor_party_id, ''), g.informed, v.guarantee_ref
FROM lending.guarantee AS g
    JOIN lending.guarantee_view AS v USING (application_id, offer_version)
WHERE g.application_id = $1 AND g.state IN ('invited', 'accepted')
LIMIT 1
