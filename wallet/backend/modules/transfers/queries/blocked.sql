-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM transfer.sender_block b
    WHERE b.party_id = $1 AND b.blocked_party_id = $2)
LIMIT 1
