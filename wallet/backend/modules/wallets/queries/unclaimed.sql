-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT u.id, u.wallet_id, u.party_id, u.currency, u.amount,
    CASE WHEN u.state IN ('releasing', 'sending') THEN 'kept' ELSE u.state END,
    u.movement_in, u.movement_out, u.receiver,
    (extract(epoch FROM u.claimed_at) * 1000)::bigint, u.handed_over_on::text, u.authority_ref,
    u.cause
FROM wallet.unclaimed AS u
WHERE u.state NOT IN ('due', 'withdrawn')
    AND ($1::uuid IS NULL OR u.id = $1)
    AND ($2::text IS NULL OR u.party_id = $2)
    AND ($3::uuid IS NULL OR u.wallet_id = $3)
    AND ($4::text IS NULL OR u.state = $4
        OR $4::text = 'kept' AND u.state IN ('releasing', 'sending'))
    AND ($5::uuid IS NULL OR u.id > $5)
ORDER BY u.id LIMIT $6
