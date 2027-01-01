-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.id, o.merchant_id, o.amount, o.currency, o.state, o.reason
FROM payment.program_payment AS o WHERE o.mandate_id = $1 AND o.order_id = $2 LIMIT 1
