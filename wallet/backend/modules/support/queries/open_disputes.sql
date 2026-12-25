-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.id, d.movement_id FROM support.dispute AS d
WHERE d.party_id = $1 AND d.state <> 'closed' ORDER BY d.id LIMIT 200
