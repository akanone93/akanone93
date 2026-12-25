-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id::text, a.party_id, r.target, d.address_ref, d.key_ref, d.format, r.wallet_id,
    r.day::text, NOT r.told AND coalesce(r.failing_since
        <= transaction_timestamp() - $1::bigint * interval '1 second', false)
FROM business.delivery_run r
JOIN business.delivery d ON d.account_id = r.account_id AND d.target = r.target
JOIN business.account a ON a.id = r.account_id AND a.state = 'active'
WHERE r.done_at IS NULL
ORDER BY r.account_id, r.target, r.wallet_id, r.day LIMIT 500
