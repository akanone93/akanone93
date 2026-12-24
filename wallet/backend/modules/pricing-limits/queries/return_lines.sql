-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.receiver, l.party, r.gross, r.net, r.taken_now
FROM pricing.return_lines AS r
JOIN pricing.commission_lines AS l ON l.movement_id = r.movement_id AND l.receiver = r.receiver
WHERE r.return_id = $1
ORDER BY r.receiver
LIMIT 1000
