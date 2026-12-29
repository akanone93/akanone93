-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Savings groups: founding, rules with a version, acceptance, the drawn order and votes.
-- The module role reads; every change goes through a function that holds the rules.

CREATE TABLE savings."group" (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('rotating', 'shared', 'mutual_aid')),
    wallet_id uuid,
    name_ref uuid NOT NULL,
    currency text NOT NULL,
    rules_version integer NOT NULL DEFAULT 0,
    rules jsonb,
    seed bytea CHECK (octet_length(seed) = 32),
    seed_commitment bytea,
    state text NOT NULL DEFAULT 'forming'
        CHECK (state IN ('forming', 'active', 'closing', 'closed', 'cancelled')),
    frozen boolean NOT NULL DEFAULT false,
    request_key text NOT NULL UNIQUE,
    request_content text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    started_at timestamptz,
    CHECK (seed_commitment IS NOT DISTINCT FROM sha256(seed))
);
CREATE INDEX group_open ON savings."group" (id) WHERE state IN ('forming', 'active', 'closing');
SELECT kit.keep('savings."group"', 'state');

CREATE TABLE savings.member (
    cause_id uuid NOT NULL,
    group_id uuid NOT NULL REFERENCES savings."group",
    party_id uuid NOT NULL,
    role text NOT NULL CHECK (role IN ('chair', 'treasurer', 'member')),
    offered_role text CHECK (offered_role IN ('chair', 'treasurer')),
    draw_number bytea CHECK (octet_length(draw_number) = 32),
    position integer,
    accepted_rules_version integer,
    role_since timestamptz NOT NULL DEFAULT transaction_timestamp(),
    invited_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    nominee uuid,
    held bigint NOT NULL DEFAULT 0 CHECK (held >= 0),
    state text NOT NULL DEFAULT 'invited' CHECK (state IN ('invited', 'accepted', 'declined',
        'active', 'leaving', 'left', 'expelled', 'deceased')),
    PRIMARY KEY (group_id, party_id)
);
-- One chair and one treasurer, and as the key is the person, never both in one person.
CREATE UNIQUE INDEX member_officer ON savings.member (group_id, role)
    WHERE role <> 'member' AND state IN ('invited', 'accepted', 'active', 'leaving');
CREATE INDEX member_party ON savings.member (party_id, group_id);
SELECT kit.keep('savings.member', 'state');

CREATE TABLE savings.vote (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    group_id uuid NOT NULL REFERENCES savings."group",
    subject text NOT NULL
        CHECK (subject IN ('rules', 'expulsion', 'admission', 'close', 'continue')),
    party_id uuid,
    rules jsonb,
    needed integer NOT NULL CHECK (needed > 0),
    deadline timestamptz NOT NULL DEFAULT transaction_timestamp() + interval '7 days',
    passed boolean,
    request_key text NOT NULL UNIQUE
);
CREATE INDEX vote_group ON savings.vote (group_id, id);
SELECT kit.keep('savings.vote', 'state');

CREATE TABLE savings.ballot (
    cause_id uuid NOT NULL,
    vote_id uuid NOT NULL REFERENCES savings.vote,
    party_id uuid NOT NULL,
    yes boolean NOT NULL,
    approval_id text NOT NULL UNIQUE,
    PRIMARY KEY (vote_id, party_id)
);
SELECT kit.keep('savings.ballot', 'history');

REVOKE INSERT, UPDATE, DELETE ON savings."group", savings.member, savings.vote,
    savings.ballot FROM savings_write;

-- What was drawn or fixed stays: the seed after the start, a number, a position, a wallet.
CREATE FUNCTION savings.guard_group() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state IN ('closed', 'cancelled')
        OR (NEW.kind, NEW.currency) IS DISTINCT FROM (OLD.kind, OLD.currency)
        OR (OLD.wallet_id IS NOT NULL AND NEW.wallet_id IS DISTINCT FROM OLD.wallet_id)
        OR (OLD.state <> 'forming' AND NEW.seed IS DISTINCT FROM OLD.seed)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('forming', 'active'),
            ('forming', 'cancelled'), ('active', 'closing'), ('closing', 'closed'),
            ('closing', 'active')))
    THEN
        RAISE EXCEPTION 'a group follows its states' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER group_guard BEFORE UPDATE ON savings."group"
    FOR EACH ROW EXECUTE FUNCTION savings.guard_group();

CREATE FUNCTION savings.guard_member() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state IN ('left', 'expelled', 'deceased') AND NEW.state <> OLD.state THEN
        RAISE EXCEPTION 'who is gone stays gone' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state IN ('active', 'leaving')
        AND (NEW.position, NEW.draw_number) IS DISTINCT FROM (OLD.position, OLD.draw_number)
        AND OLD.position IS NOT NULL
    THEN
        RAISE EXCEPTION 'the order of rotation stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER member_guard BEFORE UPDATE ON savings.member
    FOR EACH ROW EXECUTE FUNCTION savings.guard_member();

-- HMAC-SHA-256 (RFC 2104) for a key of at most one block.
CREATE FUNCTION savings.hmac256(k bytea, m bytea) RETURNS bytea
LANGUAGE plpgsql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    inner_key bytea := decode(repeat('36', 64), 'hex');
    outer_key bytea := decode(repeat('5c', 64), 'hex');
BEGIN
    FOR i IN 0..length(k) - 1 LOOP
        inner_key := set_byte(inner_key, i, get_byte(k, i) # 54);
        outer_key := set_byte(outer_key, i, get_byte(k, i) # 92);
    END LOOP;
    RETURN sha256(outer_key || sha256(inner_key || m));
END;
$$;

CREATE FUNCTION savings.new_group(
    p_id uuid, p_kind text, p_name uuid, p_currency text, p_founder uuid, p_key text,
    p_content text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    earlier savings."group";
BEGIN
    INSERT INTO savings."group" (id, kind, name_ref, currency, request_key, request_content)
    VALUES (p_id, p_kind, p_name, p_currency, p_key, p_content)
    ON CONFLICT (request_key) DO NOTHING;
    IF FOUND THEN
        INSERT INTO savings.member (group_id, party_id, role) VALUES (p_id, p_founder, 'chair');
        RETURN p_id::text;
    END IF;
    SELECT g.* INTO earlier FROM savings."group" AS g WHERE g.request_key = p_key;
    RETURN CASE WHEN earlier.request_content = p_content THEN earlier.id::text
        ELSE 'KEY_REUSED' END;
END;
$$;

CREATE FUNCTION savings.set_group_wallet(p_id uuid, p_wallet uuid) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE savings."group" SET wallet_id = p_wallet WHERE id = p_id AND wallet_id IS NULL;
    SELECT 'OK';
$$;

-- Whether every field of the rules is there and in bounds (SAV-040).
CREATE FUNCTION savings.rules_fit(p jsonb, p_currency text, p_today date) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(
        p -> 'contribution' ->> 'currencyCode' = p_currency
        AND (p -> 'contribution' ->> 'minorUnits')::bigint BETWEEN 1 AND 1000000000000
        AND coalesce(p -> 'lateFee' ->> 'currencyCode', p_currency) = p_currency
        AND coalesce((p -> 'lateFee' ->> 'minorUnits')::bigint, 0) BETWEEN 0 AND 1000000000000
        AND p ->> 'period' IN ('SAVINGS_RULE_PERIOD_DAILY', 'SAVINGS_RULE_PERIOD_WEEKLY',
            'SAVINGS_RULE_PERIOD_MONTHLY')
        AND p ->> 'order' IN ('SAVINGS_PAYOUT_ORDER_FIXED', 'SAVINGS_PAYOUT_ORDER_AGREED',
            'SAVINGS_PAYOUT_ORDER_DRAWN')
        AND (p ->> 'startDate')::date >= p_today
        AND ((p ->> 'endDate') IS NULL OR (p ->> 'endDate')::date > (p ->> 'startDate')::date)
        AND coalesce((p ->> 'graceDays')::int, 0) BETWEEN 0 AND 30
        AND (p ->> 'payoutApprovals')::int BETWEEN 1 AND 100
        AND (p ->> 'votesNeeded')::int BETWEEN 1 AND 100
        AND coalesce((p -> 'leavingShare' ->> 'value')::bigint, 0) BETWEEN 0 AND 1000000,
        false)
$$;

-- A change before the start discards every acceptance and draws a new secret (SAV-041).
CREATE FUNCTION savings.propose_rules(
    p_group uuid, p_actor uuid, p_rules jsonb, p_seed bytea, p_today text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    g savings."group";
    m savings.member;
BEGIN
    SELECT x.* INTO g FROM savings."group" AS x WHERE x.id = p_group FOR UPDATE;
    SELECT x.* INTO m FROM savings.member AS x
    WHERE x.group_id = p_group AND x.party_id = p_actor;
    IF g.id IS NULL OR m.party_id IS NULL THEN RETURN 'NOT_FOUND'; END IF;
    IF m.role <> 'chair' THEN RETURN 'NOT_ALLOWED'; END IF;
    IF g.state <> 'forming' THEN RETURN 'STATE'; END IF;
    IF NOT savings.rules_fit(p_rules, g.currency, p_today::date) THEN RETURN 'RULES'; END IF;
    UPDATE savings."group" SET rules = p_rules, rules_version = rules_version + 1,
        seed = p_seed, seed_commitment = sha256(p_seed)
    WHERE id = p_group;
    UPDATE savings.member SET state = 'invited', accepted_rules_version = NULL,
        draw_number = NULL, invited_at = invited_at
    WHERE group_id = p_group AND state = 'accepted';
    RETURN 'OK';
END;
$$;

CREATE FUNCTION savings.invite(
    p_group uuid, p_actor uuid, p_party uuid, p_role text, p_max bigint, p_approved boolean
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    g savings."group";
    m savings.member;
    invited savings.member;
    seats integer;
BEGIN
    SELECT x.* INTO g FROM savings."group" AS x WHERE x.id = p_group FOR UPDATE;
    SELECT x.* INTO m FROM savings.member AS x
    WHERE x.group_id = p_group AND x.party_id = p_actor
        AND x.state IN ('invited', 'accepted', 'active');
    IF g.id IS NULL OR m.party_id IS NULL THEN RETURN 'NOT_FOUND'; END IF;
    -- The chair invites; where there is no chair any more, another officer or member does.
    IF m.role <> 'chair' AND (g.state = 'forming' OR m.state <> 'active' OR EXISTS (
        SELECT FROM savings.member AS c WHERE c.group_id = p_group AND c.role = 'chair'
            AND c.state = 'active')) THEN
        RETURN 'NOT_ALLOWED';
    END IF;
    IF g.state NOT IN ('forming', 'active') THEN RETURN 'STATE'; END IF;
    IF NOT p_approved AND (g.state = 'active' OR EXISTS (SELECT FROM savings.member AS o
        WHERE o.group_id = p_group AND o.party_id <> p_actor AND o.state = 'accepted')) THEN
        RETURN 'APPROVAL';
    END IF;
    SELECT count(*) INTO seats FROM savings.member AS s WHERE s.group_id = p_group
        AND s.state IN ('invited', 'accepted', 'active', 'leaving');
    IF p_role <> 'member' AND EXISTS (SELECT FROM savings.member AS o
        WHERE o.group_id = p_group AND (o.role = p_role OR o.offered_role = p_role)
            AND o.party_id <> p_party AND o.state IN ('invited', 'accepted', 'active', 'leaving'))
    THEN
        RETURN 'RULES';
    END IF;
    SELECT x.* INTO invited FROM savings.member AS x
    WHERE x.group_id = p_group AND x.party_id = p_party;
    IF invited.party_id IS NULL THEN
        IF seats >= p_max THEN RETURN 'RULES'; END IF;
        INSERT INTO savings.member (group_id, party_id, role, offered_role)
        VALUES (p_group, p_party,
            CASE WHEN g.state = 'forming' THEN p_role ELSE 'member' END,
            CASE WHEN g.state = 'active' THEN nullif(p_role, 'member') END);
    ELSIF invited.state = 'active' AND invited.role = 'member' AND p_role <> 'member' THEN
        -- A member is offered a free office; a vote gives it.
        UPDATE savings.member SET offered_role = p_role
        WHERE group_id = p_group AND party_id = p_party;
    ELSIF invited.state = 'declined' THEN
        IF seats >= p_max THEN RETURN 'RULES'; END IF;
        UPDATE savings.member SET state = 'invited', invited_at = transaction_timestamp(),
            role = CASE WHEN g.state = 'forming' THEN p_role ELSE 'member' END
        WHERE group_id = p_group AND party_id = p_party;
    ELSE
        RETURN 'STATE';
    END IF;
    RETURN 'OK';
END;
$$;

-- The group starts when everybody invited has accepted the same rules (SAV-041). A drawn
-- order follows the secret of the module and one number of each member (SAV-043).
CREATE FUNCTION savings.try_start(p_group uuid) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    g savings."group";
    all_numbers bytea;
BEGIN
    SELECT x.* INTO g FROM savings."group" AS x WHERE x.id = p_group;
    IF g.state <> 'forming' OR EXISTS (SELECT FROM savings.member AS m
            WHERE m.group_id = p_group AND m.state = 'invited')
        OR (SELECT count(*) FROM savings.member AS m
            WHERE m.group_id = p_group AND m.state = 'accepted') < 2
        OR (SELECT count(*) FROM savings.member AS m WHERE m.group_id = p_group
            AND m.state = 'accepted' AND m.role <> 'member') <> 2
    THEN
        RETURN false;
    END IF;
    SELECT string_agg(m.draw_number, ''::bytea ORDER BY m.party_id) INTO all_numbers
    FROM savings.member AS m WHERE m.group_id = p_group AND m.state = 'accepted';
    WITH placed AS (
        SELECT m.party_id, row_number() OVER (ORDER BY
            CASE WHEN g.rules ->> 'order' = 'SAVINGS_PAYOUT_ORDER_DRAWN'
                THEN savings.hmac256(g.seed, uuid_send(m.party_id) || all_numbers) END,
            m.invited_at, m.party_id) AS place
        FROM savings.member AS m WHERE m.group_id = p_group AND m.state = 'accepted'
    )
    UPDATE savings.member AS m SET state = 'active', position = placed.place,
        role_since = transaction_timestamp()
    FROM placed WHERE m.group_id = p_group AND m.party_id = placed.party_id;
    UPDATE savings."group" SET state = 'active', started_at = transaction_timestamp()
    WHERE id = p_group;
    RETURN true;
END;
$$;

CREATE FUNCTION savings.accept(
    p_group uuid, p_actor uuid, p_version bigint, p_draw bytea
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    g savings."group";
    m savings.member;
BEGIN
    SELECT x.* INTO g FROM savings."group" AS x WHERE x.id = p_group FOR UPDATE;
    SELECT x.* INTO m FROM savings.member AS x
    WHERE x.group_id = p_group AND x.party_id = p_actor;
    IF g.id IS NULL OR m.party_id IS NULL THEN RETURN 'NOT_FOUND'; END IF;
    IF g.state NOT IN ('forming', 'active') OR m.state <> 'invited' OR g.rules IS NULL
        OR p_version <> g.rules_version THEN
        RETURN 'STATE';
    END IF;
    UPDATE savings.member SET state = 'accepted', accepted_rules_version = g.rules_version,
        draw_number = p_draw
    WHERE group_id = p_group AND party_id = p_actor;
    PERFORM savings.try_start(p_group);
    RETURN 'OK';
END;
$$;

CREATE FUNCTION savings.cancel_group(p_group uuid, p_actor uuid, p_approved boolean)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    g savings."group";
    m savings.member;
BEGIN
    SELECT x.* INTO g FROM savings."group" AS x WHERE x.id = p_group FOR UPDATE;
    SELECT x.* INTO m FROM savings.member AS x
    WHERE x.group_id = p_group AND x.party_id = p_actor;
    IF g.id IS NULL OR m.party_id IS NULL THEN RETURN 'NOT_FOUND'; END IF;
    IF m.role <> 'chair' THEN RETURN 'NOT_ALLOWED'; END IF;
    IF g.state = 'cancelled' THEN RETURN 'CANCELLED'; END IF;
    IF g.state <> 'forming' THEN RETURN 'STATE'; END IF;
    IF NOT p_approved AND EXISTS (SELECT FROM savings.member AS o
        WHERE o.group_id = p_group AND o.party_id <> p_actor AND o.state = 'accepted') THEN
        RETURN 'APPROVAL';
    END IF;
    UPDATE savings."group" SET state = 'cancelled' WHERE id = p_group;
    RETURN 'OK';
END;
$$;

-- The group as its members see it, in the words of the interface. The secret of the draw
-- and the numbers show only once the order is drawn.
CREATE FUNCTION savings.group_view(p_group uuid) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'id', g.id, 'kind', 'SAVINGS_GROUP_KIND_' || upper(g.kind), 'walletId', g.wallet_id,
        'nameRef', g.name_ref, 'rulesVersion', g.rules_version, 'rules', g.rules,
        'seedCommitment', encode(g.seed_commitment, 'hex'),
        'seed', CASE WHEN g.started_at IS NOT NULL THEN encode(g.seed, 'hex') END,
        'state', 'SAVINGS_GROUP_STATE_' || upper(g.state), 'frozen', g.frozen,
        'currency', g.currency,
        'members', (SELECT jsonb_agg(jsonb_build_object(
                'partyId', m.party_id, 'role', 'SAVINGS_ROLE_' || upper(m.role),
                'state', 'SAVINGS_MEMBER_STATE_' || upper(m.state), 'position', m.position,
                'acceptedRulesVersion', m.accepted_rules_version,
                'drawNumber', CASE WHEN g.started_at IS NOT NULL
                    THEN encode(m.draw_number, 'hex') END,
                'roleSince', to_char(m.role_since AT TIME ZONE 'UTC',
                    'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'))
                ORDER BY m.invited_at, m.party_id)
            FROM savings.member AS m WHERE m.group_id = g.id)))::text
    FROM savings."group" AS g WHERE g.id = p_group
$$;

CREATE FUNCTION savings.vote_view(p_vote uuid) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'id', v.id, 'groupId', v.group_id,
        'subject', 'SAVINGS_VOTE_SUBJECT_' || upper(v.subject), 'needed', v.needed,
        'yes', (SELECT count(*) FROM savings.ballot AS b WHERE b.vote_id = v.id AND b.yes),
        'no', (SELECT count(*) FROM savings.ballot AS b WHERE b.vote_id = v.id AND NOT b.yes),
        'deadline', to_char(v.deadline AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
        'passed', v.passed))::text
    FROM savings.vote AS v WHERE v.id = p_vote
$$;

-- Who may vote: the active members, without the one who is to be expelled.
CREATE FUNCTION savings.voters(p_group uuid, p_subject text, p_party uuid)
RETURNS SETOF uuid
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT m.party_id FROM savings.member AS m
    WHERE m.group_id = p_group AND m.state = 'active'
        AND (p_subject <> 'expulsion' OR m.party_id <> p_party)
$$;

CREATE FUNCTION savings.open_vote(
    p_id uuid, p_group uuid, p_actor uuid, p_subject text, p_party uuid, p_rules jsonb,
    p_key text, p_today text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    g savings."group";
    voters integer;
BEGIN
    SELECT x.* INTO g FROM savings."group" AS x WHERE x.id = p_group FOR UPDATE;
    IF g.id IS NULL OR NOT EXISTS (SELECT FROM savings.member AS m
        WHERE m.group_id = p_group AND m.party_id = p_actor) THEN
        RETURN 'NOT_FOUND';
    END IF;
    IF NOT EXISTS (SELECT FROM savings.member AS m WHERE m.group_id = p_group
        AND m.party_id = p_actor AND m.state = 'active') THEN
        RETURN 'NOT_ALLOWED';
    END IF;
    IF g.state <> (CASE p_subject WHEN 'continue' THEN 'closing' ELSE 'active' END) THEN
        RETURN 'STATE';
    END IF;
    IF p_subject = 'rules' THEN
        IF EXISTS (SELECT FROM savings.group_request AS r
            WHERE r.group_id = p_group AND r.state IN ('approving', 'executing')) THEN
            RETURN 'RUNNING';
        END IF;
        -- The order is drawn once; the dates of what has started stay.
        IF p_rules IS NULL
            OR NOT savings.rules_fit(p_rules, g.currency, (g.rules ->> 'startDate')::date)
            OR p_rules ->> 'order' <> g.rules ->> 'order'
            OR p_rules ->> 'startDate' <> g.rules ->> 'startDate'
            OR p_rules ->> 'period' <> g.rules ->> 'period' THEN
            RETURN 'RULES';
        END IF;
    END IF;
    IF p_subject IN ('expulsion', 'admission') AND NOT EXISTS (SELECT FROM savings.member AS m
        WHERE m.group_id = p_group AND m.party_id = p_party
            AND CASE p_subject WHEN 'expulsion' THEN m.state = 'active'
                ELSE m.state = 'accepted' OR (m.state = 'active' AND m.offered_role IS NOT NULL)
                END) THEN
        RETURN 'STATE';
    END IF;
    IF EXISTS (SELECT FROM savings.vote AS v WHERE v.group_id = p_group
        AND v.subject = p_subject AND v.party_id IS NOT DISTINCT FROM p_party
        AND v.passed IS NULL AND v.deadline > transaction_timestamp()) THEN
        RETURN 'STATE';
    END IF;
    SELECT count(*) INTO voters FROM savings.voters(p_group, p_subject, p_party);
    -- The number of the rules, never less than the majority.
    INSERT INTO savings.vote (id, group_id, subject, party_id, rules, needed, request_key)
    VALUES (p_id, p_group, p_subject, p_party, p_rules,
        greatest(1, least(voters, greatest((g.rules ->> 'votesNeeded')::int, voters / 2 + 1))),
        p_key);
    RETURN 'OK';
END;
$$;

-- A request to take money out of a group. Its receiver and amount never change, so an
-- approval of the request is an approval of exactly them.
CREATE TABLE savings.group_request (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    group_id uuid NOT NULL REFERENCES savings."group",
    kind text NOT NULL CHECK (kind IN ('rotation_payout', 'aid', 'share_out', 'refund')),
    receiver_party_id uuid NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    reason_ref uuid,
    period integer,
    state text NOT NULL DEFAULT 'approving' CHECK (state IN
        ('approving', 'executing', 'refused', 'expired', 'paid', 'failed')),
    expires_at timestamptz NOT NULL,
    request_key text NOT NULL UNIQUE,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
CREATE INDEX request_group ON savings.group_request (group_id, id);
CREATE INDEX request_open ON savings.group_request (id)
    WHERE state IN ('approving', 'executing');
SELECT kit.keep('savings.group_request', 'state');
REVOKE INSERT, UPDATE, DELETE ON savings.group_request FROM savings_write;

CREATE FUNCTION savings.apply_vote(p_vote uuid) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v savings.vote;
BEGIN
    SELECT x.* INTO v FROM savings.vote AS x WHERE x.id = p_vote;
    IF v.subject = 'rules' THEN
        UPDATE savings."group" SET rules = v.rules, rules_version = rules_version + 1
        WHERE id = v.group_id;
    ELSIF v.subject = 'admission' THEN
        UPDATE savings.member AS m SET state = 'active',
            role = coalesce(m.offered_role, m.role), offered_role = NULL,
            role_since = transaction_timestamp(),
            position = coalesce(m.position, (SELECT coalesce(max(o.position), 0) + 1
                FROM savings.member AS o WHERE o.group_id = v.group_id))
        WHERE m.group_id = v.group_id AND m.party_id = v.party_id
            AND m.state IN ('accepted', 'active');
    END IF;
END;
$$;

-- One vote of each voter, with an approval used once. The vote ends when it can no longer
-- change.
CREATE FUNCTION savings.cast_vote(p_vote uuid, p_actor uuid, p_yes boolean, p_approval text)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v savings.vote;
    yes_count integer;
    open_count integer;
BEGIN
    SELECT x.* INTO v FROM savings.vote AS x WHERE x.id = p_vote;
    IF v.id IS NULL THEN RETURN 'NOT_FOUND'; END IF;
    PERFORM FROM savings."group" AS g WHERE g.id = v.group_id FOR UPDATE;
    SELECT x.* INTO v FROM savings.vote AS x WHERE x.id = p_vote;
    IF NOT EXISTS (SELECT FROM savings.member AS m
        WHERE m.group_id = v.group_id AND m.party_id = p_actor) THEN
        RETURN 'NOT_FOUND';
    END IF;
    IF p_actor NOT IN (SELECT savings.voters(v.group_id, v.subject, v.party_id)) THEN
        RETURN 'NOT_ALLOWED';
    END IF;
    IF v.passed IS NOT NULL OR v.deadline <= transaction_timestamp() THEN RETURN 'STATE'; END IF;
    IF v.subject = 'rules' AND EXISTS (SELECT FROM savings.group_request AS r
        WHERE r.group_id = v.group_id AND r.state IN ('approving', 'executing')) THEN
        RETURN 'RUNNING';
    END IF;
    INSERT INTO savings.ballot (vote_id, party_id, yes, approval_id)
    VALUES (p_vote, p_actor, p_yes, p_approval) ON CONFLICT DO NOTHING;
    IF NOT FOUND THEN RETURN 'STATE'; END IF;
    -- Only ballots of those who may still vote count.
    SELECT count(*) FILTER (WHERE b.yes), count(*) FILTER (WHERE b.party_id IS NULL)
    INTO yes_count, open_count
    FROM savings.voters(v.group_id, v.subject, v.party_id) AS who(party_id)
    LEFT JOIN savings.ballot AS b ON b.vote_id = p_vote AND b.party_id = who.party_id;
    IF yes_count >= v.needed THEN
        UPDATE savings.vote SET passed = true WHERE id = p_vote;
        PERFORM savings.apply_vote(p_vote);
    ELSIF yes_count + open_count < v.needed THEN
        UPDATE savings.vote SET passed = false WHERE id = p_vote;
    END IF;
    RETURN 'OK';
END;
$$;

GRANT EXECUTE ON FUNCTION savings.new_group(uuid, text, uuid, text, uuid, text, text),
    savings.set_group_wallet(uuid, uuid), savings.propose_rules(uuid, uuid, jsonb, bytea, text),
    savings.invite(uuid, uuid, uuid, text, bigint, boolean),
    savings.accept(uuid, uuid, bigint, bytea), savings.cancel_group(uuid, uuid, boolean),
    savings.open_vote(uuid, uuid, uuid, text, uuid, jsonb, text, text),
    savings.cast_vote(uuid, uuid, boolean, text) TO savings_write;
GRANT EXECUTE ON FUNCTION savings.group_view(uuid), savings.vote_view(uuid)
    TO savings_write, savings_read;

CREATE FUNCTION savings.vote_of_key(p_key text) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT v.id::text FROM savings.vote AS v WHERE v.request_key = p_key
$$;
GRANT EXECUTE ON FUNCTION savings.vote_of_key(text) TO savings_write;
