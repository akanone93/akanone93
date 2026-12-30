-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT c.movement_id, c.until_ms, c.give_back, x.party
FROM movement.claim AS c LEFT JOIN movement.claimed AS x ON x.movement_id = c.movement_id
WHERE c.movement_id = ANY ($1)
LIMIT cardinality($1)
