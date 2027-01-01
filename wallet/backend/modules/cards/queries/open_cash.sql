-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.id::text FROM cards.cash_order AS o
WHERE o.party_id = $1 AND o.state IN ('quoted', 'ready', 'asked') LIMIT 1
