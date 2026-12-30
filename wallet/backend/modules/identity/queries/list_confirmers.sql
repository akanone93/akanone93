-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT k.party_id, k.outlet_id, k.state, k.since, k.ended_at,
    count(c.recovery_id) FILTER (WHERE c.at > transaction_timestamp() - interval '24 hours'),
    count(c.recovery_id) FILTER (WHERE c.at > transaction_timestamp() - interval '30 days'),
    count(c.recovery_id) FILTER (WHERE r.state IN ('refused', 'stopped'))
FROM identity.confirmer AS k
LEFT JOIN identity.recovery_confirmation AS c ON c.confirmer = k.party_id
LEFT JOIN identity.recovery AS r ON r.id = c.recovery_id
WHERE ($1::text IS NULL OR k.state = $1) AND ($2::uuid IS NULL OR k.party_id > $2)
GROUP BY k.party_id
ORDER BY k.party_id
LIMIT $3
