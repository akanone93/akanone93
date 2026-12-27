-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.payer_ref, r.network_request_ref, encode(n.value_hash, 'hex')
FROM transfer.money_request r
JOIN transfer.network_account n ON n.request_id = r.id
WHERE r.id = $1 AND r.payer_party_id = $2 AND r.origin = 'network'
LIMIT 1
