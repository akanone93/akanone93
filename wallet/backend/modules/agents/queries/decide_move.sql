-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet SET
    location = CASE WHEN $2 THEN move_location ELSE location END,
    address_text = CASE WHEN $2 THEN move_address ELSE address_text END,
    move_location = NULL, move_address = NULL
WHERE outlet_id = $1 AND move_location IS NOT NULL RETURNING outlet_id
