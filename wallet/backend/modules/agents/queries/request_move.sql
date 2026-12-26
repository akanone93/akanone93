-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet SET move_address = $2, move_location = $3::text::jsonb
WHERE outlet_id = $1 AND state <> 'closed' RETURNING outlet_id
