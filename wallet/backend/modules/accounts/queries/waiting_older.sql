-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT accounts.shown(l)::text FROM accounts.older AS o JOIN accounts.link AS l ON l.row_id = o.link WHERE NOT o.ready AND l.status <> 'removed' ORDER BY o.tried_at NULLS FIRST, l.row_id LIMIT 20
