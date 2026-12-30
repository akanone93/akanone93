-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (accounts.shown(l) || jsonb_build_object('entry_amount', e.amount, 'entry_state', e.state))::text FROM accounts.entry AS e JOIN accounts.link AS l ON l.row_id = e.link WHERE e.movement_id = $1 AND l.status <> 'removed' AND ($2::text IS NULL OR l.party_id = $2) ORDER BY (l.held_as <> 'owner'), l.row_id LIMIT 10
