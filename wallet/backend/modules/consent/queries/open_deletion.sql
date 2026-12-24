-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id::text FROM consent.request AS r
WHERE r.party_id = $1 AND r.type = 'deletion' AND r.state NOT IN ('finished', 'refused')
LIMIT 1
