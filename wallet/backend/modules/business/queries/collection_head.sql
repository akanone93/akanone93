-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('wallet', c.wallet_id, 'currency', c.currency, 'largest',
    (SELECT coalesce(max(l.amount), 0) FROM business.line l
        WHERE l.collection_id = c.id AND NOT l.removed),
    'collection', business.collection_json(c))::text
FROM business.collection c WHERE c.account_id = $1 AND c.wallet_id = ANY ($2) AND c.id::text = $3
LIMIT 1
