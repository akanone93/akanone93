-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.purchase SET settled_at = transaction_timestamp() WHERE quote_id = $1
RETURNING id, party_id, kind, coalesce(biller_id, merchant_id), movement_id, state, amount, currency, returns_token
