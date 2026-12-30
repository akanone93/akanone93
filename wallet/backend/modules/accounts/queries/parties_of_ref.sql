-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT l.party_id FROM accounts.link AS l WHERE l.kind = $1 AND l.ref = $2 AND l.status <> 'removed' LIMIT 1000
