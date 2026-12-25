-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT accounts.shown(l)::text FROM accounts.link AS l WHERE l.id = $1 AND ($2::text IS NULL OR l.party_id = $2) ORDER BY (l.status = 'removed'), (l.held_as <> 'owner'), l.party_id, l.row_id LIMIT 100
