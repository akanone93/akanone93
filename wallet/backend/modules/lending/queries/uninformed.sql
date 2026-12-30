-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT g.id::text, g.guarantor_party_id, v.guarantee_ref
FROM lending.guarantee AS g
    JOIN lending.guarantee_view AS v USING (application_id, offer_version)
WHERE g.state = 'accepted' AND NOT g.informed ORDER BY g.id LIMIT $1
