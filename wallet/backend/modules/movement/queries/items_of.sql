-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The container of each item among these movements.
SELECT r.movement_id, o.movement_id, o.content_hash
FROM movement.item_run AS r JOIN movement.container_order AS o ON o.container_id = r.container_id
WHERE r.movement_id = ANY ($1)
LIMIT cardinality($1)
