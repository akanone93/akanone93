-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.assistant SET rights = coalesce(string_to_array(nullif($3, ''), ','), '{}'),
    limit_per_service = $4, limit_per_day = $5, currency = $6, working_hours = $7::text::jsonb,
    active = $8
WHERE outlet_id = $1 AND party_id = $2 AND active RETURNING party_id
