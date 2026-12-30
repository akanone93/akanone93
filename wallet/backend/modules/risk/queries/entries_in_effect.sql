-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.id, e.list, e.subject, e.exempts, e.amount_max, e.currency
FROM risk.entries_in_effect($1, $2) AS e
ORDER BY (e.list <> 'block'), e.id LIMIT 1000
