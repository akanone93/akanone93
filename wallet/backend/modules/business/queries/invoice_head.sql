-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('wallet', i.wallet_id, 'gross', i.gross, 'currency', i.currency,
    'registration', i.registration, 'invoice', business.invoice_json(i), 'authority', i.authority)::text
FROM business.invoice i WHERE i.account_id = $1 AND i.wallet_id = ANY ($2) AND i.id = $3
LIMIT 1
