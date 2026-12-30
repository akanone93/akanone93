-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Company accounts, their users and the changes that wait (BUS-001 to BUS-009). The role of
-- the module reads; every change of an account, a user or a change goes through the functions
-- of the next migration, so no statement of the module can write a right, a state or an owner.
SELECT kit.add_module('business');
SELECT kit.add_part('business', '{business}', '{}');

CREATE TABLE business.account (
    id text PRIMARY KEY CHECK (id ~ '^biz_[0-9a-hjkmnp-tv-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    application_id text NOT NULL UNIQUE CHECK (application_id ~ '^app_[0-9a-hjkmnp-tv-z]{26}$'),
    mode text NOT NULL CHECK (mode IN ('single_owner', 'team')),
    state text NOT NULL CHECK (state IN ('active', 'suspended', 'closing', 'closed')),
    suspended_by text CHECK (suspended_by IN ('party', 'staff', 'administrators')),
    region_code text CHECK (region_code ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    wallet_ids text[] NOT NULL DEFAULT '{}',
    owner_ids text[] NOT NULL CHECK (cardinality(owner_ids) BETWEEN 1 AND 100),
    rules_version integer NOT NULL DEFAULT 0 CHECK (rules_version >= 0),
    etag integer NOT NULL DEFAULT 1,
    changed_by text NOT NULL CHECK (changed_by ~ '^(stf_|pty_|system$)'),
    changed_second text CHECK (changed_second ~ '^stf_'),
    cause_id uuid NOT NULL,
    -- What `parties` last told, whatever else holds the account suspended (§3.1).
    party_restricted boolean NOT NULL DEFAULT false,
    CONSTRAINT account_suspension CHECK ((state = 'suspended') = (suspended_by IS NOT NULL))
);
-- One company account for each organisation that is not closed.
CREATE UNIQUE INDEX account_party ON business.account (party_id) WHERE state <> 'closed';
CREATE INDEX account_wallets ON business.account USING gin (wallet_ids);
CREATE INDEX account_state ON business.account (state, id);
CREATE INDEX account_mode ON business.account (mode, id);
CREATE INDEX account_region ON business.account (region_code, id);
SELECT kit.keep('business.account', 'state');

CREATE FUNCTION business.guard_account() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    wallet text;
BEGIN
    -- A wallet belongs to one company: what comes into it is booked for that one.
    IF TG_OP = 'INSERT' OR NEW.wallet_ids <> OLD.wallet_ids THEN
        FOR wallet IN SELECT w FROM unnest(NEW.wallet_ids) AS w ORDER BY w LOOP
            PERFORM pg_advisory_xact_lock(7391, hashtext(wallet));
        END LOOP;
        IF EXISTS (SELECT 1 FROM business.account a WHERE a.wallet_ids && NEW.wallet_ids
            AND a.id <> NEW.id AND a.state <> 'closed') THEN
            RAISE EXCEPTION 'wallet of another company' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'active' THEN
            RAISE EXCEPTION 'account begins active' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id <> OLD.id OR NEW.party_id <> OLD.party_id
        OR NEW.application_id <> OLD.application_id
        OR (NEW.owner_ids <> OLD.owner_ids AND NEW.changed_by <> 'system')
        OR NOT NEW.wallet_ids @> OLD.wallet_ids THEN
        RAISE EXCEPTION 'account identity is fixed' USING ERRCODE = 'WC003';
    END IF;
    -- A restriction of the party outlives every other way back.
    IF NEW.state = 'active' AND OLD.state <> 'active' AND NEW.party_restricted THEN
        NEW.state := 'suspended';
        NEW.suspended_by := 'party';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('active', 'suspended'),
        ('suspended', 'active'), ('active', 'closing'), ('suspended', 'closing'),
        ('closing', 'closed'), ('closing', 'active')) THEN
        RAISE EXCEPTION 'account state' USING ERRCODE = 'WC003';
    END IF;
    -- Back to one owner only by two different persons of the staff (BUS-007).
    IF OLD.mode = 'team' AND NEW.mode = 'single_owner' AND NOT coalesce(
        NEW.changed_by ~ '^stf_' AND NEW.changed_second ~ '^stf_'
        AND NEW.changed_by <> NEW.changed_second, false) THEN
        RAISE EXCEPTION 'mode goes back only by a change of its own' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER account_guard BEFORE INSERT OR UPDATE ON business.account
    FOR EACH ROW EXECUTE FUNCTION business.guard_account();

CREATE TABLE business.member (
    account_id text NOT NULL REFERENCES business.account (id),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    relation_id text CHECK (relation_id ~ '^rel_[0-9a-hjkmnp-tv-z]{26}$'),
    state text NOT NULL
        CHECK (state IN ('invited', 'active', 'suspended', 'removed', 'expired')),
    approval_group text CHECK (approval_group IN ('a', 'b')),
    rights jsonb NOT NULL CHECK (jsonb_typeof(rights) = 'array'),
    administer boolean NOT NULL,
    external boolean NOT NULL,
    invited_until timestamptz,
    changed_by text NOT NULL CHECK (changed_by ~ '^(stf_|pty_|system$)'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (account_id, party_id),
    -- An outside accountant only views and exports (BUS-006).
    CONSTRAINT member_external CHECK (NOT external OR (NOT administer AND NOT jsonb_path_exists(
        rights, '$[*].actions[*] ? (@ == "BUSINESS_ACTION_CREATE" || @ == "BUSINESS_ACTION_APPROVE")'))),
    CONSTRAINT member_invited CHECK (state <> 'invited' OR invited_until IS NOT NULL)
);
CREATE INDEX member_party ON business.member (party_id);
CREATE INDEX member_relation ON business.member (relation_id) WHERE relation_id IS NOT NULL;
CREATE INDEX member_invited_until ON business.member (invited_until) WHERE state = 'invited';
SELECT kit.keep('business.member', 'state');

CREATE FUNCTION business.guard_member() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        -- Only the owners of a new account begin active; everybody else is invited (BUS-005).
        IF NEW.state <> 'invited' AND NOT (NEW.state = 'active' AND EXISTS (
            SELECT 1 FROM business.account a
            WHERE a.id = NEW.account_id AND NEW.party_id = ANY (a.owner_ids))) THEN
            RAISE EXCEPTION 'user begins invited' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.account_id <> OLD.account_id OR NEW.party_id <> OLD.party_id OR (NEW.state <> OLD.state
        AND (OLD.state, NEW.state) NOT IN (('invited', 'active'), ('invited', 'expired'),
            ('invited', 'removed'), ('active', 'suspended'), ('suspended', 'active'),
            ('active', 'removed'), ('suspended', 'removed'), ('removed', 'invited'),
            ('expired', 'invited'))) THEN
        RAISE EXCEPTION 'user state' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'invited' AND NEW.state = 'active'
        AND NOT coalesce(OLD.invited_until > transaction_timestamp(), false) THEN
        RAISE EXCEPTION 'invitation has ended' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER member_guard BEFORE INSERT OR UPDATE ON business.member
    FOR EACH ROW EXECUTE FUNCTION business.guard_member();

CREATE TABLE business.change (
    id uuid PRIMARY KEY,
    account_id text NOT NULL REFERENCES business.account (id),
    kind text NOT NULL CHECK (kind IN ('user_add', 'user_change', 'user_remove')),
    item text NOT NULL CHECK (length(item) <= 100),
    payload jsonb NOT NULL,
    content_hash text NOT NULL CHECK (content_hash ~ '^[0-9a-f]{64}$'),
    proposer text NOT NULL CHECK (proposer ~ '^pty_'),
    decider text CHECK (decider ~ '^pty_'),
    state text NOT NULL CHECK (state IN ('waiting', 'applied', 'refused', 'withdrawn')),
    asked_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    -- Set only where one owner decides alone, who then waits (BUS-015).
    effective_at timestamptz,
    -- Whether the administrators were told that it ended, or that the guard did not take it.
    told_ended boolean NOT NULL DEFAULT false,
    told_untaken boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    CONSTRAINT change_delay CHECK (effective_at >= asked_at + interval '24 hours'),
    -- A second person, or the delay of a single owner.
    CONSTRAINT change_two CHECK (state <> 'applied'
        OR coalesce(decider <> proposer, effective_at IS NOT NULL))
);
CREATE UNIQUE INDEX change_open ON business.change (account_id, item) WHERE state = 'waiting';
CREATE INDEX change_account ON business.change (account_id, asked_at);
CREATE INDEX change_untold ON business.change (id) WHERE state = 'withdrawn' AND NOT told_ended;
CREATE INDEX change_due ON business.change (effective_at)
    WHERE state = 'waiting' AND effective_at IS NOT NULL;
SELECT kit.keep('business.change', 'state');

CREATE FUNCTION business.guard_change() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'waiting' THEN
            RAISE EXCEPTION 'change begins waiting' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    -- The marks of what was told move in every state.
    IF to_jsonb(NEW) - '{told_ended,told_untaken,cause_id}'::text[]
        = to_jsonb(OLD) - '{told_ended,told_untaken,cause_id}'::text[] THEN
        RETURN NEW;
    END IF;
    IF OLD.state <> 'waiting' OR (NEW.id, NEW.account_id, NEW.kind, NEW.item, NEW.payload,
        NEW.content_hash, NEW.proposer, NEW.asked_at) IS DISTINCT FROM
        (OLD.id, OLD.account_id, OLD.kind, OLD.item, OLD.payload,
        OLD.content_hash, OLD.proposer, OLD.asked_at)
        -- The time only falls away: then a second person has to decide.
        OR (NEW.effective_at IS NOT NULL AND NEW.effective_at IS DISTINCT FROM OLD.effective_at)
    THEN
        RAISE EXCEPTION 'change is fixed' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'applied' AND NEW.decider IS NULL
        AND NOT coalesce(NEW.effective_at <= transaction_timestamp(), false) THEN
        RAISE EXCEPTION 'change waits for its time' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER change_guard BEFORE INSERT OR UPDATE ON business.change
    FOR EACH ROW EXECUTE FUNCTION business.guard_change();

-- What must still be done outside the database: relations and sessions.
CREATE TABLE business.task (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    kind text NOT NULL CHECK (kind IN ('end_sessions', 'end_relation', 'sync_relation')),
    account_id text NOT NULL REFERENCES business.account (id),
    party_id text NOT NULL,
    relation_id text,
    done boolean NOT NULL DEFAULT false,
    due_from timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
CREATE INDEX task_open ON business.task (due_from, id) WHERE NOT done;
SELECT kit.keep('business.task', 'state');

-- The record of actions: only added, never changed or removed (BUS-114).
CREATE TABLE business.audit (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id text NOT NULL REFERENCES business.account (id),
    actor text NOT NULL CHECK (actor ~ '^(stf_|pty_|system$)'),
    action text NOT NULL CHECK (action ~ '^[a-z_.]{1,100}$'),
    subject text NOT NULL CHECK (length(subject) <= 100),
    content_hash text CHECK (content_hash ~ '^[0-9a-f]{64}$'),
    at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    cause_id uuid NOT NULL
);
CREATE INDEX audit_account ON business.audit (account_id, at, id);
SELECT kit.keep('business.audit', 'history');

-- The first answer of every key.
CREATE TABLE business.request (
    caller text NOT NULL,
    operation text NOT NULL,
    key text NOT NULL,
    content text NOT NULL,
    answer text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('business.request', 'history');

CREATE FUNCTION business.take_key(
    p_caller text, p_operation text, p_key text, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_row business.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7390, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found_row FROM business.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found_row.key IS NULL THEN 'NEW'
        WHEN found_row.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found_row.answer END;
END $$;

CREATE FUNCTION business.keep_answer(
    p_caller text, p_operation text, p_key text, p_content text, p_answer text
) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO business.request (caller, operation, key, content, answer)
    VALUES (p_caller, p_operation, p_key, p_content, p_answer)
    RETURNING 'DONE';
$$;

REVOKE INSERT, UPDATE, DELETE ON business.account, business.member, business.change,
    business.task, business.audit FROM business_write;
REVOKE INSERT, UPDATE, DELETE ON business.request FROM business_write;
GRANT EXECUTE ON FUNCTION business.take_key(text, text, text, text),
    business.keep_answer(text, text, text, text, text) TO business_write;

-- What the functions of 0341 are made of.

CREATE FUNCTION business.note(p_account text, p_actor text, p_action text, p_subject text,
    p_hash text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO business.audit (account_id, actor, action, subject, content_hash)
    VALUES (p_account, p_actor, p_action, p_subject, p_hash);
$$;

CREATE FUNCTION business.later(p_kind text, p_account text, p_party text, p_relation text)
RETURNS void LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO business.task (kind, account_id, party_id, relation_id)
    VALUES (p_kind, p_account, p_party, p_relation);
$$;

CREATE FUNCTION business.is_admin(p_account text, p_party text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM business.member m WHERE m.account_id = p_account
        AND m.party_id = p_party AND m.state = 'active' AND m.administer);
$$;

-- Whether nobody else would be an active administrator (BUS-009).
CREATE FUNCTION business.is_last_admin(p_account text, p_party text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT business.is_admin(p_account, p_party) AND NOT EXISTS (
        SELECT 1 FROM business.member m WHERE m.account_id = p_account
        AND m.party_id <> p_party AND m.state = 'active' AND m.administer);
$$;

-- A second active approver ends the mode of one owner (BUS-007).
CREATE FUNCTION business.recount(p_account text, p_by text) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE business.account a SET mode = 'team', changed_by = p_by, changed_second = NULL,
        etag = a.etag + 1
    WHERE a.id = p_account AND a.mode = 'single_owner' AND (
        SELECT count(*) FROM business.member m WHERE m.account_id = p_account
        AND m.state = 'active' AND jsonb_path_exists(m.rights,
            '$[*].actions[*] ? (@ == "BUSINESS_ACTION_APPROVE")')) >= 2;
$$;

-- A user who leaves takes the own waiting changes along.
CREATE FUNCTION business.drop_proposals(p_account text, p_party text) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE business.change SET state = 'withdrawn'
    WHERE account_id = p_account AND proposer = p_party AND state = 'waiting';
$$;

-- Who the person is in the company of this organisation. With p_lock the account is held
-- until the transaction ends, so that the answer still holds when the change is made.
CREATE FUNCTION business.member_for(p_org text, p_person text, p_lock boolean) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
BEGIN
    IF p_lock THEN
        SELECT a.* INTO company FROM business.account a
        WHERE a.party_id = p_org AND a.state <> 'closed' FOR UPDATE;
    ELSE
        SELECT a.* INTO company FROM business.account a
        WHERE a.party_id = p_org AND a.state <> 'closed';
    END IF;
    IF company.id IS NULL THEN
        RETURN NULL;
    END IF;
    -- Company software is a user of its own that is nobody else (BUS-101).
    IF EXISTS (SELECT 1 FROM business.technical_user t
        WHERE t.account_id = company.id AND t.party_id = p_person) THEN
        RETURN (SELECT jsonb_build_object('account', company.id,
            'account_state', company.state, 'mode', company.mode, 'owner', false,
            'wallets', to_jsonb(company.wallet_ids), 'state',
            CASE t.state WHEN 'active' THEN 'active' ELSE 'removed' END, 'administer', false,
            'external', false, 'technical', true, 'rights', t.rights)::text
            FROM business.technical_user t
            WHERE t.account_id = company.id AND t.party_id = p_person);
    END IF;
    RETURN (SELECT jsonb_build_object('account', company.id, 'account_state', company.state,
        'mode', company.mode, 'owner', p_person = ANY (company.owner_ids),
        'wallets', to_jsonb(company.wallet_ids), 'state', m.state, 'administer', m.administer,
        'external', m.external, 'technical', false, 'rights', m.rights)::text
        FROM (SELECT 1) AS one LEFT JOIN business.member m
            ON m.account_id = company.id AND m.party_id = p_person);
END $$;

CREATE FUNCTION business.create_account(p_id text, p_party text, p_application text,
    p_region text, p_owners text[], p_rights jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_account text;
BEGIN
    PERFORM pg_advisory_xact_lock(7391, hashtext(p_party));
    SELECT a.id INTO v_account FROM business.account a WHERE a.application_id = p_application;
    IF v_account IS NOT NULL THEN
        RETURN v_account;
    END IF;
    IF EXISTS (SELECT 1 FROM business.account a
        WHERE a.party_id = p_party AND a.state <> 'closed') THEN
        RETURN NULL;
    END IF;
    INSERT INTO business.account (id, party_id, application_id, mode, state, region_code,
        owner_ids, changed_by)
    VALUES (p_id, p_party, p_application,
        CASE WHEN cardinality(p_owners) = 1 THEN 'single_owner' ELSE 'team' END,
        'active', p_region, p_owners, 'system');
    INSERT INTO business.member (account_id, party_id, state, approval_group, rights,
        administer, external, changed_by)
    SELECT p_id, o, 'active', 'a', p_rights, true, false, 'system' FROM unnest(p_owners) AS o;
    PERFORM business.note(p_id, 'system', 'account.created', p_id, NULL);
    RETURN p_id;
END $$;

CREATE FUNCTION business.add_wallet(p_account text, p_wallet text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE business.account SET wallet_ids = ARRAY[p_wallet], etag = etag + 1
    WHERE id = p_account AND wallet_ids = '{}'
        AND p_wallet ~ '^wal_[0-9a-hjkmnp-tv-z]{26}$';
$$;

CREATE FUNCTION business.set_relations(p_account text, p_parties text[], p_relations text[])
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE business.member m SET relation_id = r.relation
    FROM unnest(p_parties, p_relations) AS r (party, relation)
    WHERE m.account_id = p_account AND m.party_id = r.party AND m.relation_id IS NULL;
$$;
