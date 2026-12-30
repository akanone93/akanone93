-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT jsonb_build_object('movement', c.movement_id, 'quote', c.quote_id,
    'amount', c.amount, 'currency', c.currency, 'expires_at',
    to_char(c.expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'))::text
FROM transfer.claim c
WHERE c.receiver_hash = ANY (
        SELECT decode(h, 'hex') FROM jsonb_array_elements_text($1::text::jsonb) AS h)
    AND c.state = 'waiting' AND c.expires_at > now()
    AND c.sender_party_id <> $2 AND c.currency = $3
    AND NOT EXISTS (SELECT 1 FROM transfer.sender_block b
        WHERE b.party_id = $2 AND b.blocked_party_id = c.sender_party_id)
ORDER BY c.expires_at
LIMIT 20
