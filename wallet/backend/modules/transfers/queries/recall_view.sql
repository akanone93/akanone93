-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT transfer.recall_view(r)::text FROM transfer.recall r
WHERE r.id = $1::text::uuid AND (r.requester_party_id = $2 OR r.receiver_party_id = $2)
LIMIT 1
