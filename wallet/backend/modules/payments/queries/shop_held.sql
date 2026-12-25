-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.merchant_id, p.code_id, p.amount, p.tip FROM payment.purchase p
WHERE p.id = $1 AND p.party_id = $2
LIMIT 1
