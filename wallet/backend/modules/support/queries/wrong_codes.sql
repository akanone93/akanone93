-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.staff, count(*)::bigint FROM support.call_attempt AS a
WHERE a.staff IN (SELECT n.staff FROM support.call_attempt AS n WHERE n.alerted_at IS NULL
        AND n.at > transaction_timestamp() - interval '24 hours')
    AND a.at > transaction_timestamp() - interval '24 hours'
GROUP BY a.staff HAVING count(*) >= 3 ORDER BY a.staff LIMIT 50
