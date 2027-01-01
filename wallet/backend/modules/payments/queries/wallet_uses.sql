-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- What is tied to a wallet (WAL-080): its kind, its ID and what frees the wallet.
SELECT 'auto_pay', a.mandate_id, 'payment.CancelAutoPay' FROM payment.auto_pay AS a
WHERE a.source_kind = 'wallet' AND a.source_id = $1 AND a.state <> 'cancelled'
ORDER BY a.mandate_id LIMIT 100
