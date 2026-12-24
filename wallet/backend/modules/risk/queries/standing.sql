-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.subject, s.rating, s.unclear, s.hold_each
FROM risk.standing($1, $2, $3, $4, $5) AS s LIMIT 100
