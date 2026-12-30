-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT transfer.request_view(r, $1)::text FROM transfer.money_request r
WHERE r.requester_party_id = $1 AND r.id > $2
ORDER BY r.id LIMIT $3
