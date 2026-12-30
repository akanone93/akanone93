-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.value FROM party.contact AS c
WHERE c.party_id = $1 AND c.state IN ('pending', 'verified') ORDER BY c.id LIMIT 100
