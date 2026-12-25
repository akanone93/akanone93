-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.visit (agent_row, outlet_id, kind, result, planned_date, staff_id, photographs,
    located, note_ref)
VALUES ($1, $2, $3, $4, $5::text::date, $6, coalesce(string_to_array(nullif($7, ''), ','), '{}'),
    $8, $9) RETURNING visit_id::text
