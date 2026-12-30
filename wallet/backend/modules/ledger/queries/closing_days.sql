-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_char(d.business_date, 'YYYY-MM-DD'),
    -- A full proof of this closing that still waits for its result is taken up again.
    CASE WHEN p.result = 'running' AND p.started_at >= d.settled_at THEN p.number END
FROM ledger.day AS d LEFT JOIN ledger.proof AS p ON p.number = d.proof_number
WHERE d.state = 'closing' AND NOT coalesce(p.result = 'failed'
    AND p.finished_at > now() - $1::int8 * interval '1 second', false)
ORDER BY d.business_date LIMIT 31
