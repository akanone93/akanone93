-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The money of a group: what came in and went out, what each member owes, and the requests
-- that alone take money out, with their approvals and their lines.

CREATE TABLE savings.group_entry (
    cause_id uuid NOT NULL,
    movement_id uuid PRIMARY KEY,
    group_id uuid NOT NULL REFERENCES savings."group",
    party_id uuid NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    incoming boolean NOT NULL,
    disputed boolean NOT NULL DEFAULT false,
    booked_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX entry_group ON savings.group_entry (group_id, movement_id);
CREATE INDEX entry_member ON savings.group_entry (group_id, party_id);
SELECT kit.keep('savings.group_entry', 'state');

CREATE TABLE savings.group_due (
    cause_id uuid NOT NULL,
    group_id uuid NOT NULL REFERENCES savings."group",
    period integer NOT NULL CHECK (period >= 0),
    party_id uuid NOT NULL,
    due bigint NOT NULL CHECK (due > 0),
    paid bigint NOT NULL DEFAULT 0 CHECK (paid >= 0 AND paid <= due + late_fee),
    late_fee bigint NOT NULL DEFAULT 0 CHECK (late_fee >= 0),
    due_on date NOT NULL,
    state text NOT NULL DEFAULT 'open'
        CHECK (state IN ('open', 'paid', 'late', 'missed', 'covered')),
    PRIMARY KEY (group_id, period, party_id)
);
CREATE INDEX due_member ON savings.group_due (group_id, party_id);
SELECT kit.keep('savings.group_due', 'state');

ALTER TABLE savings.group_request ADD COLUMN held_of uuid;

CREATE TABLE savings.decision (
    cause_id uuid NOT NULL,
    request_id uuid NOT NULL REFERENCES savings.group_request,
    party_id uuid NOT NULL,
    approve boolean NOT NULL,
    approval_id text NOT NULL UNIQUE,
    content text NOT NULL,
    PRIMARY KEY (request_id, party_id)
);
SELECT kit.keep('savings.decision', 'history');

CREATE TABLE savings.group_line (
    cause_id uuid NOT NULL,
    request_id uuid NOT NULL REFERENCES savings.group_request,
    party_id uuid NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    movement_id uuid UNIQUE,
    state text NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting', 'paid', 'failed')),
    PRIMARY KEY (request_id, party_id)
);
SELECT kit.keep('savings.group_line', 'state');

REVOKE INSERT, UPDATE, DELETE ON savings.group_entry, savings.group_due, savings.decision,
    savings.group_line FROM savings_write;

CREATE FUNCTION savings.guard_request() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.group_id, NEW.kind, NEW.receiver_party_id, NEW.amount, NEW.expires_at)
        IS DISTINCT FROM
        (OLD.group_id, OLD.kind, OLD.receiver_party_id, OLD.amount, OLD.expires_at)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('approving', 'executing'), ('approving', 'refused'), ('approving', 'expired'),
            ('approving', 'failed'), ('executing', 'paid'), ('executing', 'failed')))
    THEN
        RAISE EXCEPTION 'a request follows its states' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER request_guard BEFORE UPDATE ON savings.group_request
    FOR EACH ROW EXECUTE FUNCTION savings.guard_request();

-- What no request and no heir has a claim on.
CREATE FUNCTION savings.free_funds(p_group uuid) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT (coalesce((SELECT sum(CASE WHEN e.incoming THEN e.amount ELSE -e.amount END)
            FROM savings.group_entry AS e WHERE e.group_id = p_group), 0)
        - coalesce((SELECT sum(l.amount) FROM savings.group_line AS l
            JOIN savings.group_request AS r ON r.id = l.request_id
            WHERE r.group_id = p_group AND r.state = 'executing' AND l.state = 'waiting'), 0)
        - coalesce((SELECT sum(m.held) FROM savings.member AS m
            WHERE m.group_id = p_group), 0))::bigint
$$;

-- Who may approve a request now: active members without the receiver (but of a share-out,
-- which everybody receives), without the barred, and without a chair or treasurer who was
-- appointed less than the waiting time ago (SAV-045, SAV-055).
CREATE FUNCTION savings.approvers(p_request uuid, p_waiting bigint, p_barred uuid[])
RETURNS TABLE (party_id uuid, officer boolean)
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT m.party_id, m.role <> 'member'
    FROM savings.group_request AS r
    JOIN savings."group" AS g ON g.id = r.group_id
    JOIN savings.member AS m ON m.group_id = g.id AND m.state = 'active'
    WHERE r.id = p_request
        AND (r.kind = 'share_out' OR m.party_id <> r.receiver_party_id)
        AND m.party_id <> ALL (p_barred)
        AND NOT (m.role <> 'member' AND m.role_since > g.started_at
            AND m.role_since > transaction_timestamp() - make_interval(days => p_waiting::int))
$$;

-- Three approvals or the higher number of the rules, and no fewer than all other members
-- where those are fewer. Who may not approve now still counts here: a further member has to
-- stand in, and the number never sinks because somebody is restricted or newly appointed.
CREATE FUNCTION savings.needed(p_request uuid)
RETURNS integer
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT least(count(*), greatest(3, max((g.rules ->> 'payoutApprovals')::int)))::int
    FROM savings.group_request AS r
    JOIN savings."group" AS g ON g.id = r.group_id
    JOIN savings.member AS m ON m.group_id = g.id AND m.state = 'active'
        AND (r.kind = 'share_out' OR m.party_id <> r.receiver_party_id)
    WHERE r.id = p_request
$$;

CREATE FUNCTION savings.given(p_request uuid, p_waiting bigint, p_barred uuid[])
RETURNS integer
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT count(*)::int FROM savings.approvers(p_request, p_waiting, p_barred) AS a
    JOIN savings.decision AS d ON d.request_id = p_request AND d.party_id = a.party_id
        AND d.approve
$$;

CREATE FUNCTION savings.request_view(p_request uuid, p_waiting bigint) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'id', r.id, 'groupId', r.group_id,
        'kind', 'SAVINGS_REQUEST_KIND_' || upper(r.kind),
        'receiverPartyId', r.receiver_party_id,
        'amount', jsonb_build_object('currencyCode', g.currency,
            'minorUnits', r.amount::text),
        'reasonRef', r.reason_ref,
        'approvalsGiven', savings.given(r.id, p_waiting, '{}'),
        'approvalsNeeded', savings.needed(r.id),
        'state', 'SAVINGS_REQUEST_STATE_' || upper(r.state),
        'expiresAt', to_char(r.expires_at AT TIME ZONE 'UTC',
            'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))::text
    FROM savings.group_request AS r JOIN savings."group" AS g ON g.id = r.group_id
    WHERE r.id = p_request
$$;

-- Writes a request with its one line. The caller holds the lock of the group.
CREATE FUNCTION savings.add_request(
    p_id uuid, p_group uuid, p_kind text, p_receiver uuid, p_amount bigint, p_reason uuid,
    p_period integer, p_hours bigint, p_key text
) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO savings.group_request (id, group_id, kind, receiver_party_id, amount,
        reason_ref, period, expires_at, request_key)
    VALUES (p_id, p_group, p_kind, p_receiver, p_amount, p_reason, p_period,
        transaction_timestamp() + make_interval(hours => p_hours::int), p_key);
    IF p_kind <> 'share_out' THEN
        INSERT INTO savings.group_line (request_id, party_id, amount)
        VALUES (p_id, p_receiver, p_amount);
    END IF;
END;
$$;

-- The member whose turn it is.
CREATE FUNCTION savings.next_in_order(p_group uuid) RETURNS uuid
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT m.party_id FROM savings.member AS m
    WHERE m.group_id = p_group AND m.state = 'active'
        AND NOT EXISTS (SELECT FROM savings.group_request AS r WHERE r.group_id = p_group
            AND r.kind = 'rotation_payout' AND r.receiver_party_id = m.party_id
            AND r.state IN ('executing', 'paid'))
    ORDER BY m.position LIMIT 1
$$;

CREATE FUNCTION savings.ask_payout(
    p_id uuid, p_group uuid, p_actor uuid, p_kind text, p_receiver uuid, p_amount bigint,
    p_reason uuid, p_hours bigint, p_key text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    g savings."group";
    found savings.group_request;
BEGIN
    SELECT x.* INTO g FROM savings."group" AS x WHERE x.id = p_group FOR UPDATE;
    IF g.id IS NULL OR NOT EXISTS (SELECT FROM savings.member AS m
        WHERE m.group_id = p_group AND m.party_id = p_actor) THEN
        RETURN 'NOT_FOUND';
    END IF;
    SELECT x.* INTO found FROM savings.group_request AS x WHERE x.request_key = p_key;
    IF found.id IS NOT NULL THEN RETURN found.id::text; END IF;
    IF NOT EXISTS (SELECT FROM savings.member AS m WHERE m.group_id = p_group
            AND m.party_id = p_actor AND m.state = 'active')
        OR NOT EXISTS (SELECT FROM savings.member AS m WHERE m.group_id = p_group
            AND m.party_id = p_receiver AND m.state = 'active')
    THEN
        RETURN 'NOT_ALLOWED';
    END IF;
    IF g.frozen THEN RETURN 'FROZEN'; END IF;
    IF g.state <> 'active' OR NOT ((g.kind = 'rotating' AND p_kind = 'rotation_payout')
        OR (g.kind <> 'rotating' AND p_kind = 'aid')) THEN
        RETURN 'STATE';
    END IF;
    IF p_kind = 'rotation_payout' THEN
        IF p_receiver IS DISTINCT FROM savings.next_in_order(p_group) THEN
            RETURN 'NOT_ALLOWED';
        END IF;
        IF EXISTS (SELECT FROM savings.group_request AS r WHERE r.group_id = p_group
            AND r.kind = 'rotation_payout' AND r.state IN ('approving', 'executing')) THEN
            RETURN 'RUNNING';
        END IF;
    END IF;
    IF p_amount <= 0 OR p_amount > savings.free_funds(p_group) THEN RETURN 'FUNDS'; END IF;
    PERFORM savings.add_request(p_id, p_group, p_kind, p_receiver, p_amount, p_reason, NULL,
        p_hours, p_key);
    RETURN p_id::text;
END;
$$;

CREATE FUNCTION savings.decide(
    p_request uuid, p_actor uuid, p_approve boolean, p_approval text, p_content text,
    p_waiting bigint
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r savings.group_request;
    g savings."group";
    officer_said boolean;
BEGIN
    SELECT x.* INTO r FROM savings.group_request AS x WHERE x.id = p_request;
    IF r.id IS NULL THEN RETURN 'NOT_FOUND'; END IF;
    SELECT x.* INTO g FROM savings."group" AS x WHERE x.id = r.group_id FOR UPDATE;
    SELECT x.* INTO r FROM savings.group_request AS x WHERE x.id = p_request;
    IF NOT EXISTS (SELECT FROM savings.member AS m
        WHERE m.group_id = r.group_id AND m.party_id = p_actor) THEN
        RETURN 'NOT_FOUND';
    END IF;
    -- A repeat of the same approved decision.
    IF EXISTS (SELECT FROM savings.decision AS d WHERE d.request_id = p_request
        AND d.party_id = p_actor AND d.approval_id = p_approval) THEN
        RETURN 'OK';
    END IF;
    IF g.frozen THEN RETURN 'FROZEN'; END IF;
    IF r.state <> 'approving' OR r.expires_at <= transaction_timestamp() THEN
        RETURN 'STATE';
    END IF;
    SELECT a.officer INTO officer_said
    FROM savings.approvers(p_request, p_waiting, '{}') AS a WHERE a.party_id = p_actor;
    IF officer_said IS NULL THEN RETURN 'NOT_ALLOWED'; END IF;
    INSERT INTO savings.decision (request_id, party_id, approve, approval_id, content)
    VALUES (p_request, p_actor, p_approve, p_approval, p_content)
    ON CONFLICT DO NOTHING;
    IF NOT FOUND THEN RETURN 'STATE'; END IF;
    -- A required approver declines, or too few are left to decide.
    IF NOT p_approve AND (officer_said OR (SELECT count(*)
        FROM savings.approvers(p_request, p_waiting, '{}') AS a
        WHERE NOT EXISTS (SELECT FROM savings.decision AS d WHERE d.request_id = p_request
            AND d.party_id = a.party_id AND NOT d.approve))
        < savings.needed(p_request)) THEN
        UPDATE savings.group_request SET state = 'refused' WHERE id = p_request;
    END IF;
    RETURN 'OK';
END;
$$;

-- Takes a request to execution, once: enough approvals of those who may still approve, the
-- officers among them, and money that no other request has (SAV-045, SAV-046).
CREATE FUNCTION savings.claim_request(p_request uuid, p_waiting bigint, p_barred uuid[])
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r savings.group_request;
    g savings."group";
BEGIN
    SELECT x.* INTO r FROM savings.group_request AS x WHERE x.id = p_request;
    IF r.id IS NULL THEN RETURN 'NOT_FOUND'; END IF;
    SELECT x.* INTO g FROM savings."group" AS x WHERE x.id = r.group_id FOR UPDATE;
    SELECT x.* INTO r FROM savings.group_request AS x WHERE x.id = p_request;
    IF r.state = 'executing' THEN RETURN 'OK'; END IF;
    IF r.state = 'failed' AND NOT EXISTS (SELECT FROM savings.group_line AS l
        WHERE l.request_id = p_request AND l.state <> 'waiting') THEN
        RETURN 'FUNDS';
    END IF;
    IF r.state <> 'approving' THEN RETURN 'DONE'; END IF;
    IF g.frozen OR r.expires_at <= transaction_timestamp()
        OR coalesce(savings.needed(p_request), 0) = 0
        OR savings.given(p_request, p_waiting, p_barred)
            < savings.needed(p_request)
        OR EXISTS (SELECT FROM savings.approvers(p_request, p_waiting, p_barred) AS a
            WHERE a.officer AND NOT EXISTS (SELECT FROM savings.decision AS d
                WHERE d.request_id = p_request AND d.party_id = a.party_id AND d.approve))
    THEN
        RETURN 'WAIT';
    END IF;
    IF r.kind = 'share_out' THEN
        PERFORM savings.share_lines(p_request);
    END IF;
    IF (SELECT coalesce(sum(l.amount), 0) FROM savings.group_line AS l
        WHERE l.request_id = p_request) NOT BETWEEN 1 AND savings.free_funds(r.group_id) THEN
        UPDATE savings.group_request SET state = 'failed' WHERE id = p_request;
        RETURN 'FUNDS';
    END IF;
    UPDATE savings.group_request SET state = 'executing' WHERE id = p_request;
    RETURN 'OK';
END;
$$;

-- The end of one line. A paid line and its entry are one step, so money is counted once.
CREATE FUNCTION savings.finish_line(p_request uuid, p_party uuid, p_movement uuid)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r savings.group_request;
    l savings.group_line;
    ended text;
BEGIN
    SELECT x.* INTO r FROM savings.group_request AS x WHERE x.id = p_request;
    PERFORM FROM savings."group" AS g WHERE g.id = r.group_id FOR UPDATE;
    SELECT x.* INTO l FROM savings.group_line AS x
    WHERE x.request_id = p_request AND x.party_id = p_party;
    IF l.state IS DISTINCT FROM 'waiting' THEN RETURN 'SAME'; END IF;
    UPDATE savings.group_line SET movement_id = p_movement,
        state = CASE WHEN p_movement IS NULL THEN 'failed' ELSE 'paid' END
    WHERE request_id = p_request AND party_id = p_party;
    IF p_movement IS NOT NULL THEN
        INSERT INTO savings.group_entry (movement_id, group_id, party_id, amount, incoming)
        VALUES (p_movement, r.group_id, p_party, l.amount, false);
    END IF;
    IF EXISTS (SELECT FROM savings.group_line AS x
        WHERE x.request_id = p_request AND x.state = 'waiting') THEN
        RETURN 'OPEN';
    END IF;
    ended := CASE WHEN EXISTS (SELECT FROM savings.group_line AS x
        WHERE x.request_id = p_request AND x.state = 'failed') THEN 'failed' ELSE 'paid' END;
    UPDATE savings.group_request SET state = ended WHERE id = p_request;
    IF r.held_of IS NOT NULL AND ended = 'failed' THEN
        UPDATE savings.member SET held = r.amount
        WHERE group_id = r.group_id AND party_id = r.held_of;
    ELSIF r.kind = 'refund' AND ended = 'paid' THEN
        UPDATE savings.member SET state = 'left' WHERE group_id = r.group_id
            AND party_id = r.receiver_party_id AND state = 'leaving';
    END IF;
    RETURN ended;
END;
$$;

-- Whether a contribution may be made now (SAV-056).
CREATE FUNCTION savings.may_contribute(
    p_group uuid, p_party uuid, p_amount bigint, p_balance bigint, p_max bigint
) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE
        WHEN m.party_id IS NULL THEN 'NOT_FOUND'
        WHEN m.state NOT IN ('active', 'leaving') THEN 'NOT_ALLOWED'
        WHEN g.state <> 'active' THEN 'STATE'
        WHEN p_amount <= 0 OR p_balance + p_amount > p_max THEN 'LIMIT'
        ELSE 'OK' END
    FROM (SELECT) AS one
    LEFT JOIN savings."group" AS g ON g.id = p_group
    LEFT JOIN savings.member AS m ON m.group_id = g.id AND m.party_id = p_party
$$;

-- A completed contribution, once for its movement, against the oldest dues first.
CREATE FUNCTION savings.note_contribution(
    p_group uuid, p_party uuid, p_movement uuid, p_amount bigint
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    rest bigint := p_amount;
    d savings.group_due;
    part bigint;
BEGIN
    PERFORM FROM savings."group" AS g WHERE g.id = p_group FOR UPDATE;
    IF NOT FOUND THEN RETURN 'NOT_FOUND'; END IF;
    INSERT INTO savings.group_entry (movement_id, group_id, party_id, amount, incoming)
    VALUES (p_movement, p_group, p_party, p_amount, true) ON CONFLICT DO NOTHING;
    IF NOT FOUND THEN RETURN 'SAME'; END IF;
    FOR d IN SELECT x.* FROM savings.group_due AS x
        WHERE x.group_id = p_group AND x.party_id = p_party AND x.paid < x.due + x.late_fee
        ORDER BY x.period
    LOOP
        EXIT WHEN rest = 0;
        part := least(rest, d.due + d.late_fee - d.paid);
        rest := rest - part;
        UPDATE savings.group_due SET paid = d.paid + part,
            state = CASE WHEN d.paid + part = d.due + d.late_fee THEN 'paid' ELSE d.state END
        WHERE group_id = p_group AND period = d.period AND party_id = p_party;
    END LOOP;
    RETURN 'OK';
END;
$$;

GRANT EXECUTE ON FUNCTION
    savings.ask_payout(uuid, uuid, uuid, text, uuid, bigint, uuid, bigint, text),
    savings.decide(uuid, uuid, boolean, text, text, bigint),
    savings.claim_request(uuid, bigint, uuid[]), savings.finish_line(uuid, uuid, uuid),
    savings.note_contribution(uuid, uuid, uuid, bigint) TO savings_write;
GRANT EXECUTE ON FUNCTION savings.request_view(uuid, bigint), savings.free_funds(uuid),
    savings.may_contribute(uuid, uuid, bigint, bigint, bigint),
    savings.approvers(uuid, bigint, uuid[]), savings.needed(uuid),
    savings.given(uuid, bigint, uuid[]) TO savings_write, savings_read;
