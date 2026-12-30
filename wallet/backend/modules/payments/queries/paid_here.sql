-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM payment.purchase p
WHERE p.bill_key = $1 AND p.party_id = $2 AND p.state = 'succeeded')
LIMIT 1
