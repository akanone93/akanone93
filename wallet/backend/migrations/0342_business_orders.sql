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

-- The own values of a company (BUS-016); durations in seconds.
CREATE TABLE business.option (
    account_id text NOT NULL REFERENCES business.account (id),
    key text NOT NULL CHECK (key ~ '^business\.[A-Za-z]{1,60}$'),
    value bigint NOT NULL CHECK (value >= 0),
    cause_id uuid NOT NULL,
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
        AND p_today BETWEEN s.from_date AND s.to_date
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

REVOKE INSERT, UPDATE, DELETE ON business.rule_set, business.substitution, business.option,
    business.orders, business.vote, business.comment FROM business_write;

GRANT EXECUTE ON FUNCTION
    business.requirement(text, text, text, bigint, text, boolean, boolean)
    TO business_write;
