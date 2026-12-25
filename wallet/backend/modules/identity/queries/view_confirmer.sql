-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT k.outlet_id, k.state, k.since, k.ended_at,
    count(c.recovery_id) FILTER (WHERE c.at > transaction_timestamp() - interval '24 hours'),
    count(c.recovery_id) FILTER (WHERE c.at > transaction_timestamp() - interval '30 days'),
    count(c.recovery_id) FILTER (WHERE r.state IN ('refused', 'stopped'))
FROM identity.confirmer AS k
LEFT JOIN identity.recovery_confirmation AS c ON c.confirmer = k.party_id
LEFT JOIN identity.recovery AS r ON r.id = c.recovery_id
WHERE k.party_id = $1
GROUP BY k.party_id
LIMIT 1
