-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.outlet (outlet_id, agent_row, agent_id, number, public_name, address_text,
    location, services, hours, accessible, languages, ussd_phone_ref, state)
VALUES ($1, $2, $3, agents.next_number(), $4, $5, $6::text::jsonb,
    coalesce(string_to_array(nullif($7, ''), ','), '{}'), $8::text::jsonb, $9,
    coalesce(string_to_array(nullif($10, ''), ','), '{}'), $11, 'setup') RETURNING number
