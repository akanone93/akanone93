-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(c)::text, a.movement_id, a.id::text, coalesce(a.stand_in, false),
    coalesce(a.channel = 'cash_machine', false)
FROM cards.clearing AS c LEFT JOIN cards.authorisation AS a ON a.id = c.authorisation_id
WHERE c.state = 'due' ORDER BY c.connector, c.clearing_ref LIMIT 200
