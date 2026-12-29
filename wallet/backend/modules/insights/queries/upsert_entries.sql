-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH input AS (
    SELECT u.entry_id::uuid AS entry_id, u.state, u.direction, u.currency, u.amount,
        u.day::date AS day, u.receiver, u.category, u.source, u.kind,
        u.original::uuid AS original, u.account
    FROM unnest($4::text[], $5::smallint[], $6::text[], $7::text[], $8::bigint[],
        $9::text[], $10::text[], $11::text[], $12::text[], $13::text[], $14::text[], $15::text[])
        AS u (entry_id, state, direction, currency, amount, day, receiver, category, source,
            kind, original, account)
), done AS (
    INSERT INTO insight.entry AS e (entry_id, party_id, consent_no, state, direction, currency,
        amount, booked_on, receiver_key, category, source, kind, original_entry, rule_version, account_id)
    SELECT i.entry_id, $1, $2, i.state, i.direction, i.currency, i.amount, i.day, i.receiver,
        coalesce(r.category, i.category),
        CASE WHEN r.category IS NULL THEN i.source ELSE 'customer' END,
        i.kind, i.original, $3, i.account
    FROM input AS i
    LEFT JOIN insight.receiver_rule AS r ON r.party_id = $1 AND r.receiver_key = i.receiver
        AND i.kind <> 'cash' AND (r.category NOT LIKE 'income.%' OR i.direction = 'in')
    ON CONFLICT (entry_id) DO UPDATE SET state = excluded.state,
        amount = CASE WHEN e.state = 1 THEN excluded.amount ELSE e.amount END,
        booked_on = CASE WHEN e.state = 1 THEN excluded.booked_on ELSE e.booked_on END
    WHERE e.party_id = excluded.party_id AND e.direction = excluded.direction
        AND e.currency = excluded.currency AND e.kind = excluded.kind
        AND excluded.state > e.state
    RETURNING e.entry_id::text AS entry_id, e.category, (e.xmax = 0) AS added
)
SELECT d.entry_id, d.category FROM done AS d WHERE d.added
