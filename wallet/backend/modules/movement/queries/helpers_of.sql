-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT h.movement_id, h.person
FROM movement.helped AS h
WHERE h.movement_id = ANY ($1)
LIMIT cardinality($1)
