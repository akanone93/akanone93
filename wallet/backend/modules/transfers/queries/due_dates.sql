-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT coalesce(string_agg(transfer.due(s, n)::text, ',' ORDER BY n), '')
FROM transfer.schedule s, generate_series(s.next_number, s.next_number + $2 - 1) AS n
WHERE s.id = $1
LIMIT 1
