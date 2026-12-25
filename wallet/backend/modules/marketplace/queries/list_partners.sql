-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, jsonb_strip_nulls(jsonb_build_object('partnerId', p.id, 'partyId', p.party_id,
    'state', 'MARKET_PARTNER_STATE_' || upper(p.state),
    'nextReview', to_char(p.next_review AT TIME ZONE 'UTC',
        'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))::text
FROM market.partner AS p
WHERE ($1::text IS NULL OR p.state = $1)
    AND ($2::text IS NULL OR p.next_review < ($2::text)::timestamptz)
    AND ($3::text IS NULL OR p.id > $3)
ORDER BY p.id LIMIT $4
