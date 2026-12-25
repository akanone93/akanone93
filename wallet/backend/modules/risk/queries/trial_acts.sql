-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.id, d.facts, coalesce(r.result = 'confirmed', false)
FROM risk.decision AS d LEFT JOIN risk.result AS r ON r.decision_id = d.id
WHERE d.at > transaction_timestamp() - interval '30 days' AND (d.at, d.id) > (
    coalesce((SELECT x.at FROM risk.decision AS x WHERE x.id = $1), '-infinity'), $1
)
ORDER BY d.at, d.id LIMIT $2
