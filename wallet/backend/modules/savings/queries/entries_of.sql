-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('movementId', e.movement_id, 'partyId', e.party_id,
    'amount', jsonb_build_object('currencyCode', g.currency, 'minorUnits', e.amount::text),
    'incoming', e.incoming, 'disputed', e.disputed, 'bookedAt',
    to_char(e.booked_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'))::text
FROM savings.group_entry AS e JOIN savings."group" AS g ON g.id = e.group_id
WHERE e.group_id = $1 AND ($2::uuid IS NULL OR e.movement_id > $2)
ORDER BY e.movement_id LIMIT $3
