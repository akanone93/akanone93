-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Estates (WAL-071, WAL-072; wallets.md §2.8, §3.4). The money of the own wallets of a person
-- who has died is shared out: first it goes to `2600`, then each share leaves `2600` alone.
-- One estate holds one currency, that of its receivers.

CREATE TABLE wallet.estate (
    id uuid PRIMARY KEY,
    party_id text NOT NULL REFERENCES wallet.gone (party_id),
    currency text NOT NULL,
    total bigint NOT NULL CHECK (total > 0),
    state text NOT NULL CHECK (state IN ('released', 'paid')),
    movement_id uuid,
    journal_id uuid UNIQUE,
    cause_id uuid NOT NULL,
    CONSTRAINT estate_booked CHECK ((movement_id IS NULL) = (journal_id IS NULL)
        AND (state <> 'paid' OR journal_id IS NOT NULL))
);
CREATE UNIQUE INDEX estate_open ON wallet.estate (party_id, currency) WHERE state = 'released';
SELECT kit.keep('wallet.estate', 'state');

-- Every signed release, the first and each one after a failed share.
CREATE TABLE wallet.estate_release (
    estate_id uuid NOT NULL REFERENCES wallet.estate (id),
    number integer NOT NULL,
    documents text[] NOT NULL CHECK (cardinality(documents) > 0),
    prepared_by text NOT NULL CHECK (prepared_by ~ '^stf_'),
    approved_by text NOT NULL CHECK (approved_by ~ '^stf_'),
    change_id uuid NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (estate_id, number),
    CONSTRAINT estate_two_staff CHECK (prepared_by <> approved_by)
);
SELECT kit.keep('wallet.estate_release', 'history');

CREATE TABLE wallet.estate_source (
    estate_id uuid NOT NULL REFERENCES wallet.estate (id),
    wallet_id uuid NOT NULL REFERENCES wallet.wallet (id),
    amount bigint NOT NULL CHECK (amount > 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (estate_id, wallet_id)
);
SELECT kit.keep('wallet.estate_source', 'history');

CREATE TABLE wallet.estate_share (
    estate_id uuid NOT NULL REFERENCES wallet.estate (id),
    place integer NOT NULL CHECK (place > 0),
    receiver uuid NOT NULL REFERENCES wallet.wallet (id),
    ppm integer NOT NULL CHECK (ppm BETWEEN 1 AND 1000000),
    amount bigint NOT NULL CHECK (amount > 0),
    state text NOT NULL CHECK (state IN ('waiting', 'paid', 'failed')),
    attempt integer NOT NULL DEFAULT 1,
    movement_id uuid,
    journal_id uuid UNIQUE,
    cause_id uuid NOT NULL,
    PRIMARY KEY (estate_id, place),
    UNIQUE (estate_id, receiver),
    CONSTRAINT share_paid_has_journal CHECK ((state = 'paid') = (journal_id IS NOT NULL))
);
SELECT kit.keep('wallet.estate_share', 'state');

-- A paid share and a paid estate are final; amounts never change; another receiver only for a
-- share that has failed.
CREATE FUNCTION wallet.guard_estate() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_TABLE_NAME = 'estate' THEN
        IF OLD.state = 'paid' OR (NEW.id, NEW.party_id, NEW.currency, NEW.total)
                IS DISTINCT FROM (OLD.id, OLD.party_id, OLD.currency, OLD.total) THEN
            RAISE EXCEPTION 'an estate stays' USING ERRCODE = 'check_violation';
        END IF;
    ELSIF OLD.state = 'paid' OR (NEW.estate_id, NEW.place, NEW.ppm, NEW.amount)
            IS DISTINCT FROM (OLD.estate_id, OLD.place, OLD.ppm, OLD.amount)
        OR NEW.receiver <> OLD.receiver AND OLD.state <> 'failed' THEN
        RAISE EXCEPTION 'a share stays' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER estate_guard BEFORE UPDATE ON wallet.estate
    FOR EACH ROW EXECUTE FUNCTION wallet.guard_estate();
CREATE TRIGGER share_guard BEFORE UPDATE ON wallet.estate_share
    FOR EACH ROW EXECUTE FUNCTION wallet.guard_estate();
ALTER TABLE wallet.estate ENABLE ALWAYS TRIGGER estate_guard;
ALTER TABLE wallet.estate_share ENABLE ALWAYS TRIGGER share_guard;

-- At the end of a transaction the shares are the whole, to the last unit (WAL-071).
CREATE FUNCTION wallet.whole_estate() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM wallet.estate AS e
        CROSS JOIN LATERAL (SELECT sum(s.ppm) AS ppm, sum(s.amount) AS amount
            FROM wallet.estate_share AS s WHERE s.estate_id = e.id) AS shares
        CROSS JOIN LATERAL (SELECT sum(x.amount) AS amount FROM wallet.estate_source AS x
            WHERE x.estate_id = e.id) AS sources
        WHERE e.id = NEW.id AND shares.ppm = 1000000 AND shares.amount = e.total
            AND sources.amount = e.total
            AND EXISTS (SELECT FROM wallet.estate_release AS r WHERE r.estate_id = e.id))
    THEN
        RAISE EXCEPTION 'the shares are not the whole' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER estate_whole AFTER INSERT ON wallet.estate
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION wallet.whole_estate();
ALTER TABLE wallet.estate ENABLE ALWAYS TRIGGER estate_whole;

-- Releases an estate with two signatures, or releases its failed shares again with new ones.
-- Outcomes: done, not_dead, shares, receiver, blocked, nothing, unchanged.
CREATE FUNCTION wallet.release_estate(p_estate uuid, p_party text, p_receivers uuid[],
    p_ppm bigint[], p_documents text[], p_first text, p_second text, p_change uuid,
    p_most integer, OUT word text, OUT estate uuid, OUT currency text, OUT total bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    wanted integer := coalesce(cardinality(p_receivers), 0);
    money text;
    own uuid[];
    open_one wallet.estate;
    found integer;
BEGIN
    PERFORM pg_advisory_xact_lock(7360, hashtext(p_party));
    IF NOT EXISTS (SELECT FROM wallet.gone AS g WHERE g.party_id = p_party) THEN
        word := 'not_dead';
        RETURN;
    END IF;
    IF wanted NOT BETWEEN 1 AND p_most OR coalesce(cardinality(p_ppm), 0) <> wanted
        OR coalesce(cardinality(p_documents), 0) = 0 OR p_second IS NULL OR p_first = p_second
        OR (SELECT count(DISTINCT u) FROM unnest(p_receivers) AS u) <> wanted
        OR (SELECT count(*) FROM unnest(p_ppm) AS u(ppm) WHERE u.ppm > 0) <> wanted
        OR (SELECT sum(u.ppm) FROM unnest(p_ppm) AS u(ppm)) <> 1000000
    THEN
        word := 'shares';
        RETURN;
    END IF;
    SELECT w.currency INTO money FROM wallet.wallet AS w WHERE w.id = p_receivers[1];
    own := ARRAY(SELECT w.id FROM wallet.wallet AS w WHERE w.owner_ref = p_party
        AND w.purpose <> 'joint' AND w.currency = money AND w.state = 'active');
    PERFORM FROM wallet.wallet AS w WHERE w.id = ANY (own || p_receivers)
        ORDER BY w.id FOR UPDATE;
    SELECT count(*) INTO found FROM wallet.wallet AS w WHERE w.id = ANY (p_receivers)
        AND w.owner_ref <> p_party AND wallet.may_receive(w.id, w.owner_ref, money);
    IF found <> wanted THEN
        word := 'receiver';
        RETURN;
    END IF;
    currency := money;
    SELECT x.* INTO open_one FROM wallet.estate AS x
        WHERE x.party_id = p_party AND x.currency = money AND x.state = 'released' FOR UPDATE;
    IF open_one.id IS NOT NULL THEN
        estate := open_one.id;
        total := open_one.total;
        SELECT count(*) INTO found FROM wallet.estate_share AS s
            JOIN unnest(p_receivers, p_ppm) WITH ORDINALITY AS n(receiver, ppm, place)
                ON n.place = s.place AND n.ppm = s.ppm
                    AND (n.receiver = s.receiver OR s.state = 'failed')
            WHERE s.estate_id = open_one.id;
        IF found <> wanted OR wanted <> (SELECT count(*) FROM wallet.estate_share AS s
            WHERE s.estate_id = open_one.id)
        THEN
            word := 'shares';
            RETURN;
        END IF;
        IF NOT EXISTS (SELECT FROM wallet.estate_share AS s
            WHERE s.estate_id = open_one.id AND s.state = 'failed')
        THEN
            word := 'unchanged';
            RETURN;
        END IF;
        UPDATE wallet.estate_share AS s SET receiver = n.receiver, state = 'waiting',
            attempt = s.attempt + 1, movement_id = NULL
            FROM unnest(p_receivers) WITH ORDINALITY AS n(receiver, place)
            WHERE s.estate_id = open_one.id AND s.place = n.place AND s.state = 'failed';
    ELSE
        -- A block of staff, risk, an order or anybody else stays in force.
        IF EXISTS (SELECT FROM wallet.restriction AS r WHERE r.wallet_id = ANY (own)
                AND r.state = 'active' AND r.side IN ('outgoing', 'both', 'amount')
                AND NOT (r.source = 'party' AND r.reason_code = 'deceased')
                AND (r.ends_at IS NULL OR r.ends_at > clock_timestamp()))
            OR EXISTS (SELECT FROM wallet.wallet AS w
                CROSS JOIN LATERAL ledger.balance_now(w.account_id) AS n
                WHERE w.id = ANY (own) AND n.held <> 0)
        THEN
            word := 'blocked';
            RETURN;
        END IF;
        SELECT coalesce(sum(n.booked), 0) INTO total FROM wallet.wallet AS w
            CROSS JOIN LATERAL ledger.balance_now(w.account_id) AS n
            WHERE w.id = ANY (own) AND n.booked > 0;
        IF total = 0 THEN
            word := 'nothing';
            RETURN;
        END IF;
        IF EXISTS (SELECT FROM unnest(p_ppm) AS u(ppm)
            WHERE div(total::numeric * u.ppm, 1000000) = 0)
        THEN
            word := 'shares';
            RETURN;
        END IF;
        estate := p_estate;
        INSERT INTO wallet.estate (id, party_id, currency, total, state)
            VALUES (p_estate, p_party, money, total, 'released');
        INSERT INTO wallet.estate_source (estate_id, wallet_id, amount)
            SELECT p_estate, w.id, n.booked FROM wallet.wallet AS w
                CROSS JOIN LATERAL ledger.balance_now(w.account_id) AS n
                WHERE w.id = ANY (own) AND n.booked > 0;
        -- What is left after rounding down goes unit by unit to the largest remainders.
        INSERT INTO wallet.estate_share (estate_id, place, receiver, ppm, amount, state)
            SELECT p_estate, s.place, s.receiver, s.ppm,
                s.base + CASE WHEN row_number() OVER (ORDER BY s.rest DESC, s.place)
                    <= total - sum(s.base) OVER () THEN 1 ELSE 0 END, 'waiting'
            FROM (SELECT n.place, n.receiver, n.ppm::integer AS ppm,
                    div(total::numeric * n.ppm, 1000000) AS base,
                    mod(total::numeric * n.ppm, 1000000) AS rest
                FROM unnest(p_receivers, p_ppm) WITH ORDINALITY AS n(receiver, ppm, place)) AS s;
        UPDATE wallet.unclaimed SET state = 'withdrawn'
            WHERE wallet_id = ANY (own) AND state = 'due';
    END IF;
    INSERT INTO wallet.estate_release (estate_id, number, documents, prepared_by, approved_by,
            change_id)
        SELECT estate, coalesce(max(r.number), 0) + 1, p_documents, p_first, p_second, p_change
        FROM wallet.estate_release AS r WHERE r.estate_id = estate;
    word := 'done';
END;
$$;

-- What must be booked for a part of an estate: place 0 gathers the money in `2600`, every other
-- place pays one share. Outcomes: book, booked, wait, nothing.
CREATE FUNCTION wallet.prepare_estate(p_estate uuid, p_place integer, OUT word text,
    OUT currency text, OUT amount bigint, OUT key text, OUT movement uuid,
    OUT wallets uuid[], OUT accounts uuid[], OUT amounts bigint[])
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    e wallet.estate;
    s wallet.estate_share;
BEGIN
    PERFORM FROM wallet.wallet AS w WHERE w.id IN (
            SELECT x.wallet_id FROM wallet.estate_source AS x
                WHERE x.estate_id = p_estate AND p_place = 0
            UNION SELECT y.receiver FROM wallet.estate_share AS y
                WHERE y.estate_id = p_estate AND y.place = p_place)
        ORDER BY w.id FOR UPDATE;
    SELECT x.* INTO e FROM wallet.estate AS x WHERE x.id = p_estate FOR UPDATE;
    IF e.id IS NULL THEN
        word := 'nothing';
        RETURN;
    END IF;
    currency := e.currency;
    IF p_place = 0 THEN
        IF e.journal_id IS NOT NULL THEN
            word := 'booked';
            movement := e.movement_id;
            RETURN;
        END IF;
        amount := e.total;
        SELECT array_agg(x.wallet_id ORDER BY x.wallet_id), array_agg(w.account_id
                ORDER BY x.wallet_id), array_agg(x.amount ORDER BY x.wallet_id)
            INTO wallets, accounts, amounts FROM wallet.estate_source AS x
            JOIN wallet.wallet AS w ON w.id = x.wallet_id WHERE x.estate_id = p_estate;
        IF EXISTS (SELECT FROM wallet.restriction AS r WHERE r.wallet_id = ANY (wallets)
            AND r.state = 'active' AND r.side IN ('outgoing', 'both', 'amount')
            AND NOT (r.source = 'party' AND r.reason_code = 'deceased')
            AND (r.ends_at IS NULL OR r.ends_at > clock_timestamp()))
        THEN
            word := 'wait';
            RETURN;
        END IF;
    ELSE
        SELECT x.* INTO s FROM wallet.estate_share AS x
            WHERE x.estate_id = p_estate AND x.place = p_place;
        IF s.state = 'paid' THEN
            word := 'booked';
            movement := s.movement_id;
            RETURN;
        END IF;
        IF s.state IS DISTINCT FROM 'waiting' OR e.journal_id IS NULL THEN
            word := 'nothing';
            RETURN;
        END IF;
        IF NOT EXISTS (SELECT FROM wallet.wallet AS w WHERE w.id = s.receiver
            AND wallet.may_receive(w.id, w.owner_ref, e.currency))
        THEN
            word := 'wait';
            RETURN;
        END IF;
        amount := s.amount;
        wallets := ARRAY[s.receiver];
        SELECT ARRAY[w.account_id], ARRAY[s.amount] INTO accounts, amounts
            FROM wallet.wallet AS w WHERE w.id = s.receiver;
    END IF;
    key := 'e' || translate(replace(p_estate::text, '-', ''), '0123456789', 'ghijklmnop') || '.'
        || p_place || '.' || coalesce(s.attempt, 1);
    word := 'book';
END;
$$;

-- Moves a part on after the ledger has booked: only for a journal of this movement with
-- exactly the lines of the part.
CREATE FUNCTION wallet.booked_estate(p_estate uuid, p_place integer, p_journal uuid,
    p_movement uuid)
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    e wallet.estate;
    parts integer;
    fit integer;
BEGIN
    SELECT x.* INTO e FROM wallet.estate AS x WHERE x.id = p_estate FOR UPDATE;
    IF p_place = 0 THEN
        SELECT count(*) INTO parts FROM wallet.estate_source AS x WHERE x.estate_id = p_estate;
        SELECT count(*) INTO fit FROM ledger.line AS l
            JOIN ledger.account AS a ON a.id = l.account_id
            WHERE l.journal_id = p_journal AND l.currency = e.currency AND (
                l.side = 'debit' AND EXISTS (SELECT FROM wallet.estate_source AS x
                    JOIN wallet.wallet AS w ON w.id = x.wallet_id
                    WHERE x.estate_id = p_estate AND w.account_id = a.id AND x.amount = l.amount)
                OR l.side = 'credit' AND a.code = '2600' AND a.owner_ref IS NULL
                    AND l.amount = e.total);
    ELSE
        parts := 1;
        SELECT count(*) INTO fit FROM wallet.estate_share AS s
            JOIN wallet.wallet AS w ON w.id = s.receiver
            JOIN ledger.line AS l ON l.journal_id = p_journal AND l.amount = s.amount
                AND l.currency = e.currency
            JOIN ledger.account AS a ON a.id = l.account_id
            WHERE s.estate_id = p_estate AND s.place = p_place AND s.state = 'waiting'
                AND (l.side = 'debit' AND a.code = '2600' AND a.owner_ref IS NULL
                    OR l.side = 'credit' AND a.id = w.account_id);
    END IF;
    IF fit <> parts + 1 OR NOT EXISTS (SELECT FROM ledger.journal AS j WHERE j.id = p_journal
        AND j.movement_id = p_movement AND j.kind = 'dormancy_transfer'
        AND j.line_count = parts + 1 AND j.reverses IS NULL)
    THEN
        RAISE EXCEPTION 'the journal does not fit' USING ERRCODE = 'check_violation';
    END IF;
    IF p_place = 0 THEN
        UPDATE wallet.estate SET movement_id = p_movement, journal_id = p_journal
            WHERE id = p_estate;
    ELSE
        UPDATE wallet.estate_share SET state = 'paid', movement_id = p_movement,
            journal_id = p_journal WHERE estate_id = p_estate AND place = p_place;
        UPDATE wallet.estate SET state = 'paid' WHERE id = p_estate AND NOT EXISTS (
            SELECT FROM wallet.estate_share AS s
                WHERE s.estate_id = p_estate AND s.state <> 'paid');
    END IF;
END;
$$;

-- The payment of a share was refused or has failed and nothing was booked: its money stays in
-- `2600` until another release. Outcomes: done, nothing.
CREATE FUNCTION wallet.failed_estate(p_estate uuid, p_place integer) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM wallet.estate AS x WHERE x.id = p_estate FOR UPDATE;
    UPDATE wallet.estate_share SET state = 'failed'
        WHERE estate_id = p_estate AND place = p_place AND state = 'waiting';
    RETURN CASE WHEN FOUND THEN 'done' ELSE 'nothing' END;
END;
$$;

-- What stands in `2600` less what items and estates say stands there.
CREATE OR REPLACE FUNCTION wallet.unclaimed_gap(p_currency text) RETURNS bigint
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT (coalesce((SELECT sum(n.booked) FROM ledger.account AS a
            CROSS JOIN LATERAL ledger.balance_now(a.id) AS n
            WHERE a.code = '2600' AND a.currency = p_currency AND a.owner_ref IS NULL), 0)
        - coalesce((SELECT sum(u.amount) FROM wallet.unclaimed AS u
            WHERE u.currency = p_currency AND u.state IN ('kept', 'claimed', 'releasing')), 0)
        - coalesce((SELECT sum(e.total - coalesce((SELECT sum(s.amount)
                    FROM wallet.estate_share AS s
                    WHERE s.estate_id = e.id AND s.state = 'paid'), 0))
            FROM wallet.estate AS e WHERE e.currency = p_currency AND e.state = 'released'
                AND e.journal_id IS NOT NULL), 0))::bigint;
$$;
CREATE INDEX estate_of_currency ON wallet.estate (currency) WHERE state = 'released';

REVOKE INSERT, UPDATE, DELETE ON wallet.estate, wallet.estate_release, wallet.estate_source,
    wallet.estate_share FROM wallet_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA wallet FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    wallet.release_estate(uuid, text, uuid[], bigint[], text[], text, text, uuid, integer),
    wallet.prepare_estate(uuid, integer), wallet.booked_estate(uuid, integer, uuid, uuid),
    wallet.failed_estate(uuid, integer), wallet.unclaimed_gap(text)
    TO wallet_write;
