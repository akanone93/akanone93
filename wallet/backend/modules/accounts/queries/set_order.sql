-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE accounts.link AS l SET position = o.position, on_start = o.on_start FROM jsonb_to_recordset($2::text::jsonb) AS o (row_id uuid, position integer, on_start boolean) WHERE l.row_id = o.row_id AND l.party_id = $1 AND l.status <> 'removed'
