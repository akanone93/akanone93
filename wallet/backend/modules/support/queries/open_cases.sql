-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.movement_id FROM support.complaint AS c
WHERE c.party_id = $1 AND NOT c.done ORDER BY c.id LIMIT 200
