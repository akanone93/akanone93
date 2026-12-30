-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.state FROM market.partner AS p WHERE p.party_id = $1 AND p.state <> 'ended'
LIMIT 1
