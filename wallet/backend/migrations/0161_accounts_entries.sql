-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Accounts view: how items of a source are taken into the history index.

-- Which entry each item of each link of a source is, with the answers that taking the items one
-- after another would give: a known entry (same source reference, else same movement or network
-- reference) is not made again and its state only moves forward. An item whose currency is not
-- that of the link is left out. One row for each link and item.
CREATE FUNCTION accounts.match_entries(p_kind text, p_ref text, p_items jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
WITH RECURSIVE work AS (
    SELECT l.row_id AS link, l.id AS link_id, l.party_id AS party, i.ordinality AS n,
        i.source_system IS NOT NULL AS taken, i.*
    FROM accounts.link AS l
    CROSS JOIN ROWS FROM (jsonb_to_recordset(p_items) AS (id uuid, source_ref text,
        movement_id text, network_ref text, direction text, amount bigint, currency text,
        fee bigint, tax bigint, state text, type text, counterparty_ref text,
        merchant_category text, biller_kind text, label_key text, booked_at bigint,
        created_at bigint, source_system text, payee text, terms jsonb)) WITH ORDINALITY AS i
    WHERE l.kind = p_kind AND l.ref = p_ref AND l.status <> 'removed' AND i.currency = l.currency
), stored AS (
    SELECT w.*, e.id AS old, e.state AS old_state, e.direction AS old_way,
        e.movement_id AS old_movement, e.network_ref AS old_network,
        e.source_ref = w.source_ref AS by_source
    FROM work AS w LEFT JOIN LATERAL (
        SELECT k.* FROM accounts.entry AS k WHERE k.link = w.link AND k.taken_over = w.taken
            AND (k.source_ref = w.source_ref OR (NOT k.taken_over AND k.direction = w.direction
                AND (k.movement_id = w.movement_id OR k.network_ref = w.network_ref)))
        ORDER BY (k.source_ref = w.source_ref) DESC, k.id LIMIT 1) AS e ON true
), heads AS (
    -- The first item of the call with the same reference. One that is an entry with another
    -- movement or network reference cannot give this one, so it is no head for it.
    SELECT s.*,
        min(s.n) OVER (PARTITION BY s.link, s.source_ref) AS of_source,
        min(s.n) FILTER (WHERE s.old_movement IS NULL OR s.old_movement = s.movement_id)
            OVER (PARTITION BY s.link, s.direction, s.movement_id) AS of_movement,
        min(s.n) FILTER (WHERE s.old_network IS NULL OR s.old_network = s.network_ref)
            OVER (PARTITION BY s.link, s.direction, s.network_ref) AS of_network
    FROM stored AS s
), chain AS (
    -- The earlier item of the call that an item is one with; always an earlier one.
    SELECT h.*, CASE WHEN h.by_source THEN NULL WHEN h.of_source < h.n THEN h.of_source
        WHEN h.old IS NULL THEN least(
            CASE WHEN h.movement_id IS NOT NULL AND h.of_movement < h.n THEN h.of_movement END,
            CASE WHEN h.network_ref IS NOT NULL AND h.of_network < h.n THEN h.of_network END)
        END AS up
    FROM heads AS h
), tree AS (
    SELECT c.link, c.n, c.n AS root FROM chain AS c WHERE c.up IS NULL
    UNION ALL
    SELECT c.link, c.n, t.root FROM tree AS t JOIN chain AS c ON c.link = t.link AND c.up = t.n
), roots AS (
    SELECT c.*, coalesce(c.old, CASE WHEN row_number() OVER (PARTITION BY c.old, c.id
            ORDER BY c.link, c.n) > 1
        OR EXISTS (SELECT FROM accounts.entry AS k WHERE k.id = c.id)
        THEN md5(c.id::text || c.link::text || c.n)::uuid ELSE c.id END) AS entry
    FROM chain AS c WHERE c.up IS NULL
), placed AS (
    -- History taken over never changes: only the item that makes such an entry counts.
    SELECT c.*, r.entry, r.old IS NULL AS fresh, r.n = c.n AS root,
        coalesce(r.old_state, r.state) AS first_state, coalesce(r.old_way, r.direction) AS way,
        r.old_movement AS has_movement, r.old_network AS has_network,
        NOT c.taken OR (r.old IS NULL AND r.n = c.n) AS acts
    FROM tree AS t JOIN chain AS c ON c.link = t.link AND c.n = t.n
    JOIN roots AS r ON r.link = t.link AND r.n = t.root
), left_pending AS (
    SELECT p.*, min(p.n) FILTER (WHERE p.acts AND p.first_state = 'pending'
        AND p.state <> 'pending') OVER (PARTITION BY p.entry) AS exit_n
    FROM placed AS p
), settled AS (
    SELECT x.*, coalesce(max(x.state) FILTER (WHERE x.n = x.exit_n) OVER (PARTITION BY x.entry),
        x.first_state) AS second_state
    FROM left_pending AS x
), turned AS (
    SELECT y.*, min(y.n) FILTER (WHERE y.acts AND y.second_state = 'completed'
        AND y.state IN ('returned', 'reversed', 'refunded') AND y.n > coalesce(y.exit_n, 0))
        OVER (PARTITION BY y.entry) AS back_n,
        -- A reference that another entry already has stays with that one.
        CASE WHEN y.acts AND y.has_movement IS NULL AND NOT EXISTS (SELECT FROM accounts.entry AS k
            WHERE k.link = y.link AND k.movement_id = y.movement_id AND k.direction = y.way)
            THEN y.movement_id END AS wants_movement,
        CASE WHEN y.acts AND y.has_network IS NULL AND NOT EXISTS (SELECT FROM accounts.entry AS k
            WHERE k.link = y.link AND k.network_ref = y.network_ref AND k.direction = y.way)
            THEN y.network_ref END AS wants_network
    FROM settled AS y
), wished AS (
    SELECT z.*,
        min(z.n) FILTER (WHERE z.wants_movement IS NOT NULL) OVER e AS movement_n,
        min(z.n) FILTER (WHERE z.wants_network IS NOT NULL) OVER e AS network_n,
        min(z.n) FILTER (WHERE z.acts) OVER e AS lead_n,
        coalesce(max(z.state) FILTER (WHERE z.n = z.back_n) OVER e, z.second_state) AS last_state,
        (array_agg(z.booked_at) FILTER (WHERE z.acts AND z.booked_at IS NOT NULL) OVER e)[1]
            AS any_booked,
        (array_agg(z.fee) FILTER (WHERE z.acts AND z.fee IS NOT NULL) OVER e)[1] AS any_fee,
        (array_agg(z.tax) FILTER (WHERE z.acts AND z.tax IS NOT NULL) OVER e)[1] AS any_tax,
        (array_agg(z.counterparty_ref) FILTER (WHERE z.acts AND z.counterparty_ref IS NOT NULL)
            OVER e)[1] AS any_party
    FROM turned AS z
    WINDOW e AS (PARTITION BY z.entry ORDER BY z.n
        ROWS BETWEEN UNBOUNDED PRECEDING AND UNBOUNDED FOLLOWING)
), claimed AS (
    SELECT q.*,
        CASE WHEN q.n = q.movement_n AND row_number() OVER (PARTITION BY q.link, q.way,
            q.wants_movement, q.n = q.movement_n ORDER BY q.n) = 1 THEN q.wants_movement END
            AS gets_movement,
        CASE WHEN q.n = q.network_n AND row_number() OVER (PARTITION BY q.link, q.way,
            q.wants_network, q.n = q.network_n ORDER BY q.n) = 1 THEN q.wants_network END
            AS gets_network
    FROM wished AS q
), whole AS (
    SELECT c.*, coalesce(c.acts AND c.n = c.lead_n, false) AS leads,
        max(c.gets_movement) OVER (PARTITION BY c.entry) AS new_movement,
        max(c.gets_network) OVER (PARTITION BY c.entry) AS new_network,
        CASE WHEN c.fresh AND c.root THEN c.first_state WHEN c.n = c.exit_n THEN c.second_state
            WHEN c.n = c.back_n THEN c.last_state END AS told
    FROM claimed AS c
)
SELECT coalesce(jsonb_agg(to_jsonb(w)), '[]') FROM whole AS w;
$$;

-- Takes entries of one source into every link of it, each step in one statement. Answers the
-- entries that are new or have changed their state.
CREATE FUNCTION accounts.see_entries(p_kind text, p_ref text, p_items jsonb)
RETURNS jsonb
LANGUAGE plpgsql SECURITY INVOKER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    seen jsonb;
BEGIN
    PERFORM pg_advisory_xact_lock(7316, hashtext(p_kind || ' ' || p_ref));
    seen := accounts.match_entries(p_kind, p_ref, p_items);
    INSERT INTO accounts.entry (id, link, movement_id, source_ref, network_ref, direction, amount,
        fee, tax, state, type, counterparty_ref, merchant_category, biller_kind, label_key,
        taken_over, source_system, booked_at, created_at, sort_at)
    SELECT x.entry, x.link, x.new_movement, x.source_ref, x.new_network, x.direction, x.amount,
        x.any_fee, x.any_tax, x.last_state, x.type, x.any_party, x.merchant_category,
        x.biller_kind, x.label_key, x.source_system IS NOT NULL, x.source_system,
        timestamptz 'epoch' + x.any_booked * interval '1 millisecond',
        timestamptz 'epoch' + x.created_at * interval '1 millisecond',
        timestamptz 'epoch' + CASE WHEN x.last_state = 'pending' THEN x.created_at
            ELSE coalesce(x.any_booked, x.created_at) END * interval '1 millisecond'
    FROM jsonb_to_recordset(seen) AS x (entry uuid, link uuid, fresh boolean, leads boolean,
        new_movement text, source_ref text, new_network text, direction text, amount bigint,
        any_fee bigint, any_tax bigint, last_state text, type text, any_party text,
        merchant_category text, biller_kind text, label_key text, source_system text,
        any_booked bigint, created_at bigint)
    WHERE x.fresh AND x.leads;
    UPDATE accounts.entry AS e SET state = x.last_state,
        movement_id = coalesce(e.movement_id, x.new_movement),
        network_ref = coalesce(e.network_ref, x.new_network),
        fee = coalesce(e.fee, x.any_fee), tax = coalesce(e.tax, x.any_tax),
        counterparty_ref = coalesce(e.counterparty_ref, x.any_party),
        booked_at = coalesce(e.booked_at,
            timestamptz 'epoch' + x.any_booked * interval '1 millisecond'),
        -- The place in the list changes only when the entry stops being pending.
        sort_at = CASE WHEN e.state = 'pending' AND x.last_state <> 'pending' THEN coalesce(
            e.booked_at, timestamptz 'epoch' + x.any_booked * interval '1 millisecond',
            e.created_at) ELSE e.sort_at END
    FROM jsonb_to_recordset(seen) AS x (entry uuid, fresh boolean, leads boolean, last_state text,
        new_movement text, new_network text, any_fee bigint, any_tax bigint, any_party text,
        any_booked bigint)
    WHERE NOT x.fresh AND x.leads AND e.id = x.entry;
    -- The last name of the call counts; the words of every name are found.
    INSERT INTO accounts.note (entry_id, party_id, payee_name, payee_from)
    SELECT DISTINCT ON (x.entry) x.entry, x.party, decode(x.payee, 'hex'), x.source_ref
    FROM jsonb_to_recordset(seen) AS x (entry uuid, party text, n bigint, acts boolean,
        payee text, source_ref text)
    WHERE x.acts AND x.payee IS NOT NULL ORDER BY x.entry, x.n DESC
    ON CONFLICT (entry_id, party_id) DO UPDATE
        SET payee_name = excluded.payee_name, payee_from = excluded.payee_from;
    INSERT INTO accounts.term (party_id, hash, source, entry_id)
    SELECT x.party, decode(h.value, 'hex'), 'payee', x.entry
    FROM jsonb_to_recordset(seen) AS x (entry uuid, party text, acts boolean, payee text,
        terms jsonb)
    CROSS JOIN jsonb_array_elements_text(coalesce(x.terms -> x.party, '[]')) AS h
    WHERE x.acts AND x.payee IS NOT NULL
    ON CONFLICT DO NOTHING;
    RETURN (SELECT coalesce(jsonb_agg(jsonb_build_object('link', x.link_id, 'entry', x.entry,
            'movement_id', x.movement_id, 'direction', x.direction, 'source_ref', x.source_ref,
            'amount', x.amount, 'currency', x.currency, 'type', x.type, 'state', x.told)
            ORDER BY x.link, x.n), '[]')
        FROM jsonb_to_recordset(seen) AS x (link uuid, n bigint, link_id text, entry uuid,
            movement_id text, direction text, source_ref text, amount bigint, currency text,
            type text, told text)
        WHERE x.told IS NOT NULL);
END;
$$;

GRANT EXECUTE ON FUNCTION accounts.see_entries(text, text, jsonb),
    accounts.match_entries(text, text, jsonb) TO accounts_write;
