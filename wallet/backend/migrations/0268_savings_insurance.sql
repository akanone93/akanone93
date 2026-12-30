-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Insurance (SAV-060 to 065). A premium is one row for each policy and due date, a payment of
-- an insurer one row for each of its references; a state only follows the diagram.

CREATE TABLE savings.quote (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    quote_ref text NOT NULL UNIQUE,
    holder_party uuid NOT NULL,
    insured_party uuid NOT NULL,
    insurer_code text NOT NULL,
    product_code text NOT NULL,
    insurer_quote_ref text NOT NULL,
    currency text NOT NULL,
    premium bigint NOT NULL CHECK (premium > 0),
    cover bigint NOT NULL CHECK (cover >= 0),
    frequency text NOT NULL CHECK (frequency IN ('daily', 'weekly', 'monthly')),
    cover_from date NOT NULL,
    cover_to date NOT NULL CHECK (cover_to >= cover_from),
    disclosure_version bigint NOT NULL,
    renews boolean NOT NULL,
    expires_at timestamptz NOT NULL
);
SELECT kit.keep('savings.quote', 'history');

CREATE TABLE savings.policy (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    holder_party uuid NOT NULL,
    insured_party uuid NOT NULL,
    insurer_code text NOT NULL,
    product_code text NOT NULL,
    quote_id uuid NOT NULL UNIQUE REFERENCES savings.quote (id),
    insurer_quote_ref text NOT NULL,
    currency text NOT NULL,
    premium bigint NOT NULL CHECK (premium > 0),
    frequency text NOT NULL,
    cover_from date NOT NULL,
    cover_to date NOT NULL,
    disclosure_version bigint NOT NULL,
    renews boolean NOT NULL,
    source_wallet uuid NOT NULL,
    auto_renew boolean NOT NULL DEFAULT false,
    mandate_id uuid,
    mandate_state text CHECK (mandate_state IN ('planned', 'live', 'ending')),
    cancel_asked boolean NOT NULL DEFAULT false,
    free_cancel_until date,
    next_premium_on date,
    told_unpaid date,
    state text NOT NULL DEFAULT 'buying' CHECK (state IN
        ('buying', 'active', 'rejected', 'lapsed', 'cancelled', 'ended')),
    request_key text NOT NULL UNIQUE,
    request_content text NOT NULL,
    CHECK (NOT auto_renew OR (mandate_state IS NOT DISTINCT FROM 'live' AND renews))
);
CREATE INDEX policy_holder ON savings.policy (holder_party, id);
CREATE INDEX policy_open ON savings.policy (id) WHERE state IN ('buying', 'active');
CREATE INDEX policy_ending ON savings.policy (id) WHERE mandate_state = 'ending';
SELECT kit.keep('savings.policy', 'state');

CREATE TABLE savings.premium (
    cause_id uuid NOT NULL,
    policy_id uuid NOT NULL REFERENCES savings.policy (id),
    due_on date NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    state text NOT NULL CHECK (state IN ('open', 'paid', 'unpaid')),
    PRIMARY KEY (policy_id, due_on)
);
SELECT kit.keep('savings.premium', 'state');

CREATE TABLE savings.claim (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    policy_id uuid NOT NULL REFERENCES savings.policy (id),
    event_date date NOT NULL,
    answers_ref uuid NOT NULL,
    photo_refs text NOT NULL,
    state text NOT NULL DEFAULT 'sending' CHECK (state IN ('sending', 'received',
        'information_needed', 'accepted', 'declined', 'paid', 'closed')),
    amount bigint CHECK (amount > 0),
    asked_at timestamptz,
    answer_key text,
    answer_content text,
    request_key text NOT NULL UNIQUE,
    request_content text NOT NULL
);
CREATE INDEX claim_policy ON savings.claim (policy_id, id);
CREATE INDEX claim_open ON savings.claim (id)
    WHERE state IN ('sending', 'received', 'information_needed', 'accepted');
SELECT kit.keep('savings.claim', 'state');

CREATE TABLE savings.insurer_payment (
    cause_id uuid NOT NULL,
    payment_ref text PRIMARY KEY,
    policy_id uuid NOT NULL REFERENCES savings.policy (id),
    claim_id uuid REFERENCES savings.claim (id),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL,
    state text NOT NULL CHECK (state IN ('pay', 'held', 'paid', 'refused'))
);
-- One payment for a claim and one returned premium for a policy pass by themselves.
CREATE UNIQUE INDEX payment_claim ON savings.insurer_payment (claim_id)
    WHERE state <> 'held' AND claim_id IS NOT NULL;
CREATE UNIQUE INDEX payment_refund ON savings.insurer_payment (policy_id)
    WHERE state <> 'held' AND claim_id IS NULL;
CREATE INDEX payment_open ON savings.insurer_payment (payment_ref) WHERE state = 'pay';
SELECT kit.keep('savings.insurer_payment', 'state');

CREATE FUNCTION savings.guard_policy() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.holder_party, NEW.insured_party, NEW.quote_id, NEW.premium, NEW.currency,
        NEW.source_wallet) IS DISTINCT FROM (OLD.holder_party, OLD.insured_party, OLD.quote_id,
        OLD.premium, OLD.currency, OLD.source_wallet)
    THEN
        RAISE EXCEPTION 'what was sold stays' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('buying', 'active'),
        ('buying', 'rejected'), ('active', 'lapsed'), ('active', 'cancelled'),
        ('active', 'ended'))
    THEN
        RAISE EXCEPTION 'a policy follows its states' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER policy_guard BEFORE UPDATE ON savings.policy
    FOR EACH ROW EXECUTE FUNCTION savings.guard_policy();

CREATE FUNCTION savings.guard_claim() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.policy_id <> OLD.policy_id OR NEW.event_date <> OLD.event_date
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('sending', 'received'), ('received', 'information_needed'),
            ('information_needed', 'received'), ('received', 'accepted'),
            ('received', 'declined'), ('accepted', 'paid'), ('information_needed', 'closed')))
    THEN
        RAISE EXCEPTION 'a claim follows its states' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER claim_guard BEFORE UPDATE ON savings.claim
    FOR EACH ROW EXECUTE FUNCTION savings.guard_claim();

CREATE FUNCTION savings.new_quote(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    q savings.quote := jsonb_populate_record(NULL::savings.quote, p);
BEGIN
    INSERT INTO savings.quote (id, quote_ref, holder_party, insured_party, insurer_code,
        product_code, insurer_quote_ref, currency, premium, cover, frequency, cover_from,
        cover_to, disclosure_version, renews, expires_at)
    VALUES (q.id, q.quote_ref, q.holder_party, q.insured_party, q.insurer_code,
        q.product_code, q.insurer_quote_ref, q.currency, q.premium, q.cover, q.frequency,
        q.cover_from, q.cover_to, q.disclosure_version, q.renews, q.expires_at);
    RETURN 'DONE';
END;
$$;

-- The policy of a request: its ID; OTHER, NONE, EXPIRED or USED. Price and cover are those
-- of the quote, never those of the caller.
CREATE FUNCTION savings.new_policy(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    q savings.quote;
    prior savings.policy;
BEGIN
    SELECT x.* INTO q FROM savings.quote AS x WHERE x.quote_ref = p ->> 'quote_ref';
    PERFORM pg_advisory_xact_lock(7328, hashtext(p ->> 'key'));
    SELECT x.* INTO prior FROM savings.policy AS x WHERE x.request_key = p ->> 'key';
    IF prior.id IS NOT NULL THEN
        RETURN CASE WHEN prior.request_content = p ->> 'content'
            THEN prior.id::text ELSE 'OTHER' END;
    END IF;
    IF q.id IS NULL OR q.holder_party <> (p ->> 'holder')::uuid
        OR q.disclosure_version <> (p ->> 'disclosure')::bigint THEN RETURN 'NONE'; END IF;
    IF q.expires_at <= (p ->> 'now')::timestamptz THEN RETURN 'EXPIRED'; END IF;
    INSERT INTO savings.policy (id, holder_party, insured_party, insurer_code, product_code,
        quote_id, insurer_quote_ref, currency, premium, frequency, cover_from, cover_to,
        disclosure_version, renews, source_wallet, request_key, request_content)
    VALUES ((p ->> 'id')::uuid, q.holder_party, q.insured_party, q.insurer_code,
        q.product_code, q.id, q.insurer_quote_ref, q.currency, q.premium, q.frequency,
        q.cover_from, q.cover_to, q.disclosure_version, q.renews, (p ->> 'source')::uuid,
        p ->> 'key', p ->> 'content')
    ON CONFLICT (quote_id) DO NOTHING;
    RETURN CASE WHEN FOUND THEN p ->> 'id' ELSE 'USED' END;
END;
$$;

-- The insurer has confirmed and the first premium is booked.
CREATE FUNCTION savings.activate_policy(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d savings.policy;
BEGIN
    UPDATE savings.policy SET state = 'active', cover_to = (p ->> 'covered_until')::date,
        next_premium_on = (p ->> 'next')::date, free_cancel_until = (p ->> 'free_until')::date
    WHERE id = (p ->> 'id')::uuid AND state = 'buying'
    RETURNING * INTO d;
    IF d.id IS NULL THEN RETURN 'NONE'; END IF;
    INSERT INTO savings.premium (policy_id, due_on, amount, state)
    VALUES (d.id, d.cover_from, d.premium, 'paid');
    RETURN 'DONE';
END;
$$;

-- buying to rejected, or the end of an active policy; renewal ends with it.
CREATE FUNCTION savings.end_policy(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings.policy SET state = p ->> 'to', auto_renew = false,
        next_premium_on = NULL,
        cover_to = CASE WHEN p ->> 'to' = 'cancelled'
            THEN least(cover_to, (p ->> 'today')::date) ELSE cover_to END,
        mandate_state = CASE WHEN mandate_state IS NOT NULL THEN 'ending' END
    WHERE id = (p ->> 'id')::uuid AND state = p ->> 'from';
    RETURN CASE WHEN FOUND THEN 'DONE' ELSE 'NONE' END;
END;
$$;

-- The mandate that the next step hands to movement: its ID, the same until it is ended.
CREATE FUNCTION savings.plan_renewal(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d savings.policy;
BEGIN
    SELECT x.* INTO d FROM savings.policy AS x WHERE x.id = (p ->> 'id')::uuid FOR UPDATE;
    IF d.state NOT IN ('buying', 'active') OR d.cancel_asked OR NOT d.renews THEN
        RETURN 'STATE';
    END IF;
    IF d.mandate_state = 'ending' THEN RETURN 'PENDING'; END IF;
    UPDATE savings.policy SET mandate_id = coalesce(
            CASE WHEN mandate_state IS NOT NULL THEN mandate_id END, gen_random_uuid()),
        mandate_state = coalesce(mandate_state, 'planned')
    WHERE id = d.id RETURNING mandate_id INTO d.mandate_id;
    RETURN d.mandate_id::text;
END;
$$;

CREATE FUNCTION savings.set_renewal(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings.policy SET auto_renew = true, mandate_state = 'live'
    WHERE id = (p ->> 'id')::uuid AND mandate_id = (p ->> 'mandate')::uuid
        AND mandate_state IN ('planned', 'live') AND state IN ('buying', 'active')
        AND NOT cancel_asked;
    RETURN CASE WHEN FOUND THEN 'DONE' ELSE 'STATE' END;
END;
$$;

CREATE FUNCTION savings.end_renewal(p jsonb) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE savings.policy SET auto_renew = false, mandate_state = 'ending'
    WHERE id = (p ->> 'id')::uuid AND mandate_state IS NOT NULL;
    SELECT 'DONE';
$$;

CREATE FUNCTION savings.mandate_gone(p jsonb) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE savings.policy SET mandate_id = NULL, mandate_state = NULL
    WHERE id = (p ->> 'id')::uuid AND mandate_state = 'ending';
    SELECT 'DONE';
$$;

-- The premium of one due date: CLAIMED to be paid now, PAID, or NO.
CREATE FUNCTION savings.claim_premium(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d savings.policy;
    s text;
BEGIN
    SELECT x.* INTO d FROM savings.policy AS x WHERE x.id = (p ->> 'id')::uuid FOR UPDATE;
    SELECT x.state INTO s FROM savings.premium AS x
    WHERE x.policy_id = d.id AND x.due_on = (p ->> 'due')::date;
    IF s = 'paid' THEN RETURN 'PAID'; END IF;
    -- A premium that is already being paid is carried to its end.
    IF s = 'open' THEN RETURN 'CLAIMED'; END IF;
    IF d.state <> 'active' OR d.cancel_asked OR NOT d.auto_renew
        OR d.next_premium_on IS DISTINCT FROM (p ->> 'due')::date THEN RETURN 'NO'; END IF;
    INSERT INTO savings.premium (policy_id, due_on, amount, state)
    VALUES (d.id, (p ->> 'due')::date, d.premium, 'open')
    ON CONFLICT (policy_id, due_on) DO UPDATE SET state = 'open';
    RETURN 'CLAIMED';
END;
$$;

CREATE FUNCTION savings.end_premium(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM savings.policy AS x WHERE x.id = (p ->> 'id')::uuid FOR UPDATE;
    UPDATE savings.premium SET state = CASE WHEN (p ->> 'paid')::boolean
            THEN 'paid' ELSE 'unpaid' END
    WHERE policy_id = (p ->> 'id')::uuid AND due_on = (p ->> 'due')::date AND state = 'open';
    IF NOT FOUND THEN RETURN 'NONE'; END IF;
    IF (p ->> 'paid')::boolean THEN
        UPDATE savings.policy SET
            cover_to = greatest(cover_to, (p ->> 'covered_until')::date),
            next_premium_on = (p ->> 'next')::date
        WHERE id = (p ->> 'id')::uuid AND state = 'active';
    END IF;
    RETURN 'DONE';
END;
$$;

-- A premium that is not paid is announced once for its due date: DONE or NONE.
CREATE FUNCTION savings.note_unpaid(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings.policy SET told_unpaid = (p ->> 'due')::date
    WHERE id = (p ->> 'id')::uuid AND told_unpaid IS DISTINCT FROM (p ->> 'due')::date;
    RETURN CASE WHEN FOUND THEN 'DONE' ELSE 'NONE' END;
END;
$$;

-- Cancelling waits for a premium that is on its way, and stops every later one.
CREATE FUNCTION savings.ask_cancel(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d savings.policy;
BEGIN
    SELECT x.* INTO d FROM savings.policy AS x WHERE x.id = (p ->> 'id')::uuid FOR UPDATE;
    IF d.state = 'cancelled' AND d.cancel_asked THEN RETURN 'AGAIN'; END IF;
    IF d.state = 'buying' OR EXISTS (SELECT FROM savings.premium AS x
        WHERE x.policy_id = d.id AND x.state = 'open') THEN RETURN 'PENDING'; END IF;
    IF d.state <> 'active' THEN RETURN 'STATE'; END IF;
    UPDATE savings.policy SET cancel_asked = true WHERE id = d.id;
    RETURN 'DONE';
END;
$$;

CREATE FUNCTION savings.refuse_cancel(p jsonb) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE savings.policy SET cancel_asked = false
    WHERE id = (p ->> 'id')::uuid AND state = 'active';
    SELECT 'DONE';
$$;

-- The claim of a request: its ID; OTHER or NOT_COVERED.
CREATE FUNCTION savings.new_claim(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d savings.policy;
    prior savings.claim;
    day date := (p ->> 'event')::date;
BEGIN
    SELECT x.* INTO d FROM savings.policy AS x WHERE x.id = (p ->> 'policy')::uuid FOR UPDATE;
    SELECT x.* INTO prior FROM savings.claim AS x WHERE x.request_key = p ->> 'key';
    IF prior.id IS NOT NULL THEN
        RETURN CASE WHEN prior.request_content = p ->> 'content'
            THEN prior.id::text ELSE 'OTHER' END;
    END IF;
    IF d.id IS NULL OR d.holder_party <> (p ->> 'holder')::uuid
        OR d.state NOT IN ('active', 'ended') OR day < d.cover_from OR day > d.cover_to
        OR day > (p ->> 'today')::date THEN RETURN 'NOT_COVERED'; END IF;
    INSERT INTO savings.claim (id, policy_id, event_date, answers_ref, photo_refs,
        request_key, request_content)
    VALUES ((p ->> 'id')::uuid, d.id, day, (p ->> 'answers')::uuid, p ->> 'photos',
        p ->> 'key', p ->> 'content');
    RETURN p ->> 'id';
END;
$$;

-- One step of the diagram, DONE or NONE; the amount is set once.
CREATE FUNCTION savings.move_claim(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings.claim SET state = p ->> 'to',
        amount = coalesce(amount, (p ->> 'amount')::bigint)
    WHERE id = (p ->> 'id')::uuid AND state = p ->> 'from';
    RETURN CASE WHEN FOUND THEN 'DONE' ELSE 'NONE' END;
END;
$$;

CREATE FUNCTION savings.note_enquiry(p jsonb) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE savings.claim SET asked_at = (p ->> 'now')::timestamptz
    WHERE id = (p ->> 'id')::uuid;
    SELECT 'DONE';
$$;

-- The holder's answer, once: DONE, AGAIN, OTHER or STATE.
CREATE FUNCTION savings.answer_claim(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    c savings.claim;
BEGIN
    SELECT x.* INTO c FROM savings.claim AS x WHERE x.id = (p ->> 'id')::uuid FOR UPDATE;
    IF c.answer_key = p ->> 'key' THEN
        RETURN CASE WHEN c.answer_content = p ->> 'content' THEN 'AGAIN' ELSE 'OTHER' END;
    END IF;
    IF c.state <> 'information_needed' THEN RETURN 'STATE'; END IF;
    UPDATE savings.claim SET state = 'received', answers_ref = (p ->> 'answers')::uuid,
        photo_refs = p ->> 'photos', answer_key = p ->> 'key',
        answer_content = p ->> 'content'
    WHERE id = c.id;
    RETURN 'DONE';
END;
$$;

-- A payment that an insurer reports under a reference of its own: PAY, PAID, WAIT while the
-- claim or the cancellation is not yet known, OTHER for a reference with other content, or
-- HELD for staff. The holder is that of the policy.
CREATE FUNCTION savings.note_payment_of_insurer(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d savings.policy;
    c savings.claim;
    old savings.insurer_payment;
    sum bigint := (p ->> 'amount')::bigint;
    good boolean;
BEGIN
    SELECT x.* INTO d FROM savings.policy AS x WHERE x.id = (p ->> 'policy')::uuid FOR UPDATE;
    SELECT x.* INTO old FROM savings.insurer_payment AS x WHERE x.payment_ref = p ->> 'ref';
    IF old.payment_ref IS NOT NULL THEN
        IF (old.policy_id, old.claim_id, old.amount, old.currency) IS DISTINCT FROM
            (d.id, (p ->> 'claim')::uuid, sum, p ->> 'currency') THEN RETURN 'OTHER'; END IF;
        RETURN CASE old.state WHEN 'pay' THEN 'PAY' WHEN 'held' THEN 'HELD' ELSE 'PAID' END;
    END IF;
    IF p ->> 'claim' IS NOT NULL THEN
        SELECT x.* INTO c FROM savings.claim AS x
        WHERE x.id = (p ->> 'claim')::uuid AND x.policy_id = d.id;
        IF c.state IN ('sending', 'received', 'information_needed') THEN RETURN 'WAIT'; END IF;
        good := coalesce(c.state IN ('accepted', 'paid') AND c.amount = sum, false);
    ELSE
        IF d.state IN ('buying', 'active') AND d.cancel_asked THEN RETURN 'WAIT'; END IF;
        good := d.state = 'cancelled' AND sum <= coalesce((SELECT sum(x.amount)
            FROM savings.premium AS x WHERE x.policy_id = d.id AND x.state = 'paid'), 0);
    END IF;
    good := good AND d.currency = p ->> 'currency' AND NOT EXISTS (
        SELECT FROM savings.insurer_payment AS x WHERE x.policy_id = d.id
            AND x.claim_id IS NOT DISTINCT FROM (p ->> 'claim')::uuid AND x.state <> 'held');
    INSERT INTO savings.insurer_payment (payment_ref, policy_id, claim_id, amount, currency,
        state)
    VALUES (p ->> 'ref', d.id, c.id, sum, p ->> 'currency',
        CASE WHEN good THEN 'pay' ELSE 'held' END);
    RETURN CASE WHEN good THEN 'PAY' ELSE 'HELD' END;
END;
$$;

CREATE FUNCTION savings.end_payment(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings.insurer_payment SET state = p ->> 'to'
    WHERE payment_ref = p ->> 'ref' AND state = 'pay' AND p ->> 'to' IN ('paid', 'refused');
    RETURN CASE WHEN FOUND THEN 'DONE' ELSE 'NONE' END;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON savings.quote, savings.policy, savings.premium,
    savings.claim, savings.insurer_payment FROM savings_write;
GRANT EXECUTE ON FUNCTION savings.new_quote(jsonb), savings.new_policy(jsonb),
    savings.activate_policy(jsonb), savings.end_policy(jsonb), savings.plan_renewal(jsonb),
    savings.set_renewal(jsonb), savings.end_renewal(jsonb), savings.mandate_gone(jsonb),
    savings.claim_premium(jsonb), savings.end_premium(jsonb), savings.note_unpaid(jsonb),
    savings.ask_cancel(jsonb), savings.refuse_cancel(jsonb), savings.new_claim(jsonb),
    savings.move_claim(jsonb), savings.note_enquiry(jsonb), savings.answer_claim(jsonb),
    savings.note_payment_of_insurer(jsonb), savings.end_payment(jsonb) TO savings_write;
