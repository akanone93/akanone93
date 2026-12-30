-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT transfer.request_view(r, $3)::text FROM transfer.money_request r
WHERE r.id = $1 AND r.origin = 'link' AND r.link_hash = $2 AND r.requester_party_id <> $3
    AND NOT EXISTS (SELECT 1 FROM transfer.sender_block b
        WHERE b.party_id = $3 AND b.blocked_party_id = r.requester_party_id)
LIMIT 1
