-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Money requests and splits (TRF-060 to TRF-068). A request is paid by one payment of the
-- person it was sent to, of its amount, into the wallet it names: all held here.

CREATE TABLE transfer.money_request (
    cause_id uuid NOT NULL,
    id text PRIMARY KEY CHECK (id ~ '^req_[0-9a-z]{26}$'),
    -- Both empty for a request from the network.
    requester_party_id text CHECK (requester_party_id ~ '^pty_[0-9a-z]{26}$'),
    requester_wallet_id text CHECK (requester_wallet_id ~ '^wal_[0-9a-z]{26}$'),
    origin text NOT NULL CHECK (origin IN ('customer', 'link', 'split', 'network')),
    -- Empty for a link: whoever holds its code may pay it.
    payer_party_id text CHECK (payer_party_id ~ '^pty_[0-9a-z]{26}$'),
    payer_ref text CHECK (payer_ref ~ '^xac_[0-9a-z]{26}$'),
    network_request_ref text UNIQUE CHECK (network_request_ref ~ '^[A-Za-z0-9_-]{1,64}$'),
    link_hash bytea CHECK (octet_length(link_hash) = 32),
    amount bigint CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    note_ref text CHECK (note_ref ~ '^nte_[0-9a-z]{26}$'),
    due_date date,
    expires_at timestamptz NOT NULL,
    state text NOT NULL DEFAULT 'open'
        CHECK (state IN ('open', 'paid', 'declined', 'expired', 'cancelled')),
    live_quote_id text,
    live_quote_expires_at timestamptz,
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    split_id uuid,
    reminders_sent integer NOT NULL DEFAULT 0 CHECK (reminders_sent BETWEEN 0 AND 3),
    last_reminder_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    CHECK (requester_party_id <> payer_party_id),
    CHECK ((origin = 'link') = (payer_party_id IS NULL)),
    CHECK ((origin = 'link') = (link_hash IS NOT NULL)),
    CHECK ((origin = 'network') = (network_request_ref IS NOT NULL)),
    CHECK ((origin = 'network') = (requester_party_id IS NULL)),
    CHECK ((origin = 'network') = (requester_wallet_id IS NULL)),
    CHECK (state <> 'paid' OR movement_id IS NOT NULL)
);
SELECT kit.keep('transfer.money_request', 'state');
CREATE INDEX request_sent ON transfer.money_request (requester_party_id, id);
CREATE INDEX request_received ON transfer.money_request (payer_party_id, id);
CREATE INDEX request_day ON transfer.money_request (requester_party_id, created_at);
CREATE INDEX request_live ON transfer.money_request (live_quote_id);
CREATE INDEX request_due ON transfer.money_request (expires_at) WHERE state = 'open';
CREATE INDEX request_split ON transfer.money_request (split_id);

-- Every quote that was made to pay a request.
CREATE TABLE transfer.request_quote (
    cause_id uuid NOT NULL,
    quote_id text PRIMARY KEY REFERENCES transfer.prepared (quote_id),
    request_id text NOT NULL REFERENCES transfer.money_request (id)
);
SELECT kit.keep('transfer.request_quote', 'history');
CREATE INDEX request_quote_of ON transfer.request_quote (request_id);

CREATE FUNCTION transfer.guard_request() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    busy boolean;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' OR NEW.live_quote_id IS NOT NULL OR NEW.movement_id IS NOT NULL
            OR NEW.reminders_sent <> 0 OR NEW.expires_at > transaction_timestamp()
                + interval '30 days'
            OR EXISTS (SELECT 1 FROM transfer.sender_block b
                WHERE b.party_id = NEW.payer_party_id
                AND b.blocked_party_id = NEW.requester_party_id) THEN
            RAISE EXCEPTION 'a request begins open' USING ERRCODE = 'WC003';
        END IF;
        NEW.created_at := transaction_timestamp();
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.requester_party_id, NEW.requester_wallet_id, NEW.origin, NEW.payer_party_id,
        NEW.amount, NEW.currency, NEW.note_ref, NEW.due_date, NEW.expires_at, NEW.split_id,
        NEW.created_at, NEW.link_hash, NEW.network_request_ref, NEW.payer_ref)
        IS DISTINCT FROM (OLD.id, OLD.requester_party_id, OLD.requester_wallet_id,
        OLD.origin, OLD.payer_party_id, OLD.amount, OLD.currency, OLD.note_ref, OLD.due_date,
        OLD.expires_at, OLD.split_id, OLD.created_at,
        OLD.link_hash, OLD.network_request_ref, OLD.payer_ref)
        OR (OLD.state <> 'open' AND NEW IS DISTINCT FROM OLD) THEN
        RAISE EXCEPTION 'this request does not change so' USING ERRCODE = 'WC003';
    END IF;
    busy := OLD.movement_id IS NOT NULL OR (OLD.live_quote_id IS NOT NULL
        AND OLD.live_quote_expires_at > transaction_timestamp());
    IF NEW.state IN ('declined', 'cancelled', 'expired') AND NEW.state <> OLD.state
        AND (busy OR NEW.movement_id IS NOT NULL
            OR (NEW.state = 'expired' AND OLD.expires_at > transaction_timestamp())) THEN
        RAISE EXCEPTION 'a payment is in progress or the time has not passed'
            USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'paid' AND OLD.state <> 'paid' AND NOT EXISTS (
        SELECT 1 FROM transfer.request_quote q
        JOIN transfer.movement_link l ON l.quote_id = q.quote_id
        JOIN transfer.completed c ON c.quote_id = q.quote_id
        WHERE q.request_id = NEW.id AND l.movement_id = NEW.movement_id) THEN
        RAISE EXCEPTION 'no completed payment' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.live_quote_id IS DISTINCT FROM OLD.live_quote_id AND NEW.live_quote_id IS NOT NULL
        AND (busy OR NOT EXISTS (SELECT 1 FROM transfer.request_quote q
            WHERE q.quote_id = NEW.live_quote_id AND q.request_id = NEW.id)) THEN
        RAISE EXCEPTION 'one payment at a time' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.reminders_sent <> OLD.reminders_sent OR NEW.last_reminder_at
        IS DISTINCT FROM OLD.last_reminder_at THEN
        IF NEW.reminders_sent <> OLD.reminders_sent + 1
            OR OLD.last_reminder_at > transaction_timestamp() - interval '1 day' THEN
            RAISE EXCEPTION 'too many reminders' USING ERRCODE = 'WC003';
        END IF;
        NEW.last_reminder_at := transaction_timestamp();
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON transfer.money_request
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_request();

CREATE FUNCTION transfer.may_pay(r transfer.money_request, p_party text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(p_party = r.payer_party_id, r.origin = 'link'
        AND p_party <> r.requester_party_id
        AND NOT EXISTS (SELECT 1 FROM transfer.sender_block b
            WHERE b.party_id = p_party AND b.blocked_party_id = r.requester_party_id))
$$;
GRANT EXECUTE ON FUNCTION transfer.may_pay(transfer.money_request, text)
    TO transfer_read, transfer_write;

CREATE FUNCTION transfer.guard_request_quote() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM transfer.money_request r
        JOIN transfer.prepared p ON p.quote_id = NEW.quote_id
        JOIN transfer.payee y ON y.id = p.payee_id
        WHERE r.id = NEW.request_id AND r.state = 'open'
            AND r.expires_at > transaction_timestamp()
            AND transfer.may_pay(r, p.party_id) AND p.currency = r.currency
            AND (r.amount IS NULL OR p.amount = r.amount)
            AND y.target_wallet_id = r.requester_wallet_id) THEN
        RAISE EXCEPTION 'the quote does not pay this request' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON transfer.request_quote
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_request_quote();

-- Takes a quote as the one payment in preparation (TRF-062). 'busy': another one stands;
-- 'closed': the request is not open; 'other': the quote does not pay it.
CREATE FUNCTION transfer.hold_request(p_id text, p_quote text, p_expires timestamptz)
RETURNS text LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r transfer.money_request;
BEGIN
    SELECT * INTO r FROM transfer.money_request WHERE id = p_id FOR UPDATE;
    IF NOT FOUND OR r.state <> 'open' OR r.expires_at <= transaction_timestamp() THEN
        RETURN 'closed';
    END IF;
    IF r.live_quote_id = p_quote THEN
        RETURN 'held';
    END IF;
    IF r.movement_id IS NOT NULL OR (r.live_quote_id IS NOT NULL
        AND r.live_quote_expires_at > transaction_timestamp()) THEN
        RETURN 'busy';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM transfer.prepared p
        JOIN transfer.payee y ON y.id = p.payee_id
        WHERE p.quote_id = p_quote AND transfer.may_pay(r, p.party_id)
            AND p.currency = r.currency AND (r.amount IS NULL OR p.amount = r.amount)
            AND y.target_wallet_id = r.requester_wallet_id) THEN
        RETURN 'other';
    END IF;
    INSERT INTO transfer.request_quote (quote_id, request_id) VALUES (p_quote, p_id);
    UPDATE transfer.money_request SET live_quote_id = p_quote,
        live_quote_expires_at = p_expires WHERE id = p_id;
    RETURN 'held';
END;
$$;

-- What movement told about a quote of a request: a movement, its completion, or that no
-- money will move (`p_movement` null).
CREATE FUNCTION transfer.request_moved(p_quote text, p_movement text, p_completed boolean)
RETURNS text LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r transfer.money_request;
BEGIN
    SELECT m.* INTO r FROM transfer.money_request m
    JOIN transfer.request_quote q ON q.request_id = m.id
    WHERE q.quote_id = p_quote FOR UPDATE OF m;
    IF NOT FOUND OR r.state <> 'open' THEN
        RETURN NULL;
    END IF;
    IF p_completed THEN
        UPDATE transfer.money_request SET state = 'paid', movement_id = p_movement,
            live_quote_id = p_quote WHERE id = r.id;
        RETURN r.id;
    END IF;
    IF p_movement IS NOT NULL THEN
        UPDATE transfer.money_request SET movement_id = p_movement
        WHERE id = r.id AND live_quote_id = p_quote AND movement_id IS NULL;
    ELSIF NOT EXISTS (SELECT 1 FROM transfer.completed c WHERE c.quote_id = p_quote) THEN
        UPDATE transfer.money_request SET live_quote_id = NULL, live_quote_expires_at = NULL,
            movement_id = NULL WHERE id = r.id AND live_quote_id = p_quote;
    END IF;
    RETURN NULL;
END;
$$;

-- Declines (by the payer) or cancels (by the requester). A request with a payment in
-- progress stays open, as that payment may still arrive.
CREATE FUNCTION transfer.close_request(p_id text, p_party text, p_state text)
RETURNS text LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r transfer.money_request;
BEGIN
    SELECT * INTO r FROM transfer.money_request WHERE id = p_id
        AND p_party = CASE WHEN p_state = 'declined' THEN payer_party_id
            ELSE requester_party_id END
    FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'none';
    END IF;
    IF r.state = p_state THEN
        RETURN 'same';
    END IF;
    IF r.state <> 'open' OR (r.expires_at <= transaction_timestamp() AND r.movement_id IS NULL
        AND r.live_quote_id IS NULL) THEN
        RETURN 'closed';
    END IF;
    IF r.movement_id IS NOT NULL OR (r.live_quote_id IS NOT NULL
        AND r.live_quote_expires_at > transaction_timestamp()) THEN
        RETURN 'busy';
    END IF;
    UPDATE transfer.money_request SET state = p_state WHERE id = p_id;
    RETURN 'done';
END;
$$;

CREATE FUNCTION transfer.remind_request(p_id text, p_party text)
RETURNS text LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r transfer.money_request;
BEGIN
    SELECT * INTO r FROM transfer.money_request
    WHERE id = p_id AND requester_party_id = p_party FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'none';
    END IF;
    IF r.state <> 'open' OR r.expires_at <= transaction_timestamp() THEN
        RETURN 'closed';
    END IF;
    IF r.payer_party_id IS NULL OR r.reminders_sent >= 3
        OR r.last_reminder_at > transaction_timestamp() - interval '1 day'
        OR EXISTS (SELECT 1 FROM transfer.sender_block b
            WHERE b.party_id = r.payer_party_id AND b.blocked_party_id = p_party) THEN
        RETURN 'limit';
    END IF;
    UPDATE transfer.money_request SET reminders_sent = reminders_sent + 1,
        last_reminder_at = transaction_timestamp() WHERE id = p_id;
    RETURN 'done';
END;
$$;

CREATE FUNCTION transfer.expire_requests(p_page integer) RETURNS integer
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH done AS (
        UPDATE transfer.money_request SET state = 'expired'
        WHERE id IN (SELECT id FROM transfer.money_request
            WHERE state = 'open' AND expires_at <= transaction_timestamp()
                AND movement_id IS NULL AND (live_quote_id IS NULL
                    OR live_quote_expires_at <= transaction_timestamp())
            ORDER BY expires_at LIMIT p_page FOR UPDATE SKIP LOCKED)
        RETURNING 1
    )
    SELECT count(*)::integer FROM done
$$;

-- One request of a person. 'limit': too many in a day (TRF-064); 'blocked': the payer
-- blocks the requester.
CREATE FUNCTION transfer.add_request(p jsonb, p_day bigint, p_receiver bigint)
RETURNS text LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    n transfer.money_request := jsonb_populate_record(NULL::transfer.money_request, p);
    all_today bigint;
    to_payer bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(7523, hashtext(n.requester_party_id));
    IF EXISTS (SELECT 1 FROM transfer.money_request WHERE id = n.id) THEN
        RETURN CASE WHEN EXISTS (SELECT 1 FROM transfer.money_request WHERE id = n.id
            AND requester_party_id = n.requester_party_id) THEN 'known' ELSE 'blocked' END;
    END IF;
    IF EXISTS (SELECT 1 FROM transfer.sender_block b WHERE b.party_id = n.payer_party_id
        AND b.blocked_party_id = n.requester_party_id) THEN
        RETURN 'blocked';
    END IF;
    SELECT count(*), count(*) FILTER (WHERE payer_party_id = n.payer_party_id)
    INTO all_today, to_payer FROM transfer.money_request
    WHERE requester_party_id = n.requester_party_id
        AND created_at > transaction_timestamp() - interval '1 day';
    IF all_today >= p_day OR to_payer >= p_receiver THEN
        RETURN 'limit';
    END IF;
    INSERT INTO transfer.money_request (id, requester_party_id, requester_wallet_id, origin,
        payer_party_id, amount, currency, note_ref, due_date, expires_at, split_id, link_hash)
    VALUES (n.id, n.requester_party_id, n.requester_wallet_id, n.origin, n.payer_party_id,
        n.amount, n.currency, n.note_ref, n.due_date,
        transaction_timestamp() + make_interval(secs => (p ->> 'lifetime')::integer), n.split_id,
        n.link_hash);
    RETURN 'stored';
END;
$$;

-- One request for each reference of the network (TRF-066), and no more for a payer in a day
-- than a customer may send.
CREATE FUNCTION transfer.add_network_request(p jsonb, p_day bigint) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    n transfer.money_request := jsonb_populate_record(NULL::transfer.money_request, p);
BEGIN
    PERFORM pg_advisory_xact_lock(7527, hashtext(n.payer_party_id));
    IF EXISTS (SELECT 1 FROM transfer.money_request
            WHERE network_request_ref = n.network_request_ref) THEN
        RETURN 'known';
    END IF;
    IF (SELECT count(*) FROM transfer.money_request WHERE payer_party_id = n.payer_party_id
            AND origin = 'network'
            AND created_at > transaction_timestamp() - interval '1 day') >= p_day THEN
        RETURN 'limit';
    END IF;
    INSERT INTO transfer.money_request (id, origin, payer_party_id, payer_ref,
        network_request_ref, amount, currency, note_ref, expires_at)
    VALUES (n.id, 'network', n.payer_party_id, n.payer_ref, n.network_request_ref, n.amount,
        n.currency, n.note_ref,
        transaction_timestamp() + make_interval(secs => (p ->> 'lifetime')::integer))
    ON CONFLICT DO NOTHING;
    RETURN 'stored';
END;
$$;

CREATE TABLE transfer.split (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    owner_party_id text NOT NULL CHECK (owner_party_id ~ '^pty_[0-9a-z]{26}$'),
    source_movement_id text UNIQUE CHECK (source_movement_id ~ '^mov_[0-9a-z]{26}$'),
    total bigint NOT NULL CHECK (total > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    mode text NOT NULL CHECK (mode IN ('equal', 'individual')),
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'closed'))
);
SELECT kit.keep('transfer.split', 'state');

CREATE TABLE transfer.split_share (
    cause_id uuid NOT NULL,
    split_id uuid NOT NULL REFERENCES transfer.split (id),
    position integer NOT NULL CHECK (position BETWEEN 1 AND 30),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    amount bigint NOT NULL CHECK (amount > 0),
    request_id text UNIQUE REFERENCES transfer.money_request (id),
    PRIMARY KEY (split_id, position),
    UNIQUE (split_id, party_id)
);
SELECT kit.keep('transfer.split_share', 'history');

CREATE FUNCTION transfer.guard_split() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.id, NEW.owner_party_id, NEW.source_movement_id, NEW.total, NEW.currency, NEW.mode)
        IS DISTINCT FROM (OLD.id, OLD.owner_party_id, OLD.source_movement_id, OLD.total,
        OLD.currency, OLD.mode) OR OLD.state = 'closed' AND NEW.state <> 'closed' THEN
        RAISE EXCEPTION 'a split does not change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON transfer.split
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_split();

-- At the end of the transaction the shares add up to the total, 2 to 30 of them, and each
-- share of another person is a request of the owner for that amount (TRF-067).
CREATE FUNCTION transfer.guard_shares() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    the uuid := coalesce(to_jsonb(NEW) ->> 'split_id', to_jsonb(NEW) ->> 'id')::uuid;
    s transfer.split;
BEGIN
    SELECT * INTO s FROM transfer.split WHERE id = the;
    IF (SELECT count(*) NOT BETWEEN 2 AND 30 OR sum(amount) <> s.total
            FROM transfer.split_share WHERE split_id = the)
        OR NOT EXISTS (SELECT 1 FROM transfer.split_share WHERE split_id = the)
        OR EXISTS (SELECT 1 FROM transfer.split_share h
            LEFT JOIN transfer.money_request r ON r.id = h.request_id
            WHERE h.split_id = the AND h.party_id <> s.owner_party_id
                AND (r.id IS NULL OR r.amount IS DISTINCT FROM h.amount
                    OR r.payer_party_id <> h.party_id OR r.currency <> s.currency
                    OR r.requester_party_id <> s.owner_party_id)) THEN
        RAISE EXCEPTION 'the shares do not add up' USING ERRCODE = 'WC003';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER sums AFTER INSERT ON transfer.split
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION transfer.guard_shares();
CREATE CONSTRAINT TRIGGER sums AFTER INSERT ON transfer.split_share
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION transfer.guard_shares();

-- A split with its requests, all or none. 'source': no completed payment of the owner that
-- covers it; 'unknown': a share for somebody the owner has no payee for, or who blocks them.
CREATE FUNCTION transfer.add_split(p jsonb, p_day bigint, p_receiver bigint)
RETURNS text LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    n transfer.split := jsonb_populate_record(NULL::transfer.split, p);
    share jsonb;
    stored text;
    others bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(7523, hashtext(n.owner_party_id));
    IF EXISTS (SELECT 1 FROM transfer.split WHERE id = n.id) THEN
        RETURN 'known';
    END IF;
    IF n.source_movement_id IS NOT NULL AND (
        EXISTS (SELECT 1 FROM transfer.split WHERE source_movement_id = n.source_movement_id)
        OR NOT EXISTS (SELECT 1 FROM transfer.movement_link l
            JOIN transfer.completed c ON c.quote_id = l.quote_id
            JOIN transfer.prepared d ON d.quote_id = l.quote_id
            WHERE l.movement_id = n.source_movement_id AND d.party_id = n.owner_party_id
                AND d.currency = n.currency AND d.amount >= n.total)) THEN
        RETURN 'source';
    END IF;
    IF EXISTS (SELECT 1 FROM jsonb_array_elements(p -> 'shares') AS h
        WHERE h ->> 'party_id' <> n.owner_party_id AND (
            NOT EXISTS (SELECT 1 FROM transfer.payee y WHERE y.owner_party_id = n.owner_party_id
                AND y.target_party_id = h ->> 'party_id' AND y.state IN ('new', 'confirmed'))
            OR EXISTS (SELECT 1 FROM transfer.sender_block b
                WHERE b.party_id = h ->> 'party_id'
                AND b.blocked_party_id = n.owner_party_id))) THEN
        RETURN 'unknown';
    END IF;
    SELECT count(*) INTO others FROM jsonb_array_elements(p -> 'shares') AS h
    WHERE h ->> 'party_id' <> n.owner_party_id;
    IF others + (SELECT count(*) FROM transfer.money_request
            WHERE requester_party_id = n.owner_party_id
            AND created_at > transaction_timestamp() - interval '1 day') > p_day
        OR EXISTS (SELECT 1 FROM jsonb_array_elements(p -> 'shares') AS h
            WHERE (SELECT count(*) FROM transfer.money_request m
                WHERE m.requester_party_id = n.owner_party_id
                AND m.payer_party_id = h ->> 'party_id'
                AND m.created_at > transaction_timestamp() - interval '1 day') >= p_receiver) THEN
        RETURN 'limit';
    END IF;
    INSERT INTO transfer.split (id, owner_party_id, source_movement_id, total, currency, mode)
    VALUES (n.id, n.owner_party_id, n.source_movement_id, n.total, n.currency, n.mode);
    FOR share IN SELECT * FROM jsonb_array_elements(p -> 'shares') LOOP
        IF share ->> 'party_id' <> n.owner_party_id THEN
            stored := transfer.add_request(share -> 'request', p_day, p_receiver);
            IF stored <> 'stored' THEN
                RAISE EXCEPTION 'a share was not stored' USING ERRCODE = 'WC003';
            END IF;
        END IF;
        INSERT INTO transfer.split_share (split_id, position, party_id, amount, request_id)
        VALUES (n.id, (share ->> 'position')::integer, share ->> 'party_id',
            (share ->> 'amount')::bigint, share -> 'request' ->> 'id');
    END LOOP;
    RETURN 'stored';
END;
$$;

-- Closes a split of its owner and cancels its open requests, except one that is being paid.
CREATE FUNCTION transfer.close_split(p_id uuid, p_owner text) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM transfer.split WHERE id = p_id AND owner_party_id = p_owner FOR UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    UPDATE transfer.split SET state = 'closed' WHERE id = p_id;
    UPDATE transfer.money_request SET state = 'cancelled'
    WHERE split_id = p_id AND state = 'open' AND movement_id IS NULL
        AND (live_quote_id IS NULL OR live_quote_expires_at <= transaction_timestamp());
    RETURN true;
END;
$$;

-- A request as one side sees it.
CREATE FUNCTION transfer.request_view(r transfer.money_request, p_party text) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('id', r.id, 'requester', r.requester_party_id,
        'payer', r.payer_party_id, 'wallet', r.requester_wallet_id, 'amount', r.amount,
        'currency', r.currency, 'note', r.note_ref, 'due_date', r.due_date,
        'movement', r.movement_id, 'quote', r.live_quote_id,
        'expired_quote', r.live_quote_expires_at <= transaction_timestamp(),
        'expires_at', to_char(r.expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
        'state', CASE WHEN r.state = 'open' AND r.expires_at <= transaction_timestamp()
            AND r.movement_id IS NULL AND (r.live_quote_id IS NULL
                OR r.live_quote_expires_at <= transaction_timestamp())
            THEN 'expired' ELSE r.state END,
        'unknown', r.requester_party_id IS DISTINCT FROM p_party AND NOT EXISTS (
            SELECT 1 FROM transfer.payee y WHERE y.payment_count > 0
                AND ((y.owner_party_id = r.payer_party_id
                        AND y.target_party_id = r.requester_party_id)
                    OR (y.owner_party_id = r.requester_party_id
                        AND y.target_party_id = r.payer_party_id))))
$$;

REVOKE EXECUTE ON FUNCTION transfer.hold_request(text, text, timestamptz),
    transfer.request_moved(text, text, boolean), transfer.close_request(text, text, text),
    transfer.remind_request(text, text), transfer.expire_requests(integer),
    transfer.add_request(jsonb, bigint, bigint), transfer.add_split(jsonb, bigint, bigint),
    transfer.close_split(uuid, text), transfer.add_network_request(jsonb, bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION transfer.hold_request(text, text, timestamptz),
    transfer.request_moved(text, text, boolean), transfer.close_request(text, text, text),
    transfer.remind_request(text, text), transfer.expire_requests(integer),
    transfer.add_request(jsonb, bigint, bigint), transfer.add_split(jsonb, bigint, bigint),
    transfer.close_split(uuid, text), transfer.add_network_request(jsonb, bigint) TO transfer_write;
GRANT EXECUTE ON FUNCTION transfer.request_view(transfer.money_request, text)
    TO transfer_read, transfer_write;
