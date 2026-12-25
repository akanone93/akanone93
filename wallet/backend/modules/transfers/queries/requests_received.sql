-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT transfer.request_view(r, $1)::text FROM transfer.money_request r
WHERE r.payer_party_id = $1 AND r.id > $2 AND NOT EXISTS (SELECT 1 FROM transfer.sender_block b
    WHERE b.party_id = $1 AND b.blocked_party_id = r.requester_party_id)
ORDER BY r.id LIMIT $3
