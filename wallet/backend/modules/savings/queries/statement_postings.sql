-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(o)::text
FROM savings.interest_posting AS o
WHERE o.subject_id = $1 AND o.state = 'done'
    AND o.to_date BETWEEN $2::text::date AND $3::text::date
ORDER BY o.to_date
LIMIT 1100
