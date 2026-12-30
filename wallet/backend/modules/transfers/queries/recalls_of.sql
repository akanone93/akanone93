-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT transfer.recall_view(r)::text FROM transfer.recall r
WHERE (r.requester_party_id = $1 OR r.receiver_party_id = $1) AND r.id::text > $2
    AND ($3 = '' OR r.movement_id = $3)
ORDER BY r.id LIMIT $4
