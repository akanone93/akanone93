-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Statements and letters (ACC-050 to ACC-057) and mini statements (ACC-066). A paper goes only
-- the ways of its states (§3.2), has a file only when it is ready, and one fee at most. No
-- password is stored: `protection` is what the renderer made of it, sealed by the module.
-- Refusals: WA001 period, WA002 number of the day, WA003 a way or value that does not exist.

CREATE TABLE accounts.paper (
    id text PRIMARY KEY CHECK (id ~ '^rpt_[0-9a-z]{26}$'),
    kind text NOT NULL CHECK (kind IN ('statement', 'account_proof', 'balance_certificate')),
    monthly boolean NOT NULL DEFAULT false,
    party_id text NOT NULL,
    account_id text NOT NULL,
    from_date date,
    to_date date,
    -- The time that a statement reaches: the end of its last day, or the request on that day.
    closes_at timestamptz,
    language text NOT NULL CHECK (language ~ '^[A-Za-z0-9-]{2,35}$'),
    format text NOT NULL CHECK (format IN ('pdf', 'csv')),
    protection bytea CHECK (octet_length(protection) BETWEEN 1 AND 4096),
    reason_code text,
    state text NOT NULL CHECK (state IN ('awaiting_payment', 'producing', 'ready', 'failed',
        'cancelled', 'expired')),
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts BETWEEN 0 AND 3),
    next_at timestamptz NOT NULL,
    quote_id text UNIQUE,
    fee bigint CHECK (fee > 0),
    fee_currency text CHECK (fee_currency ~ '^[A-Z0-9]{3,12}$'),
    quote_ends timestamptz,
    movement_id text UNIQUE,
    -- What `movement` still has to do with the reserved fee, and that it has done it.
    fee_order text CHECK (fee_order IN ('book', 'release')),
    fee_done boolean NOT NULL DEFAULT false,
    -- Staff know that it was not made.
    told boolean NOT NULL DEFAULT false,
    -- What stands on the paper and is answered to a check: masked, nothing else.
    content jsonb,
    token_hash bytea UNIQUE CHECK (octet_length(token_hash) = 32),
    token_sealed bytea,
    short_code text UNIQUE CHECK (short_code ~ '^[0-9A-Z]{10}$'),
    object_sealed bytea,
    file_hash text CHECK (file_hash ~ '^[0-9a-f]{64}$'),
    created_at timestamptz NOT NULL,
    expires_at timestamptz,
    cause_id uuid NOT NULL,
    CHECK ((kind = 'statement') = (from_date IS NOT NULL AND to_date IS NOT NULL
        AND closes_at IS NOT NULL)),
    CHECK (from_date <= to_date AND to_date < from_date + interval '12 months'),
    CHECK (kind = 'statement' OR (format = 'pdf' AND protection IS NULL AND NOT monthly)),
    CHECK (format = 'pdf' OR protection IS NULL),
    -- Only a letter has a fee, and a fee is whole.
    CHECK ((quote_id IS NULL) = (fee IS NULL) AND (fee IS NULL) = (fee_currency IS NULL)
        AND (fee IS NULL) = (quote_ends IS NULL)),
    CHECK (fee IS NULL OR kind <> 'statement'),
    CHECK (movement_id IS NULL OR fee IS NOT NULL),
    CHECK (fee_order IS NULL OR movement_id IS NOT NULL),
    CHECK (NOT fee_done OR fee_order IS NOT NULL),
    CHECK (state <> 'awaiting_payment' OR (fee IS NOT NULL AND movement_id IS NULL)),
    CHECK (state NOT IN ('producing', 'ready', 'failed', 'expired') OR fee IS NULL
        OR movement_id IS NOT NULL),
    -- Given out only when the fee is booked; a paper that was not made books none.
    CHECK (state NOT IN ('ready', 'expired') OR (file_hash IS NOT NULL AND expires_at IS NOT NULL
        AND content IS NOT NULL AND (fee IS NULL OR (fee_order IS NOT DISTINCT FROM 'book' AND fee_done)))),
    CHECK (state <> 'ready' OR object_sealed IS NOT NULL),
    CHECK (state NOT IN ('failed', 'cancelled') OR fee_order IS DISTINCT FROM 'book'),
    CHECK (state <> 'failed' OR fee IS NULL OR fee_order IS NOT DISTINCT FROM 'release'),
    CHECK ((token_hash IS NULL) = (token_sealed IS NULL)
        AND (token_hash IS NULL) = (short_code IS NULL))
);
-- The same request while a paper is made gives that paper (ACC-057).
CREATE UNIQUE INDEX paper_open ON accounts.paper (party_id, account_id, kind, language, format,
    coalesce(from_date, '-infinity'), coalesce(to_date, '-infinity'), (protection IS NOT NULL))
    WHERE state IN ('awaiting_payment', 'producing') AND NOT monthly;
CREATE UNIQUE INDEX paper_monthly ON accounts.paper (party_id, account_id, from_date)
    WHERE monthly;
CREATE INDEX paper_account ON accounts.paper (party_id, account_id, created_at, id);
CREATE INDEX paper_due ON accounts.paper (next_at, id)
    WHERE state IN ('awaiting_payment', 'producing') OR (fee_order IS NOT NULL AND NOT fee_done)
        OR (state = 'failed' AND NOT told);
CREATE INDEX paper_expiry ON accounts.paper (expires_at, id) WHERE state = 'ready';
SELECT kit.keep('accounts.paper', 'state');

CREATE FUNCTION accounts.guard_paper() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state NOT IN ('awaiting_payment', 'producing') OR NEW.movement_id IS NOT NULL
            OR NEW.object_sealed IS NOT NULL THEN
            RAISE EXCEPTION 'a paper begins unpaid or being made' USING ERRCODE = 'WA003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.kind, NEW.monthly, NEW.party_id, NEW.account_id, NEW.language, NEW.format,
            NEW.created_at) IS DISTINCT FROM (OLD.id, OLD.kind, OLD.monthly, OLD.party_id,
            OLD.account_id, OLD.language, OLD.format, OLD.created_at)
        OR (NEW.from_date, NEW.to_date, NEW.closes_at, NEW.protection, NEW.reason_code,
            NEW.quote_id, NEW.fee, NEW.fee_currency, NEW.quote_ends) IS DISTINCT FROM
            (OLD.from_date, OLD.to_date, OLD.closes_at, OLD.protection, OLD.reason_code,
            OLD.quote_id, OLD.fee, OLD.fee_currency, OLD.quote_ends)
        OR (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id)
        OR (OLD.fee_done AND (NOT NEW.fee_done OR NEW.fee_order IS DISTINCT FROM OLD.fee_order))
        OR (OLD.file_hash IS NOT NULL AND (NEW.file_hash, NEW.content, NEW.token_hash,
            NEW.expires_at) IS DISTINCT FROM (OLD.file_hash, OLD.content, OLD.token_hash,
            OLD.expires_at))
        OR (OLD.state <> NEW.state AND (OLD.state, NEW.state) NOT IN (
            ('awaiting_payment', 'producing'), ('awaiting_payment', 'cancelled'),
            ('producing', 'ready'), ('producing', 'failed'), ('ready', 'expired'))) THEN
        RAISE EXCEPTION 'a paper does not change so' USING ERRCODE = 'WA003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER paper_guard BEFORE INSERT OR UPDATE ON accounts.paper
    FOR EACH ROW EXECUTE FUNCTION accounts.guard_paper();
ALTER TABLE accounts.paper ENABLE ALWAYS TRIGGER paper_guard;

CREATE TABLE accounts.mini (
    id text PRIMARY KEY CHECK (id ~ '^rpt_[0-9a-z]{26}$'),
    party_id text NOT NULL,
    account_id text NOT NULL,
    day date NOT NULL,
    place integer NOT NULL CHECK (place > 0),
    asked_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    -- Two requests at one moment never share a place of the day.
    UNIQUE (party_id, day, place)
);
SELECT kit.keep('accounts.mini', 'history');

CREATE FUNCTION accounts.moment(millis bigint) RETURNS timestamptz
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT timestamptz 'epoch' + millis * interval '1 millisecond';
$$;

CREATE FUNCTION accounts.millis(at timestamptz) RETURNS bigint
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT (extract(epoch FROM at) * 1000)::bigint;
$$;

CREATE FUNCTION accounts.paper_shown(p accounts.paper) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('id', p.id, 'kind', p.kind, 'party', p.party_id, 'account',
        p.account_id, 'from', p.from_date, 'to', p.to_date,
        'starts_at', accounts.millis(p.from_date::timestamp AT TIME ZONE 'UTC'),
        'closes_at', accounts.millis(p.closes_at), 'language', p.language, 'format', p.format,
        'protection', encode(p.protection, 'hex'), 'state', p.state, 'attempts', p.attempts,
        'quote', p.quote_id, 'fee', p.fee, 'currency', p.fee_currency,
        'quote_ends', accounts.millis(p.quote_ends), 'movement', p.movement_id,
        'fee_order', p.fee_order, 'fee_done', p.fee_done, 'told', p.told, 'content', p.content,
        'token', encode(p.token_sealed, 'hex'), 'short_code', p.short_code,
        'object', encode(p.object_sealed, 'hex'), 'file_hash', p.file_hash,
        'created_at', accounts.millis(p.created_at), 'expires_at', accounts.millis(p.expires_at));
$$;

-- The paper that is being made for the same request, if there is one.
CREATE FUNCTION accounts.open_paper(q jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT accounts.paper_shown(p) FROM accounts.paper AS p
    WHERE p.party_id = q ->> 'party' AND p.account_id = q ->> 'account' AND p.kind = q ->> 'kind'
        AND p.language = q ->> 'language' AND p.format = q ->> 'format' AND NOT p.monthly
        AND p.from_date IS NOT DISTINCT FROM (q ->> 'from')::date
        AND p.to_date IS NOT DISTINCT FROM (q ->> 'to')::date
        AND (p.protection IS NOT NULL) = coalesce((q ->> 'protected')::boolean, false)
        AND p.state IN ('awaiting_payment', 'producing');
$$;

-- The length and end of a period: at most 12 months, and no day that has not begun.
CREATE FUNCTION accounts.check_period(q jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    f date := (q ->> 'from')::date;
    t date := (q ->> 'to')::date;
    today date := (accounts.moment((q ->> 'now')::bigint) AT TIME ZONE 'UTC')::date;
BEGIN
    IF f IS NULL OR t IS NULL OR f > t OR t > today OR t >= f + interval '12 months' THEN
        RAISE EXCEPTION 'no such period' USING ERRCODE = 'WA001';
    END IF;
    RETURN '{}';
END $$;

-- Begins a paper, or finds the one that is being made for the same request.
CREATE FUNCTION accounts.begin_paper(q jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_at timestamptz := accounts.moment((q ->> 'now')::bigint);
    known jsonb;
BEGIN
    PERFORM pg_advisory_xact_lock(7316, hashtext('paper ' || (q ->> 'party') || (q ->> 'account')));
    known := accounts.open_paper(q);
    IF known IS NOT NULL THEN
        RETURN known;
    END IF;
    IF q ->> 'kind' = 'statement' THEN
        PERFORM accounts.check_period(q);
    END IF;
    INSERT INTO accounts.paper (id, kind, party_id, account_id, from_date, to_date, closes_at,
        language, format, protection, reason_code, state, next_at, quote_id, fee, fee_currency,
        quote_ends, created_at)
    VALUES (q ->> 'id', q ->> 'kind', q ->> 'party', q ->> 'account', (q ->> 'from')::date,
        (q ->> 'to')::date,
        least(((q ->> 'to')::date + 1)::timestamp AT TIME ZONE 'UTC', now_at + CASE
            WHEN q ->> 'kind' = 'statement' THEN interval '0' END),
        q ->> 'language', q ->> 'format', decode(q ->> 'protection', 'hex'), q ->> 'reason',
        CASE WHEN q ->> 'quote' IS NULL THEN 'producing' ELSE 'awaiting_payment' END, now_at,
        q ->> 'quote', (q ->> 'fee')::bigint, q ->> 'fee_currency',
        accounts.moment((q ->> 'quote_ends')::bigint), now_at);
    RETURN (SELECT accounts.paper_shown(p) FROM accounts.paper AS p WHERE p.id = q ->> 'id');
END $$;

-- The monthly statements of the month before, for accounts that a party owns or holds jointly,
-- once each (ACC-055). Answers how many were begun; the caller goes on until none is left.
CREATE FUNCTION accounts.begin_monthly(q jsonb) RETURNS jsonb
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH period AS (
        SELECT accounts.moment((q ->> 'now')::bigint) AS now_at,
            date_trunc('month', accounts.moment((q ->> 'now')::bigint) AT TIME ZONE 'UTC')::date
                AS ends
    ), wanted AS (
        SELECT l.party_id, l.id, row_number() OVER (ORDER BY l.row_id) AS n
        FROM accounts.link AS l CROSS JOIN period AS p
        WHERE l.kind IN ('wallet', 'bank_account') AND l.held_as IN ('owner', 'joint_holder')
            AND l.status <> 'removed'
            AND extract(day FROM p.now_at AT TIME ZONE 'UTC') >= (q ->> 'day')::integer
            -- An account that the party has had only since this month has no month before.
            AND coalesce(uuid_extract_timestamp(l.row_id), '-infinity')
                < p.ends::timestamp AT TIME ZONE 'UTC'
            AND NOT EXISTS (SELECT FROM accounts.paper AS o WHERE o.monthly
                AND o.party_id = l.party_id AND o.account_id = l.id
                AND o.from_date = (p.ends - interval '1 month')::date)
        ORDER BY l.row_id LIMIT jsonb_array_length(q -> 'ids')
    ), made AS (
        INSERT INTO accounts.paper (id, kind, monthly, party_id, account_id, from_date, to_date,
            closes_at, language, format, state, next_at, created_at)
        SELECT q -> 'ids' ->> (w.n - 1)::integer, 'statement', true, w.party_id, w.id,
            (p.ends - interval '1 month')::date, p.ends - 1, p.ends::timestamp AT TIME ZONE 'UTC',
            q ->> 'language', 'pdf', 'producing', p.now_at, p.now_at
        FROM wanted AS w CROSS JOIN period AS p
        ON CONFLICT DO NOTHING RETURNING 1
    )
    SELECT jsonb_build_object('begun', count(*)) FROM made;
$$;

-- Takes papers that have work, each for one worker: until the lease ends nobody else has them.
CREATE FUNCTION accounts.take_papers(q jsonb) RETURNS jsonb
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (
        SELECT p.id FROM accounts.paper AS p
        WHERE (p.state IN ('awaiting_payment', 'producing')
                OR (p.fee_order IS NOT NULL AND NOT p.fee_done)
                OR (p.state = 'failed' AND NOT p.told))
            AND p.next_at <= accounts.moment((q ->> 'now')::bigint)
        ORDER BY p.next_at, p.id LIMIT (q ->> 'count')::integer FOR UPDATE SKIP LOCKED
    ), taken AS (
        UPDATE accounts.paper AS p SET next_at = accounts.moment((q ->> 'until')::bigint)
        FROM due WHERE p.id = due.id RETURNING p.*
    )
    SELECT coalesce(jsonb_agg(accounts.paper_shown(t) ORDER BY t.created_at, t.id), '[]')
    FROM taken AS t;
$$;

-- What `movement` says of a quote: the fee is reserved, or it never will be. A fee that is
-- reserved after the paper was cancelled is given back.
CREATE FUNCTION accounts.fee_answer(q jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_at timestamptz := accounts.moment((q ->> 'now')::bigint);
BEGIN
    IF q ->> 'movement' IS NULL THEN
        UPDATE accounts.paper AS p SET state = 'cancelled' WHERE p.id = q ->> 'id'
            AND p.state = 'awaiting_payment';
    ELSE
        UPDATE accounts.paper AS p SET movement_id = q ->> 'movement', next_at = now_at,
            state = CASE p.state WHEN 'awaiting_payment' THEN 'producing' ELSE p.state END,
            fee_order = CASE p.state WHEN 'cancelled' THEN 'release' END
        WHERE p.id = q ->> 'id' AND p.movement_id IS NULL
            AND p.state IN ('awaiting_payment', 'cancelled');
    END IF;
    RETURN (SELECT accounts.paper_shown(p) FROM accounts.paper AS p WHERE p.id = q ->> 'id');
END $$;

-- The file is kept. Without a fee the paper is ready; with one, the fee is to be booked first.
CREATE FUNCTION accounts.paper_made(q jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE accounts.paper AS p SET object_sealed = decode(q ->> 'object', 'hex'),
        file_hash = q ->> 'hash', content = q -> 'content',
        token_hash = decode(q ->> 'token_hash', 'hex'),
        token_sealed = decode(q ->> 'token', 'hex'), short_code = q ->> 'short_code',
        expires_at = accounts.moment((q ->> 'expires')::bigint),
        next_at = accounts.moment((q ->> 'now')::bigint),
        fee_order = CASE WHEN p.fee IS NOT NULL THEN 'book' END,
        state = CASE WHEN p.fee IS NULL THEN 'ready' ELSE p.state END
    WHERE p.id = q ->> 'id' AND p.state = 'producing' AND p.file_hash IS NULL;
    RETURN jsonb_build_object('changed', FOUND, 'paper', (SELECT accounts.paper_shown(p)
        FROM accounts.paper AS p WHERE p.id = q ->> 'id'));
END $$;

-- One attempt has failed. The third one, or one that no later attempt can mend, is the end: the
-- reservation of a fee is then to be ended.
CREATE FUNCTION accounts.paper_failed(q jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    paper accounts.paper;
    over boolean;
BEGIN
    SELECT p.* INTO paper FROM accounts.paper AS p WHERE p.id = q ->> 'id' FOR UPDATE;
    IF paper.state <> 'producing' OR paper.file_hash IS NOT NULL THEN
        RETURN jsonb_build_object('failed', false);
    END IF;
    over := (q ->> 'final')::boolean OR paper.attempts + 1 >= 3;
    UPDATE accounts.paper AS p SET attempts = paper.attempts + 1,
        next_at = accounts.moment((q ->> CASE WHEN over THEN 'now' ELSE 'again' END)::bigint),
        state = CASE WHEN over THEN 'failed' ELSE p.state END,
        fee_order = CASE WHEN over AND p.fee IS NOT NULL THEN 'release' END
    WHERE p.id = paper.id;
    RETURN jsonb_build_object('failed', over);
END $$;

-- The order about the fee was carried out, or `movement` has ended the reservation itself. A
-- paper whose fee is booked is ready; one whose fee can no longer be booked is not given out.
CREATE FUNCTION accounts.fee_settled(q jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    changed boolean;
    done boolean := (q ->> 'done')::boolean;
BEGIN
    UPDATE accounts.paper AS p SET fee_done = true,
        fee_order = CASE WHEN done THEN p.fee_order ELSE 'release' END,
        state = CASE WHEN p.state <> 'producing' THEN p.state
            WHEN done THEN 'ready' ELSE 'failed' END
    WHERE p.id = q ->> 'id' AND p.fee_order = q ->> 'order' AND NOT p.fee_done;
    changed := FOUND;
    RETURN jsonb_build_object('changed', changed, 'paper', (SELECT accounts.paper_shown(p)
        FROM accounts.paper AS p WHERE p.id = q ->> 'id'));
END $$;

-- The file of a paper is deleted; what stands on it can still be checked.
CREATE FUNCTION accounts.paper_expired(q jsonb) RETURNS jsonb
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH gone AS (
        UPDATE accounts.paper AS p SET state = 'expired', object_sealed = NULL
        WHERE p.id = q ->> 'id' AND p.state = 'ready'
            AND p.expires_at <= accounts.moment((q ->> 'now')::bigint) RETURNING 1
    )
    SELECT jsonb_build_object('changed', count(*)) FROM gone;
$$;

CREATE FUNCTION accounts.paper_told(q jsonb) RETURNS jsonb
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH known AS (
        UPDATE accounts.paper AS p SET told = true
        WHERE p.id = q ->> 'id' AND p.state = 'failed' AND NOT p.told RETURNING 1
    )
    SELECT jsonb_build_object('changed', count(*)) FROM known;
$$;

CREATE FUNCTION accounts.expiring(q jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(jsonb_agg(accounts.paper_shown(p)), '[]') FROM (
        SELECT x.* FROM accounts.paper AS x WHERE x.state = 'ready'
            AND x.expires_at <= accounts.moment((q ->> 'now')::bigint)
        ORDER BY x.expires_at, x.id LIMIT (q ->> 'count')::integer) AS p;
$$;

-- A mini statement has a place of its day; above the number of the day there is none.
CREATE FUNCTION accounts.begin_mini(q jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_at timestamptz := accounts.moment((q ->> 'now')::bigint);
    today date := (now_at AT TIME ZONE 'UTC')::date;
    taken integer;
BEGIN
    PERFORM pg_advisory_xact_lock(7316, hashtext('mini ' || (q ->> 'party')));
    SELECT count(*) INTO taken FROM accounts.mini AS m
        WHERE m.party_id = q ->> 'party' AND m.day = today;
    IF taken >= (q ->> 'most')::integer THEN
        RAISE EXCEPTION 'no more today' USING ERRCODE = 'WA002';
    END IF;
    INSERT INTO accounts.mini (id, party_id, account_id, day, place, asked_at)
    VALUES (q ->> 'id', q ->> 'party', q ->> 'account', today, taken + 1, now_at);
    RETURN '{}';
END $$;

-- The last entries of the account of a mini statement, for its message.
CREATE FUNCTION accounts.mini_lines(q jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(jsonb_agg(jsonb_build_object('party', e.party_id, 'direction', e.direction,
        'amount', e.amount, 'currency', e.currency, 'type', e.type, 'state', e.state,
        'at', accounts.millis(e.sort_at)) ORDER BY e.sort_at DESC, e.id DESC), '[]')
    FROM (SELECT x.*, l.party_id, l.currency FROM accounts.mini AS m
        JOIN accounts.link AS l ON l.party_id = m.party_id AND l.id = m.account_id
            AND l.status <> 'removed'
        JOIN accounts.entry AS x ON x.link = l.row_id
        WHERE m.id = q ->> 'id' ORDER BY x.sort_at DESC, x.id DESC
        LIMIT (q ->> 'count')::integer) AS e;
$$;

-- The booked entries of a period in the order of their booking, after the one named last.
CREATE FUNCTION accounts.booked_entries(q jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(jsonb_agg(jsonb_build_object('id', e.id, 'at', accounts.millis(e.booked_at),
        'direction', e.direction, 'amount', e.amount, 'fee', e.fee, 'tax', e.tax, 'type', e.type,
        'state', e.state, 'movement', e.movement_id, 'network_ref', e.network_ref,
        'name', e.name, 'name_from', e.payee_from) ORDER BY e.booked_at, e.id), '[]')
    FROM (SELECT x.*, encode(n.payee_name, 'hex') AS name, n.payee_from
        FROM accounts.entry AS x
        LEFT JOIN accounts.note AS n ON n.entry_id = x.id AND n.party_id = q ->> 'party'
        WHERE x.link = (q ->> 'link')::uuid
            AND x.state IN ('completed', 'returned', 'reversed', 'refunded')
            AND x.booked_at >= accounts.moment((q ->> 'from')::bigint)
            AND x.booked_at < accounts.moment((q ->> 'to')::bigint)
            AND (x.booked_at, x.id) > (coalesce(accounts.moment((q ->> 'after')::bigint),
                '-infinity'), coalesce(q ->> 'after_id',
                '00000000-0000-0000-0000-000000000000')::uuid)
        ORDER BY x.booked_at, x.id LIMIT (q ->> 'count')::integer) AS e;
$$;
CREATE INDEX entry_booked ON accounts.entry (link, booked_at, id) WHERE booked_at IS NOT NULL;

-- A paper of a live account of the party, or of any account for staff.
CREATE FUNCTION accounts.get_paper(q jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT accounts.paper_shown(p) || jsonb_build_object('held_as', l.held_as)
    FROM accounts.paper AS p JOIN accounts.link AS l ON l.party_id = p.party_id
        AND l.id = p.account_id AND l.status <> 'removed'
    WHERE p.id = q ->> 'id' AND (q ->> 'party' IS NULL OR p.party_id = q ->> 'party');
$$;

CREATE FUNCTION accounts.paper_by_quote(q jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT accounts.paper_shown(p) FROM accounts.paper AS p WHERE p.quote_id = q ->> 'quote';
$$;

-- A paper that was given out, by the hash of its token or by its short code.
CREATE FUNCTION accounts.check_paper(q jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT accounts.paper_shown(p) FROM accounts.paper AS p
    WHERE p.state IN ('ready', 'expired')
        AND CASE WHEN q ->> 'token_hash' IS NOT NULL
            THEN p.token_hash = decode(q ->> 'token_hash', 'hex')
            ELSE p.short_code = q ->> 'short_code' END;
$$;

CREATE FUNCTION accounts.paper_change(name text, request text) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    answer jsonb;
BEGIN
    IF name <> ALL (ARRAY['begin_paper', 'begin_monthly', 'take_papers', 'fee_answer',
        'paper_made', 'paper_failed', 'fee_settled', 'paper_told', 'paper_expired', 'begin_mini']) THEN
        RAISE EXCEPTION 'no such change' USING ERRCODE = 'WA003';
    END IF;
    EXECUTE format('SELECT accounts.%I($1)', name) INTO answer USING request::jsonb;
    RETURN answer::text;
END $$;

CREATE FUNCTION accounts.paper_reading(name text, request text) RETURNS text
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    answer jsonb;
BEGIN
    IF name <> ALL (ARRAY['open_paper', 'check_period', 'expiring', 'mini_lines',
        'booked_entries', 'get_paper', 'paper_by_quote', 'check_paper']) THEN
        RAISE EXCEPTION 'no such reading' USING ERRCODE = 'WA003';
    END IF;
    EXECUTE format('SELECT accounts.%I($1)', name) INTO answer USING request::jsonb;
    RETURN answer::text;
END $$;

GRANT EXECUTE ON FUNCTION accounts.moment(bigint), accounts.millis(timestamptz),
    accounts.paper_shown(accounts.paper), accounts.open_paper(jsonb),
    accounts.check_period(jsonb), accounts.expiring(jsonb), accounts.mini_lines(jsonb),
    accounts.booked_entries(jsonb), accounts.get_paper(jsonb), accounts.paper_by_quote(jsonb),
    accounts.check_paper(jsonb), accounts.paper_reading(text, text)
    TO accounts_read, accounts_write;
GRANT EXECUTE ON FUNCTION accounts.paper_change(text, text), accounts.begin_paper(jsonb),
    accounts.begin_monthly(jsonb), accounts.take_papers(jsonb), accounts.fee_answer(jsonb),
    accounts.paper_made(jsonb), accounts.paper_failed(jsonb), accounts.fee_settled(jsonb),
    accounts.paper_told(jsonb), accounts.paper_expired(jsonb), accounts.begin_mini(jsonb), accounts.guard_paper()
    TO accounts_write;
