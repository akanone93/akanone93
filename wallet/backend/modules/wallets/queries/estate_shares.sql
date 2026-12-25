-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.receiver, s.ppm, s.amount, s.state, s.movement_id
FROM wallet.estate_share AS s
WHERE s.estate_id = $1
ORDER BY s.place
LIMIT 1000
