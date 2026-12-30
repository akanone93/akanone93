-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id, m.created_ms FROM movement.movement AS m
WHERE movement.leaves(m.movement_type) AND m.state IN ('authorised', 'dispatched', 'pending') AND (m.created_ms, m.id) > ($2, $3)
ORDER BY m.created_ms, m.id LIMIT $1
