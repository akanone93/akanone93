-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Partners (MKT-001 to MKT-006) and the first answer of every key. A state machine and the
-- rule of two staff members stand here, whoever writes (MKT-002, MKT-020).
SELECT kit.add_module('market');
SELECT kit.add_part('market', '{market}', '{}');

CREATE TABLE market.partner (
    id text PRIMARY KEY CHECK (id ~ '^ptn_[0-9a-hjkmnp-tv-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    state text NOT NULL
        CHECK (state IN ('applied', 'checking', 'approved', 'active', 'suspended', 'ended')),
    contract_ref text NOT NULL CHECK (contract_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    dpa_ref text NOT NULL CHECK (dpa_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    incident_contacts_ref text NOT NULL
        CHECK (incident_contacts_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    bank_account_ref text NOT NULL CHECK (bank_account_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    complaint_channel_ref text CHECK (complaint_channel_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    opening_hours text NOT NULL DEFAULT '[]' CHECK (length(opening_hours) <= 2000),
    shop_id text CHECK (shop_id ~ '^sto_[0-9a-hjkmnp-tv-z]{26}$'),
    currency text CHECK (currency ~ '^[A-Z]{3}$'),
    limit_payment bigint CHECK (limit_payment > 0),
    limit_day bigint CHECK (limit_day > 0),
    limit_mandate bigint CHECK (limit_mandate > 0),
    fee_code text CHECK (fee_code ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    reviewed_at timestamptz,
    next_review timestamptz,
    approved_by text CHECK (approved_by ~ '^stf_'),
    approved_second text CHECK (approved_second ~ '^stf_'),
    changed_by text NOT NULL CHECK (changed_by ~ '^(stf_|pty_|system$)'),
    changed_second text CHECK (changed_second ~ '^stf_'),
    stoppers text[] NOT NULL DEFAULT '{}',
    reason_code text NOT NULL CHECK (reason_code ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    applied_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    cause_id uuid NOT NULL,
    CONSTRAINT partner_two CHECK (state NOT IN ('approved', 'active', 'suspended')
        OR (approved_by IS NOT NULL AND approved_second IS NOT NULL
            AND approved_by <> approved_second)),
    CONSTRAINT partner_review CHECK (state NOT IN ('active', 'suspended')
        OR (reviewed_at IS NOT NULL AND next_review IS NOT NULL)),
    CONSTRAINT partner_limits CHECK (num_nonnulls(currency, limit_payment, limit_day,
        limit_mandate) IN (0, 4))
);
-- One partner that is not ended for each organisation, also for two applications at once.
CREATE UNIQUE INDEX partner_open ON market.partner (party_id) WHERE state <> 'ended';
CREATE INDEX partner_party ON market.partner (party_id);
CREATE INDEX partner_state ON market.partner (state, next_review);
SELECT kit.keep('market.partner', 'state');

CREATE FUNCTION market.two_staff(p_first text, p_second text) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(p_first ~ '^stf_' AND p_second ~ '^stf_' AND p_first <> p_second, false);
$$;
GRANT EXECUTE ON FUNCTION market.two_staff(text, text) TO market_write;

CREATE FUNCTION market.guard_partner() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    two boolean;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'applied' OR num_nonnulls(NEW.approved_by, NEW.approved_second,
            NEW.next_review, NEW.reviewed_at, NEW.limit_payment, NEW.fee_code, NEW.shop_id) > 0
        THEN
            RAISE EXCEPTION 'a partner begins as an application' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    two := market.two_staff(NEW.changed_by, NEW.changed_second);
    IF OLD.state = 'ended' OR NEW.id <> OLD.id OR NEW.party_id <> OLD.party_id
        OR NEW.applied_at <> OLD.applied_at THEN
        RAISE EXCEPTION 'the partner cannot change this way' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('applied', 'checking'),
        ('applied', 'ended'), ('checking', 'approved'), ('checking', 'ended'),
        ('approved', 'active'), ('approved', 'ended'), ('active', 'suspended'),
        ('suspended', 'active'), ('active', 'ended'), ('suspended', 'ended')) THEN
        RAISE EXCEPTION 'no such step of a partner' USING ERRCODE = 'WC003';
    END IF;
    IF ((NEW.state = 'approved' AND OLD.state <> 'approved')
        OR (NEW.approved_by, NEW.approved_second, NEW.next_review, NEW.reviewed_at,
                NEW.currency, NEW.limit_payment, NEW.limit_day, NEW.limit_mandate, NEW.fee_code)
            IS DISTINCT FROM (OLD.approved_by, OLD.approved_second, OLD.next_review,
                OLD.reviewed_at, OLD.currency, OLD.limit_payment, OLD.limit_day,
                OLD.limit_mandate, OLD.fee_code)) AND NOT two THEN
        RAISE EXCEPTION 'needs two staff members' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'suspended' AND NEW.state = 'active' THEN
        IF NOT two OR NEW.changed_by = ANY (OLD.stoppers)
            OR NEW.changed_second = ANY (OLD.stoppers) THEN
            RAISE EXCEPTION 'a restart needs two others' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state = 'suspended' AND NOT NEW.stoppers @> OLD.stoppers THEN
        RAISE EXCEPTION 'who stopped stays' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'suspended' AND cardinality(NEW.stoppers) = 0 THEN
        RAISE EXCEPTION 'a stop names who stopped' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON market.partner
    FOR EACH ROW EXECUTE FUNCTION market.guard_partner();
ALTER TABLE market.partner ENABLE ALWAYS TRIGGER guard;

-- The first answer of every key: the request as its hash, so that no text of it is kept.
CREATE TABLE market.request (
    caller text NOT NULL CHECK (length(caller) BETWEEN 1 AND 200),
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key text NOT NULL CHECK (key ~ '^[0-9a-f-]{36}$'),
    content text NOT NULL CHECK (content ~ '^[0-9a-f]{64}$'),
    -- IDs, codes, states, amounts, times and addresses of mini apps.
    answer text NOT NULL CHECK (answer ~ '^[A-Za-z0-9_.:/+{}\[\]",=~-]+$'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('market.request', 'history');

-- Nobody else uses this key until the end of the transaction. Answers NEW, SAME with the first
-- answer, or KEY_REUSED.
CREATE FUNCTION market.take_key(
    p_caller text, p_operation text, p_key text, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found market.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7380, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM market.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;

CREATE FUNCTION market.keep_answer(
    p_caller text, p_operation text, p_key text, p_content text, p_answer text
) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO market.request (caller, operation, key, content, answer)
    VALUES (p_caller, p_operation, p_key, p_content, p_answer)
    RETURNING 'DONE';
$$;

REVOKE INSERT, UPDATE, DELETE ON market.request FROM market_write;
GRANT EXECUTE ON FUNCTION market.take_key(text, text, text, text),
    market.keep_answer(text, text, text, text, text)
    TO market_write;

CREATE FUNCTION market.lock_partner(p_id text)
RETURNS TABLE (party_id text, state text, stoppers text[], overdue boolean)
LANGUAGE sql VOLATILE AS $$
SELECT p.party_id, p.state, p.stoppers,
    coalesce(p.next_review <= transaction_timestamp(), false)
FROM market.partner AS p WHERE p.id = p_id FOR UPDATE
$$;
GRANT EXECUTE ON FUNCTION market.lock_partner(text) TO market_write;

CREATE FUNCTION market.partner_of_party(p_party text)
RETURNS TABLE (id text, state text)
LANGUAGE sql VOLATILE AS $$
SELECT p.id, p.state FROM market.partner AS p
WHERE p.party_id = p_party AND p.state <> 'ended' FOR UPDATE
$$;
GRANT EXECUTE ON FUNCTION market.partner_of_party(text) TO market_write;

CREATE FUNCTION market.destination(p_id text)
RETURNS TABLE (state text, shop_id text)
LANGUAGE sql VOLATILE AS $$
SELECT p.state, p.shop_id FROM market.partner AS p WHERE p.id = p_id FOR SHARE
$$;
GRANT EXECUTE ON FUNCTION market.destination(text) TO market_write;

CREATE FUNCTION market.suspend_overdue(p_grace bigint, p_limit bigint)
RETURNS TABLE (id text)
LANGUAGE sql VOLATILE AS $$
WITH due AS MATERIALIZED (SELECT p.id FROM market.partner AS p
    WHERE p.state = 'active'
        AND p.next_review + make_interval(days => (p_grace::bigint)::integer) < transaction_timestamp()
    ORDER BY p.id LIMIT p_limit FOR UPDATE)
UPDATE market.partner AS p SET state = 'suspended', changed_by = 'system', changed_second = NULL,
    reason_code = 'review_overdue', stoppers = '{system}'
FROM due WHERE p.id = due.id RETURNING p.id
$$;
GRANT EXECUTE ON FUNCTION market.suspend_overdue(bigint, bigint) TO market_write;
