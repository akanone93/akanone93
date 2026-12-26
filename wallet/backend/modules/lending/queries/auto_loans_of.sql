-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT l.id FROM lending.loan AS l
WHERE l.borrower = $1 AND l.auto_state = 'on' AND l.state IN ('active', 'overdue', 'restructured')
ORDER BY l.id LIMIT 20
