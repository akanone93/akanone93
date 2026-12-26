-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Approval rules, orders and votes (BUS-010 to BUS-029). The role of the module reads; the
-- rules in force, every order, vote and state change only through the functions here.

CREATE TABLE business.rule_set (
    account_id text NOT NULL REFERENCES business.account (id),
    version integer NOT NULL CHECK (version > 0),
    rules jsonb NOT NULL CHECK (jsonb_typeof(rules) = 'array'),
    content_hash text NOT NULL CHECK (content_hash ~ '^[0-9a-f]{64}$'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (account_id, version)
);
SELECT kit.keep('business.rule_set', 'history');

CREATE TABLE business.substitution (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id text NOT NULL REFERENCES business.account (id),
    from_party text NOT NULL CHECK (from_party ~ '^pty_'),
    to_party text NOT NULL CHECK (to_party ~ '^pty_'),
    from_date date NOT NULL,
    to_date date NOT NULL,
    cause_id uuid NOT NULL,
    CONSTRAINT substitution_two CHECK (from_party <> to_party),
    CONSTRAINT substitution_dates CHECK (to_date >= from_date)
);
CREATE INDEX substitution_to ON business.substitution (account_id, to_party, to_date);
CREATE INDEX substitution_from ON business.substitution (account_id, from_party, to_date);
SELECT kit.keep('business.substitution', 'history');

-- A substitution that ended early because one of the two was removed (BUS-003, BUS-008). It
-- stays ended also when the person returns.
CREATE TABLE business.substitution_end (
    substitution_id uuid PRIMARY KEY REFERENCES business.substitution (id),
    cause_id uuid NOT NULL
);
SELECT kit.keep('business.substitution_end', 'history');

-- The days after the due date of an own reminder plan, kept as one number with three digits
-- for each reminder, the first lowest. Nothing where the number is no plan: at most five
-- days from 1 to 365, each later than the one before (business.md §9).
CREATE FUNCTION business.plan_days(p_plan bigint) RETURNS integer[]
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH d AS (SELECT i, ((p_plan / (1000::numeric ^ i)::bigint) % 1000)::integer AS day
        FROM generate_series(0, 4) AS i)
    SELECT CASE WHEN p_plan >= 0 AND p_plan < 1000000000000000
        AND NOT EXISTS (SELECT 1 FROM d WHERE d.day > 365)
        AND NOT EXISTS (SELECT 1 FROM d a JOIN d b ON b.i = a.i + 1
            WHERE b.day <> 0 AND (a.day = 0 OR b.day <= a.day))
        THEN ARRAY(SELECT d.day FROM d WHERE d.day > 0 ORDER BY d.i) END;
$$;

-- The own values of a company (BUS-016); durations in seconds.
CREATE TABLE business.option (
    account_id text NOT NULL REFERENCES business.account (id),
    key text NOT NULL CHECK (key ~ '^business\.[A-Za-z]{1,60}$'),
    value bigint NOT NULL CHECK (value >= 0),
    cause_id uuid NOT NULL,
    CONSTRAINT option_plan CHECK (key <> 'business.reminderPlan'
        OR business.plan_days(value) IS NOT NULL),
    PRIMARY KEY (account_id, key)
);
SELECT kit.keep('business.option', 'state');

CREATE TABLE business.orders (
    id uuid PRIMARY KEY,
    account_id text NOT NULL REFERENCES business.account (id),
    creator_id text NOT NULL CHECK (creator_id ~ '^pty_'),
    kind text NOT NULL CHECK (kind IN ('payment', 'file', 'mandate')),
    service text NOT NULL CHECK (service IN ('payments', 'files', 'salary')),
    content_id text NOT NULL CHECK (content_id ~ '^(mov|blk|mnd)_[0-9a-hjkmnp-tv-z]{26}$'),
    wallet_id text NOT NULL CHECK (wallet_id ~ '^wal_'),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    movement_type text CHECK (length(movement_type) <= 100),
    new_supplier boolean NOT NULL,
    supplier_id uuid,
    content_hash text NOT NULL CHECK (content_hash ~ '^[0-9a-f]{64}$'),
    content_version integer NOT NULL DEFAULT 1 CHECK (content_version > 0),
    requirement jsonb NOT NULL,
    state text NOT NULL CHECK (state IN ('draft', 'waiting', 'approved', 'executing',
        'done', 'declined', 'expired', 'withdrawn')),
    result text CHECK (result IN ('completed', 'failed', 'refused', 'partly')),
    urgent boolean NOT NULL,
    execute_on date,
    expires_at timestamptz NOT NULL,
    remind_at timestamptz,
    -- Once set, the other part may have the approvals: the order can no longer be taken back.
    release_started boolean NOT NULL DEFAULT false,
    -- Whether the part that owns the content has been told how the order ended.
    handed boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    cause_id uuid NOT NULL,
    CONSTRAINT order_release CHECK (NOT release_started
        OR state IN ('approved', 'executing', 'done', 'declined'))
);
CREATE UNIQUE INDEX orders_content ON business.orders (content_id);
CREATE INDEX orders_account ON business.orders (account_id, state, id);
CREATE INDEX orders_supplier ON business.orders (supplier_id) WHERE supplier_id IS NOT NULL;
CREATE INDEX orders_created ON business.orders (account_id, created_at);
CREATE INDEX orders_expiry ON business.orders (expires_at) WHERE state = 'waiting';
CREATE INDEX orders_reminder ON business.orders (remind_at) WHERE state = 'waiting';
CREATE INDEX orders_open ON business.orders (created_at)
    WHERE NOT handed AND state IN ('approved', 'declined', 'expired', 'withdrawn');
SELECT kit.keep('business.orders', 'state');

CREATE TABLE business.vote (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id uuid NOT NULL REFERENCES business.orders (id),
    content_version integer NOT NULL,
    party_id text NOT NULL CHECK (party_id ~ '^pty_'),
    -- The person in whose place the vote counts: the voter, or the absent person (BUS-014).
    seat text NOT NULL CHECK (seat ~ '^pty_'),
    grp text CHECK (grp IN ('a', 'b')),
    decision text NOT NULL CHECK (decision IN ('approved', 'declined')),
    approval_id text CHECK (approval_id ~ '^apr_[0-9a-hjkmnp-tv-z]{26}$'),
    content_hash text NOT NULL CHECK (content_hash ~ '^[0-9a-f]{64}$'),
    note_ref text CHECK (note_ref ~ '^nte_[0-9a-hjkmnp-tv-z]{26}$'),
    discarded boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    CONSTRAINT vote_evidence CHECK (decision <> 'approved' OR approval_id IS NOT NULL)
);
-- One person votes once, one seat is filled once, one approval serves one vote (BUS-020).
CREATE UNIQUE INDEX vote_person ON business.vote (order_id, party_id) WHERE NOT discarded;
CREATE UNIQUE INDEX vote_seat ON business.vote (order_id, seat) WHERE NOT discarded;
CREATE UNIQUE INDEX vote_approval ON business.vote (approval_id);
CREATE INDEX vote_order ON business.vote (order_id);
CREATE INDEX vote_party ON business.vote (party_id) WHERE NOT discarded;
CREATE INDEX vote_seat_party ON business.vote (seat) WHERE NOT discarded;
SELECT kit.keep('business.vote', 'state');

CREATE TABLE business.comment (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id uuid NOT NULL REFERENCES business.orders (id),
    party_id text NOT NULL CHECK (party_id ~ '^pty_'),
    comment_ref text NOT NULL CHECK (comment_ref ~ '^nte_[0-9a-hjkmnp-tv-z]{26}$'),
    at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    cause_id uuid NOT NULL
);
CREATE INDEX comment_order ON business.comment (order_id, at, id);
SELECT kit.keep('business.comment', 'history');

-- What the approvals of an order are, counted from the votes that still hold.
CREATE FUNCTION business.tally(p_order uuid, OUT total int, OUT a int, OUT b int)
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT count(*)::int, (count(*) FILTER (WHERE v.grp = 'a'))::int,
        (count(*) FILTER (WHERE v.grp = 'b'))::int
    FROM business.vote v WHERE v.order_id = p_order AND NOT v.discarded
        AND v.decision = 'approved';
$$;

CREATE FUNCTION business.met(p_order uuid, p_requirement jsonb) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(t.total >= (p_requirement ->> 'total')::int
        AND t.a >= (p_requirement ->> 'groupA')::int
        AND t.b >= (p_requirement ->> 'groupB')::int, false)
    FROM business.tally(p_order) AS t;
$$;

CREATE FUNCTION business.guard_order() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'draft' OR NEW.release_started OR NEW.handed THEN
            RAISE EXCEPTION 'order begins as a draft' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.account_id, NEW.creator_id, NEW.kind, NEW.service, NEW.content_id,
        NEW.wallet_id, NEW.created_at) IS DISTINCT FROM (OLD.id, OLD.account_id,
        OLD.creator_id, OLD.kind, OLD.service, OLD.content_id, OLD.wallet_id,
        OLD.created_at) THEN
        RAISE EXCEPTION 'order is fixed' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('draft', 'waiting'),
        ('draft', 'withdrawn'), ('waiting', 'draft'), ('waiting', 'approved'),
        ('waiting', 'declined'), ('waiting', 'expired'), ('waiting', 'withdrawn'),
        ('approved', 'executing'), ('approved', 'withdrawn'), ('approved', 'declined'),
        ('approved', 'waiting'), ('approved', 'draft'), ('executing', 'done')) THEN
        RAISE EXCEPTION 'order state' USING ERRCODE = 'WC003';
    END IF;
    -- What may be with the other part is neither changed nor taken back.
    IF OLD.release_started AND (NOT NEW.release_started OR (NEW.state <> OLD.state
        AND NEW.state NOT IN ('executing', 'declined', 'done'))) THEN
        RAISE EXCEPTION 'order is being carried out' USING ERRCODE = 'WC003';
    END IF;
    IF (NEW.amount_minor, NEW.currency, NEW.content_hash, NEW.content_version,
        NEW.requirement, NEW.movement_type, NEW.new_supplier, NEW.supplier_id)
        IS DISTINCT FROM (OLD.amount_minor, OLD.currency, OLD.content_hash,
        OLD.content_version, OLD.requirement, OLD.movement_type, OLD.new_supplier,
        OLD.supplier_id) AND NOT (OLD.state = 'draft' OR NEW.state = 'draft') THEN
        RAISE EXCEPTION 'content and requirement are fixed' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'approved' AND OLD.state <> 'approved'
        AND NOT business.met(NEW.id, NEW.requirement) THEN
        RAISE EXCEPTION 'approvals are missing' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.release_started AND NOT OLD.release_started
        AND NOT (NEW.state = 'approved' AND business.met(NEW.id, NEW.requirement)) THEN
        RAISE EXCEPTION 'approvals are missing' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER order_guard BEFORE INSERT OR UPDATE ON business.orders
    FOR EACH ROW EXECUTE FUNCTION business.guard_order();

CREATE FUNCTION business.guard_vote() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.orders;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF OLD.discarded OR NOT NEW.discarded OR (to_jsonb(NEW) - 'discarded' - 'cause_id')
            <> (to_jsonb(OLD) - 'discarded' - 'cause_id') THEN
            RAISE EXCEPTION 'vote is fixed' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    SELECT o.* INTO target FROM business.orders o WHERE o.id = NEW.order_id;
    IF target.state IS DISTINCT FROM 'waiting' OR NEW.discarded
        OR NEW.content_version <> target.content_version
        OR NEW.content_hash <> target.content_hash THEN
        RAISE EXCEPTION 'vote does not fit the order' USING ERRCODE = 'WC003';
    END IF;
    IF (NEW.party_id = target.creator_id OR NEW.seat = target.creator_id) AND NOT EXISTS (
        SELECT 1 FROM business.account a WHERE a.id = target.account_id
        AND a.mode = 'single_owner' AND NEW.party_id = ANY (a.owner_ids)) THEN
        RAISE EXCEPTION 'the creator does not count' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER vote_guard BEFORE INSERT OR UPDATE ON business.vote
    FOR EACH ROW EXECUTE FUNCTION business.guard_vote();

-- Whether this user may count for an order of this account and amount (BUS-012). The
-- operations ask the same of the person who calls; here it counts who else could.
CREATE FUNCTION business.may_approve(m business.member, p_service text, p_wallet text,
    p_amount bigint, p_currency text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce((m).state = 'active' AND NOT (m).external AND EXISTS (
        SELECT 1 FROM jsonb_array_elements((m).rights) AS r
        WHERE r ->> 'service' = 'BUSINESS_RIGHT_SERVICE_' || upper(p_service)
        AND r -> 'actions' ? 'BUSINESS_ACTION_APPROVE'
        AND (p_service <> 'salary' OR r -> 'actions' ? 'BUSINESS_ACTION_VIEW')
        AND (coalesce((r ->> 'allAccounts')::boolean, false) OR r -> 'walletScope' ? p_wallet)
        AND (p_amount IS NULL OR r -> 'maxAmount' IS NULL
            OR (r #>> '{maxAmount,currencyCode}' = p_currency
            AND p_amount <= (r #>> '{maxAmount,minorUnits}')::bigint))), false);
$$;

-- The seat that this person would fill: the own one, else that of an absent person whom the
-- person stands in for today (BUS-014). Nothing where the person cannot decide.
CREATE FUNCTION business.seat_of(p_order business.orders, p_party text, p_today date,
    OUT seat text, OUT grp text)
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    me business.member;
    alone boolean;
BEGIN
    SELECT a.mode = 'single_owner' AND p_party = ANY (a.owner_ids) INTO alone
    FROM business.account a WHERE a.id = (p_order).account_id;
    IF p_party = (p_order).creator_id AND NOT coalesce(alone, false) THEN
        RETURN;
    END IF;
    SELECT m.* INTO me FROM business.member m
    WHERE m.account_id = (p_order).account_id AND m.party_id = p_party;
    -- Whoever decides holds the right to approve on this account; the ceiling counts below.
    IF NOT business.may_approve(me, (p_order).service, (p_order).wallet_id, NULL,
        (p_order).currency) THEN
        RETURN;
    END IF;
    IF business.may_approve(me, (p_order).service, (p_order).wallet_id,
        (p_order).amount_minor, (p_order).currency) AND NOT EXISTS (
        SELECT 1 FROM business.vote v WHERE v.order_id = (p_order).id
        AND NOT v.discarded AND v.seat = p_party) THEN
        seat := p_party;
        grp := me.approval_group;
        RETURN;
    END IF;
    SELECT m.party_id, m.approval_group INTO seat, grp
    FROM business.substitution s
    JOIN business.member m ON m.account_id = s.account_id AND m.party_id = s.from_party
    WHERE s.account_id = (p_order).account_id AND s.to_party = p_party
        AND NOT EXISTS (SELECT 1 FROM business.substitution_end e
            WHERE e.substitution_id = s.id)
        -- The day of the database, not one that a caller names.
        AND (transaction_timestamp() AT TIME ZONE 'UTC')::date BETWEEN s.from_date AND s.to_date
        AND m.party_id <> (p_order).creator_id
        AND business.may_approve(m, (p_order).service, (p_order).wallet_id,
            (p_order).amount_minor, (p_order).currency)
        AND NOT EXISTS (SELECT 1 FROM business.vote v WHERE v.order_id = (p_order).id
            AND NOT v.discarded AND v.seat = m.party_id)
    ORDER BY m.party_id LIMIT 1;
END $$;

-- All matching rules combined by maximum (§4.2). Where the type of the payment is not yet
-- known, every rule with types counts, and two are asked unless a rule without types matches.
CREATE FUNCTION business.combine(p_rules jsonb, p_type text, p_wallet text, p_amount bigint,
    p_currency text, p_new boolean, p_file boolean) RETURNS jsonb
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH matching AS (
        SELECT r, coalesce(jsonb_array_length(r -> 'paymentTypes'), 0) = 0 AS untyped
        FROM jsonb_array_elements(p_rules) AS r
        WHERE (coalesce(jsonb_array_length(r -> 'paymentTypes'), 0) = 0 OR p_type IS NULL
                OR r -> 'paymentTypes' ? p_type)
            AND (coalesce(jsonb_array_length(r -> 'walletIds'), 0) = 0
                OR r -> 'walletIds' ? p_wallet)
            -- A band of another currency says nothing about this amount: it counts.
            AND (r -> 'amountFrom' IS NULL OR r #>> '{amountFrom,currencyCode}' <> p_currency
                OR p_amount >= (r #>> '{amountFrom,minorUnits}')::bigint)
            AND (r -> 'amountTo' IS NULL OR r #>> '{amountTo,currencyCode}' <> p_currency
                OR p_amount <= (r #>> '{amountTo,minorUnits}')::bigint)
            AND CASE coalesce(r ->> 'newSupplier', '') WHEN 'BUSINESS_CHOICE_YES' THEN p_new
                WHEN 'BUSINESS_CHOICE_NO' THEN NOT p_new ELSE true END
            AND CASE coalesce(r ->> 'file', '') WHEN 'BUSINESS_CHOICE_YES' THEN p_file
                WHEN 'BUSINESS_CHOICE_NO' THEN NOT p_file ELSE true END
    ), most AS (
        SELECT coalesce(max((r ->> 'requiredA')::int), 0) AS a,
            coalesce(max((r ->> 'requiredB')::int), 0) AS b,
            max((r ->> 'requiredTotal')::int) AS total,
            coalesce(bool_or((r ->> 'fixedOrder')::boolean), false) AS fixed,
            count(*) FILTER (WHERE untyped) > 0
                OR (p_type IS NOT NULL AND count(*) > 0) AS sure
        FROM matching
    )
    SELECT jsonb_build_object('total', greatest(coalesce(total, 2), a + b,
            CASE WHEN sure THEN 1 ELSE 2 END), 'groupA', a, 'groupB', b, 'fixedOrder', fixed)
    FROM most;
$$;

CREATE FUNCTION business.requirement(p_account text, p_type text, p_wallet text,
    p_amount bigint, p_currency text, p_new boolean, p_file boolean) RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE WHEN a.mode = 'single_owner'
        THEN jsonb_build_object('total', 1, 'groupA', 0, 'groupB', 0, 'fixedOrder', false)
        ELSE business.combine(coalesce((SELECT s.rules FROM business.rule_set s
            WHERE s.account_id = a.id AND s.version = a.rules_version), '[]'), p_type, p_wallet,
            p_amount, p_currency, p_new, p_file) END
    FROM business.account a WHERE a.id = p_account;
$$;

-- Who could count for this order: the persons told that it waits, and what is missing.
CREATE FUNCTION business.eligible(p_order business.orders, OUT parties jsonb, OUT total int,
    OUT a int, OUT b int)
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(jsonb_agg(m.party_id ORDER BY m.party_id), '[]'), count(*)::int,
        (count(*) FILTER (WHERE m.approval_group = 'a'))::int,
        (count(*) FILTER (WHERE m.approval_group = 'b'))::int
    FROM business.member m JOIN business.account c ON c.id = m.account_id
    WHERE m.account_id = (p_order).account_id
        AND (m.party_id <> (p_order).creator_id
            OR (c.mode = 'single_owner' AND m.party_id = ANY (c.owner_ids)))
        AND business.may_approve(m, (p_order).service, (p_order).wallet_id,
            (p_order).amount_minor, (p_order).currency);
$$;

CREATE FUNCTION business.utc(p_at timestamptz) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT to_char(p_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"');
$$;

-- What the module tells about an order.
CREATE FUNCTION business.order_told(p_outcome text, p_order uuid) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('outcome', p_outcome, 'order', o.id, 'account', o.account_id,
        'state', o.state, 'approvals', (business.tally(o.id)).total,
        'requirement', o.requirement, 'eligible', (business.eligible(o)).parties,
        'amount', o.amount_minor, 'currency', o.currency, 'urgent', o.urgent,
        'expires_at', business.utc(o.expires_at))
    FROM business.orders o WHERE o.id = p_order;
$$;

REVOKE INSERT, UPDATE, DELETE ON business.rule_set, business.substitution,
    business.substitution_end, business.option,
    business.orders, business.vote, business.comment FROM business_write;

GRANT EXECUTE ON FUNCTION
    business.requirement(text, text, text, bigint, text, boolean, boolean)
    TO business_write;

-- Changes of rules, substitutes and own values (BUS-015, BUS-016), beside those of users.
ALTER TABLE business.change DROP CONSTRAINT change_kind_check;
ALTER TABLE business.change ADD CONSTRAINT change_kind CHECK (kind IN ('user_add',
    'user_change', 'user_remove', 'rules', 'substitute', 'options'));
-- The confirmation of the proposer, handed to the guard with that of the second person.
ALTER TABLE business.change ADD COLUMN proof jsonb;

ALTER FUNCTION business.fits(text, text, text, jsonb) RENAME TO fits_user;
ALTER FUNCTION business.carry_out(business.change, text) RENAME TO carry_user;

CREATE FUNCTION business.fits(p_account text, p_kind text, p_item text, p_payload jsonb)
RETURNS text LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF p_kind LIKE 'user\_%' THEN
        RETURN business.fits_user(p_account, p_kind, p_item, p_payload);
    END IF;
    IF p_kind = 'substitute' AND (SELECT count(*) FROM business.member m
        WHERE m.account_id = p_account AND m.state = 'active'
        AND m.party_id IN (p_payload ->> 'from', p_payload ->> 'to')) <> 2 THEN
        RETURN 'NOT_FOUND';
    END IF;
    RETURN 'OK';
END $$;

-- Whether the second requirement asks for more than the first in any way.
CREATE FUNCTION business.stricter(p_old jsonb, p_new jsonb) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT (p_new ->> 'total')::int > (p_old ->> 'total')::int
        OR (p_new ->> 'groupA')::int > (p_old ->> 'groupA')::int
        OR (p_new ->> 'groupB')::int > (p_old ->> 'groupB')::int
        OR ((p_new ->> 'fixedOrder')::boolean AND NOT (p_old ->> 'fixedOrder')::boolean);
$$;

CREATE FUNCTION business.carry_out(p_change business.change, p_decider text) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    body jsonb := p_change.payload;
    actor text := coalesce(p_decider, p_change.proposer);
    waiting record;
    next_version integer;
BEGIN
    IF p_change.kind LIKE 'user\_%' THEN
        RETURN business.carry_user(p_change, p_decider);
    END IF;
    IF business.fits(p_change.account_id, p_change.kind, p_change.item, body) <> 'OK' THEN
        RETURN 'NOT_FOUND';
    END IF;
    IF p_change.kind = 'rules' THEN
        SELECT a.rules_version + 1 INTO next_version FROM business.account a
        WHERE a.id = p_change.account_id;
        INSERT INTO business.rule_set (account_id, version, rules, content_hash)
        VALUES (p_change.account_id, next_version, body -> 'rules', p_change.content_hash);
        UPDATE business.account SET rules_version = next_version, changed_by = actor,
            changed_second = NULL, etag = etag + 1 WHERE id = p_change.account_id;
        -- A waiting order keeps its requirement unless the new one is stricter (BUS-021).
        FOR waiting IN SELECT o.id FROM business.orders o
            WHERE o.account_id = p_change.account_id AND o.state IN ('waiting', 'approved')
            AND NOT o.release_started AND business.stricter(o.requirement,
                business.requirement(o.account_id, o.movement_type, o.wallet_id,
                    o.amount_minor, o.currency, o.new_supplier, o.kind = 'file'))
        LOOP
            PERFORM business.return_order(waiting.id, 'order.rules_stricter');
        END LOOP;
        -- Mandates already given that these rules would not allow are named (BUS-023).
        INSERT INTO business.order_notice (account_id, kind, order_ids, party_ids)
        SELECT p_change.account_id, 'mandates', array_agg(o.id::text ORDER BY o.id),
            ARRAY(SELECT m.party_id FROM business.member m
                WHERE m.account_id = p_change.account_id AND m.state = 'active'
                AND m.administer ORDER BY m.party_id)
        FROM business.orders o WHERE o.account_id = p_change.account_id
            AND o.kind = 'mandate' AND o.state IN ('approved', 'executing', 'done')
            AND o.release_started AND coalesce(o.result, '') NOT IN ('failed', 'refused')
            AND business.stricter(o.requirement, business.requirement(o.account_id,
                o.movement_type, o.wallet_id, o.amount_minor, o.currency, o.new_supplier,
                false))
        HAVING count(*) > 0;
    ELSIF p_change.kind = 'technical_user' THEN
        INSERT INTO business.technical_user (id, account_id, party_id, key_fingerprint,
            payment_key_fingerprint, rights, allowed_addresses, state)
        VALUES (p_change.id, p_change.account_id,
            body ->> 'party',
            body ->> 'fingerprint', body ->> 'paymentFingerprint', body -> 'rights',
            ARRAY(SELECT jsonb_array_elements_text(body -> 'addresses')), 'active');
    ELSIF p_change.kind = 'substitute' THEN
        INSERT INTO business.substitution (account_id, from_party, to_party, from_date,
            to_date)
        VALUES (p_change.account_id, body ->> 'from', body ->> 'to',
            (body ->> 'fromDate')::date, (body ->> 'toDate')::date);
    ELSE
        INSERT INTO business.option (account_id, key, value)
        SELECT p_change.account_id, o.key, o.value::bigint
        FROM jsonb_each_text(body -> 'options') AS o
        ON CONFLICT (account_id, key) DO UPDATE SET value = excluded.value;
    END IF;
    UPDATE business.change SET state = 'applied', decider = p_decider WHERE id = p_change.id;
    PERFORM business.note(p_change.account_id, actor, 'change.applied', p_change.id::text,
        p_change.content_hash);
    RETURN 'APPLIED';
END $$;

CREATE FUNCTION business.keep_proof(p_account text, p_change uuid, p_party text,
    p_approval text, p_content text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE business.change SET proof = jsonb_build_object('party', p_party,
        'approval', p_approval, 'content', p_content)
    WHERE id = p_change AND account_id = p_account AND proposer = p_party
        AND state = 'waiting' AND proof IS NULL;
$$;

-- An own value that only tightens applies at once; p_base is the value of the institution.
CREATE FUNCTION business.tighten(p_account text, p_party text, p_values jsonb,
    p_base jsonb) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.account a WHERE a.id = p_account FOR UPDATE;
    -- A value that loosens a protection is a change under BUS-015, never set here.
    IF NOT business.is_admin(p_account, p_party) OR EXISTS (
        SELECT 1 FROM jsonb_each_text(p_values) AS n
        LEFT JOIN business.option v ON v.account_id = p_account AND v.key = n.key
        WHERE (n.key IN ('business.approvalLifetime', 'business.technicalDailyLimit')
                AND n.value::bigint > coalesce(v.value, (p_base ->> n.key)::bigint, 0))
            OR (n.key = 'business.supplierWait'
                AND n.value::bigint < coalesce(v.value, (p_base ->> n.key)::bigint, 0))) THEN
        RETURN false;
    END IF;
    INSERT INTO business.option (account_id, key, value)
    SELECT p_account, n.key, n.value::bigint FROM jsonb_each_text(p_values) AS n
    ON CONFLICT (account_id, key) DO UPDATE SET value = excluded.value;
    PERFORM business.note(p_account, p_party, 'option.set', p_account, NULL);
    RETURN true;
END $$;

-- Who holds both a right on suppliers and one to pay (BUS-025, BUS-116).
CREATE FUNCTION business.pays_alone(p_rights jsonb) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_path_exists(p_rights, '$[*] ? (@.service ==
            "BUSINESS_RIGHT_SERVICE_SUPPLIERS" && (@.actions[*] == "BUSINESS_ACTION_CREATE"
            || @.actions[*] == "BUSINESS_ACTION_APPROVE"))')
        AND jsonb_path_exists(p_rights, '$[*] ? (@.service ==
            "BUSINESS_RIGHT_SERVICE_PAYMENTS" && @.actions[*] == "BUSINESS_ACTION_CREATE")');
$$;

-- What proposed rules would have asked for, and who could release money under them
-- (BUS-025). Proposed users stand in the place of those of the same person.
CREATE FUNCTION business.try_rules(p_account text, p_rules jsonb, p_users jsonb,
    p_currency text) RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH people AS (
        SELECT m.party_id, m.rights FROM business.member m
        WHERE m.account_id = p_account AND m.state = 'active'
            AND NOT EXISTS (SELECT 1 FROM jsonb_array_elements(p_users) AS u
                WHERE u ->> 'partyId' = m.party_id)
        UNION ALL
        SELECT u ->> 'partyId', coalesce(u -> 'rights', '[]')
        FROM jsonb_array_elements(p_users) AS u
    ), past AS (
        SELECT (o.requirement ->> 'total')::int AS was,
            (business.combine(p_rules, o.movement_type, o.wallet_id, o.amount_minor,
                o.currency, o.new_supplier, o.kind = 'file') ->> 'total')::int AS would
        FROM business.orders o WHERE o.account_id = p_account
            AND o.created_at >= transaction_timestamp() - interval '90 days'
    ), edges AS (
        SELECT 1::bigint AS low
        UNION SELECT (r #>> '{amountFrom,minorUnits}')::bigint
            FROM jsonb_array_elements(p_rules) AS r WHERE r -> 'amountFrom' IS NOT NULL
        UNION SELECT nullif((r #>> '{amountTo,minorUnits}')::bigint, 9223372036854775807) + 1
            FROM jsonb_array_elements(p_rules) AS r WHERE r -> 'amountTo' IS NOT NULL
    ), bands AS (
        SELECT e.low, lead(e.low) OVER (ORDER BY e.low) - 1 AS high FROM edges e
        WHERE e.low > 0
    ), kinds AS (
        -- Each type that a rule names, and one that none names: the weakest is shown.
        SELECT ''::text AS type
        UNION SELECT t FROM jsonb_array_elements(p_rules) AS r,
            jsonb_array_elements_text(coalesce(r -> 'paymentTypes', '[]')) AS t
    )
    SELECT jsonb_build_object(
        'moreApprovers', (SELECT count(*) FROM past WHERE would > was),
        'fewerApprovers', (SELECT count(*) FROM past WHERE would < was),
        'bands', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                -- A single owner approves alone, whatever the rules say (BUS-007).
                'smallestPersons', CASE WHEN a.mode = 'single_owner' THEN 1 ELSE
                    1 + (SELECT min((business.combine(p_rules, k.type, w.id,
                    b.low, p_currency, n.fresh, f.file) ->> 'total')::int)
                    FROM unnest(a.wallet_ids) AS w (id), (VALUES (false), (true)) AS n (fresh),
                        (VALUES (false), (true)) AS f (file), kinds k) END,
                'partyIds', (SELECT coalesce(jsonb_agg(p.party_id ORDER BY p.party_id), '[]')
                    FROM people p WHERE EXISTS (SELECT 1
                        FROM jsonb_array_elements(p.rights) AS g
                        WHERE (g -> 'actions' ? 'BUSINESS_ACTION_APPROVE'
                            OR g -> 'actions' ? 'BUSINESS_ACTION_CREATE')
                            AND coalesce((g #>> '{maxAmount,minorUnits}')::bigint >= b.low,
                                true))))
                || CASE WHEN p_currency IS NULL THEN '{}'::jsonb ELSE jsonb_build_object(
                    'amountFrom', jsonb_build_object('currencyCode', p_currency,
                    'minorUnits', b.low::text)) END
                || CASE WHEN p_currency IS NULL OR b.high IS NULL THEN '{}'::jsonb
                    ELSE jsonb_build_object('amountTo', jsonb_build_object('currencyCode',
                    p_currency, 'minorUnits', b.high::text)) END ORDER BY b.low), '[]')
            FROM bands b, business.account a WHERE a.id = p_account),
        -- Who holds both a right on suppliers and one to pay.
        'alonePayers', (SELECT coalesce(jsonb_agg(p.party_id ORDER BY p.party_id), '[]')
            FROM people p
            WHERE business.pays_alone(p.rights)));
$$;

CREATE FUNCTION business.pending(p_account text, p_change uuid) RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('account', c.account_id, 'kind', c.kind,
        'hash', c.content_hash, 'proof', c.proof, 'proposer', c.proposer,
        'waits', c.effective_at IS NOT NULL)
    FROM business.change c WHERE c.id = p_change AND c.state = 'waiting'
        AND (p_account IS NULL OR c.account_id = p_account);
$$;

GRANT EXECUTE ON FUNCTION
    business.keep_proof(text, uuid, text, text, text),
    business.tighten(text, text, jsonb, jsonb),
    business.try_rules(text, jsonb, jsonb, text),
    business.pending(text, uuid)
    TO business_write;
