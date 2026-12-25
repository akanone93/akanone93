-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.assistant AS s (outlet_id, party_id, rights, limit_per_service, limit_per_day,
    currency, working_hours, active)
VALUES ($1, $2, coalesce(string_to_array(nullif($3, ''), ','), '{}'), $4, $5, $6,
    $7::text::jsonb, true)
ON CONFLICT (outlet_id, party_id) DO UPDATE SET rights = excluded.rights,
    limit_per_service = excluded.limit_per_service, limit_per_day = excluded.limit_per_day,
    currency = excluded.currency, working_hours = excluded.working_hours, active = true
WHERE NOT s.active RETURNING party_id
