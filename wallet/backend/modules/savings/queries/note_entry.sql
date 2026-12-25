-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO savings.goal_entry (movement_id, goal_id, amount, business_date)
VALUES ($1, $2, $3, $4::text::date)
ON CONFLICT (movement_id) DO NOTHING
RETURNING goal_id
