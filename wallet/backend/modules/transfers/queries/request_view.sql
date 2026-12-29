-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT transfer.request_view(r, $2)::text FROM transfer.money_request r
WHERE r.id = $1 AND (r.payer_party_id = $2 OR r.requester_party_id = $2)
LIMIT 1
