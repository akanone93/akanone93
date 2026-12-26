-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Leaving, expelling, death, the schedule, the share-out, closing and disputes of a group.

-- What a member paid in for itself and has not had back.
CREATE FUNCTION savings.basis(p_group uuid, p_party uuid) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT greatest(0, coalesce((SELECT sum(CASE WHEN e.incoming THEN e.amount
                ELSE -e.amount END)
            FROM savings.group_entry AS e
            WHERE e.group_id = p_group AND e.party_id = p_party), 0)
        - coalesce((SELECT sum(least(d.late_fee, d.paid)) FROM savings.group_due AS d
            WHERE d.group_id = p_group AND d.party_id = p_party), 0))::bigint
$$;

CREATE FUNCTION savings.owed(p_group uuid, p_party uuid) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(sum(d.due + d.late_fee - d.paid), 0)::bigint FROM savings.group_due AS d
    WHERE d.group_id = p_group AND d.party_id = p_party
$$;

-- The share of who leaves: the part that the rules give, less what is owed, as a request
-- that needs its approvals (SAV-050). Without a share and without a debt the member is gone.
CREATE FUNCTION savings.settle_leaver(p_group uuid, p_party uuid, p_hours bigint)
RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    share bigint;
    ppm bigint;
    fresh uuid := gen_random_uuid();
BEGIN
    SELECT coalesce((g.rules -> 'leavingShare' ->> 'value')::bigint, 0) INTO ppm
    FROM savings."group" AS g WHERE g.id = p_group;
    share := least(savings.free_funds(p_group), floor(savings.basis(p_group, p_party)::numeric
        * ppm / 1000000)::bigint - savings.owed(p_group, p_party));
    IF share > 0 THEN
        PERFORM savings.add_request(fresh, p_group, 'refund', p_party, share, NULL, NULL,
            p_hours, 'refund ' || fresh);
    ELSE
        UPDATE savings.member SET state = 'left' WHERE group_id = p_group
            AND party_id = p_party AND state = 'leaving'
            AND savings.owed(p_group, p_party) = 0;
    END IF;
END;
$$;

CREATE FUNCTION savings.leave_group(
    p_group uuid, p_actor uuid, p_approved boolean, p_hours bigint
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
    IF g.state = 'forming' AND m.state IN ('invited', 'accepted') THEN
        IF m.role = 'chair' THEN RETURN 'NOT_ALLOWED'; END IF;
        UPDATE savings.member SET
            state = CASE m.state WHEN 'invited' THEN 'declined' ELSE 'left' END
        WHERE group_id = p_group AND party_id = p_actor;
        PERFORM savings.try_start(p_group);
        RETURN 'OK';
    END IF;
    IF g.state <> 'active' THEN RETURN 'STATE'; END IF;
    IF m.state <> 'active' THEN RETURN 'NOT_ALLOWED'; END IF;
    IF NOT p_approved THEN RETURN 'APPROVAL'; END IF;
    IF EXISTS (SELECT FROM savings.group_request AS r WHERE r.group_id = p_group
        AND r.receiver_party_id = p_actor AND r.state IN ('approving', 'executing')) THEN
        RETURN 'RUNNING';
    END IF;
    UPDATE savings.member SET state = 'leaving'
    WHERE group_id = p_group AND party_id = p_actor;
    PERFORM savings.settle_leaver(p_group, p_actor, p_hours);
    RETURN 'OK';
END;
$$;

-- The parts of a share-out: in proportion to what each paid in, equal where nobody did;
-- the units left go one each to the largest remainders, so the parts are the whole.
CREATE FUNCTION savings.share_lines(p_request uuid) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r savings.group_request;
BEGIN
    SELECT x.* INTO r FROM savings.group_request AS x WHERE x.id = p_request;
    -- The money of the group must still be what was approved.
    IF r.amount IS DISTINCT FROM savings.free_funds(r.group_id) THEN RETURN; END IF;
    WITH who AS (
        SELECT m.party_id, savings.basis(r.group_id, m.party_id)::numeric AS paid
        FROM savings.member AS m
        WHERE m.group_id = r.group_id AND m.state IN ('active', 'leaving')
    ), weighed AS (
        SELECT w.party_id, CASE WHEN sum(w.paid) OVER () = 0 THEN 1 ELSE w.paid END AS weight
        FROM who AS w
    ), cut AS (
        SELECT w.party_id, div(r.amount * w.weight, sum(w.weight) OVER ()) AS part,
            mod(r.amount * w.weight, sum(w.weight) OVER ()) AS remainder
        FROM weighed AS w
    ), ranked AS (
        SELECT c.party_id, c.part
            + CASE WHEN row_number() OVER (ORDER BY c.remainder DESC, c.party_id)
                <= r.amount - sum(c.part) OVER () THEN 1 ELSE 0 END AS part
        FROM cut AS c
    )
    INSERT INTO savings.group_line (request_id, party_id, amount)
    SELECT p_request, x.party_id, x.part::bigint FROM ranked AS x WHERE x.part > 0
    ON CONFLICT DO NOTHING;
END;
$$;

-- The group goes to closing; one request shares out all that no heir has a claim on.
CREATE FUNCTION savings.begin_closing(p_group uuid, p_hours bigint) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    fresh uuid := gen_random_uuid();
    chair uuid;
BEGIN
    UPDATE savings."group" SET state = 'closing' WHERE id = p_group AND state = 'active';
    UPDATE savings.group_request SET state = 'expired'
    WHERE group_id = p_group AND state = 'approving';
    SELECT m.party_id INTO chair FROM savings.member AS m
    WHERE m.group_id = p_group AND m.state = 'active' ORDER BY m.role, m.position LIMIT 1;
    IF chair IS NOT NULL AND savings.free_funds(p_group) > 0 THEN
        PERFORM savings.add_request(fresh, p_group, 'share_out', chair,
            savings.free_funds(p_group), NULL, NULL, p_hours, 'share_out ' || fresh);
    END IF;
END;
$$;

-- What a passed vote does, with the lifetime of the requests that it creates.
CREATE OR REPLACE FUNCTION savings.apply_vote(p_vote uuid) RETURNS void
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
    ELSIF v.subject = 'expulsion' THEN
        -- The share is settled as for leaving: first leaving, gone when it is paid.
        UPDATE savings.member SET state = 'expelled'
        WHERE group_id = v.group_id AND party_id = v.party_id AND state = 'active';
        UPDATE savings.group_request SET state = 'expired'
        WHERE group_id = v.group_id AND receiver_party_id = v.party_id AND state = 'approving';
    END IF;
END;
$$;

-- The share of an expelled member and the closing need the lifetime of a request, so they
-- follow the vote in a step of their own.
CREATE FUNCTION savings.follow_vote(p_vote uuid, p_hours bigint) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v savings.vote;
BEGIN
    SELECT x.* INTO v FROM savings.vote AS x WHERE x.id = p_vote;
    PERFORM FROM savings."group" AS g WHERE g.id = v.group_id FOR UPDATE;
    IF v.passed IS NOT TRUE THEN RETURN 'NONE'; END IF;
    IF v.subject = 'expulsion' AND NOT EXISTS (SELECT FROM savings.group_request AS r
        WHERE r.group_id = v.group_id AND r.kind = 'refund'
            AND r.receiver_party_id = v.party_id) THEN
        PERFORM savings.settle_leaver(v.group_id, v.party_id, p_hours);
    ELSIF v.subject = 'close' THEN
        PERFORM savings.begin_closing(v.group_id, p_hours);
    ELSIF v.subject = 'continue' AND NOT EXISTS (SELECT FROM savings.group_line AS l
        JOIN savings.group_request AS r ON r.id = l.request_id
        WHERE r.group_id = v.group_id AND r.kind = 'share_out'
            AND (l.state = 'paid' OR r.state = 'executing')) THEN
        UPDATE savings.group_request SET state = 'expired'
        WHERE group_id = v.group_id AND state = 'approving';
        UPDATE savings."group" SET state = 'active' WHERE id = v.group_id AND state = 'closing';
    END IF;
    RETURN 'OK';
END;
$$;

CREATE FUNCTION savings.set_nominee(p_group uuid, p_actor uuid, p_nominee uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m savings.member;
BEGIN
    PERFORM FROM savings."group" AS g WHERE g.id = p_group FOR UPDATE;
    SELECT x.* INTO m FROM savings.member AS x
    WHERE x.group_id = p_group AND x.party_id = p_actor;
    IF m.party_id IS NULL THEN RETURN 'NOT_FOUND'; END IF;
    IF m.state NOT IN ('invited', 'accepted', 'active') OR p_nominee = p_actor THEN
        RETURN 'NOT_ALLOWED';
    END IF;
    UPDATE savings.member SET nominee = p_nominee
    WHERE group_id = p_group AND party_id = p_actor;
    RETURN 'OK';
END;
$$;

-- A death ends the dues and keeps the share where the death rule gives it to the heirs
-- (SAV-052). Every group of the person, each under its lock, in one order.
CREATE FUNCTION savings.member_died(p_party uuid) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m record;
    share bigint;
    done bigint := 0;
BEGIN
    FOR m IN SELECT x.group_id, x.state, g.rules FROM savings.member AS x
        JOIN savings."group" AS g ON g.id = x.group_id
        WHERE x.party_id = p_party AND x.state IN ('invited', 'accepted', 'active', 'leaving')
        ORDER BY x.group_id
    LOOP
        PERFORM FROM savings."group" AS g WHERE g.id = m.group_id FOR UPDATE;
        IF m.state IN ('invited', 'accepted') THEN
            UPDATE savings.member
            SET state = CASE m.state WHEN 'invited' THEN 'declined' ELSE 'left' END
            WHERE group_id = m.group_id AND party_id = p_party;
        ELSE
            UPDATE savings.group_request SET state = 'expired'
            WHERE group_id = m.group_id AND state = 'approving'
                AND (receiver_party_id = p_party OR kind = 'share_out');
            share := CASE WHEN coalesce((m.rules ->> 'deathPaysHeirs')::boolean, false)
                THEN greatest(0, least(savings.free_funds(m.group_id),
                    savings.basis(m.group_id, p_party) - savings.owed(m.group_id, p_party)))
                ELSE 0 END;
            UPDATE savings.group_due SET due = paid - late_fee, state = 'paid'
            WHERE group_id = m.group_id AND party_id = p_party AND paid > late_fee
                AND paid < due + late_fee;
            UPDATE savings.group_due SET state = 'covered'
            WHERE group_id = m.group_id AND party_id = p_party AND paid <= late_fee
                AND paid < due + late_fee;
            UPDATE savings.member SET state = 'deceased', held = share
            WHERE group_id = m.group_id AND party_id = p_party;
        END IF;
        done := done + 1;
    END LOOP;
    RETURN done;
END;
$$;

-- Staff, four eyes, confirm who receives the kept share of a member who has died.
CREATE FUNCTION savings.release_share(
    p_id uuid, p_group uuid, p_deceased uuid, p_receiver uuid, p_hours bigint, p_key text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    g savings."group";
    m savings.member;
    found savings.group_request;
BEGIN
    SELECT x.* INTO g FROM savings."group" AS x WHERE x.id = p_group FOR UPDATE;
    SELECT x.* INTO found FROM savings.group_request AS x WHERE x.request_key = p_key;
    IF found.id IS NOT NULL THEN RETURN found.id::text; END IF;
    SELECT x.* INTO m FROM savings.member AS x
    WHERE x.group_id = p_group AND x.party_id = p_deceased;
    IF g.id IS NULL OR m.party_id IS NULL THEN RETURN 'NOT_FOUND'; END IF;
    IF m.state <> 'deceased' OR m.held = 0 OR p_receiver = p_deceased THEN
        RETURN 'STATE';
    END IF;
    IF g.frozen THEN RETURN 'FROZEN'; END IF;
    UPDATE savings.member SET held = 0 WHERE group_id = p_group AND party_id = p_deceased;
    PERFORM savings.add_request(p_id, p_group, 'refund', p_receiver, m.held, NULL, NULL,
        p_hours, p_key);
    UPDATE savings.group_request SET held_of = p_deceased, state = 'executing'
    WHERE id = p_id;
    RETURN p_id::text;
END;
$$;

CREATE FUNCTION savings.set_frozen(p_group uuid, p_frozen boolean) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings."group" SET frozen = p_frozen
    WHERE id = p_group AND state IN ('forming', 'active', 'closing');
    IF FOUND THEN RETURN 'OK'; END IF;
    RETURN CASE WHEN EXISTS (SELECT FROM savings."group" AS g WHERE g.id = p_group)
        THEN 'STATE' ELSE 'NOT_FOUND' END;
END;
$$;

CREATE FUNCTION savings.mark_dispute(p_movement uuid, p_open boolean) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE savings.group_entry SET disputed = p_open WHERE movement_id = p_movement;
    SELECT 'OK';
$$;

CREATE FUNCTION savings.close_group(p_group uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM savings."group" AS g WHERE g.id = p_group FOR UPDATE;
    IF savings.free_funds(p_group) <> 0 OR EXISTS (SELECT FROM savings.member AS m
            WHERE m.group_id = p_group AND m.held > 0)
        OR EXISTS (SELECT FROM savings.group_request AS r
            WHERE r.group_id = p_group AND r.state IN ('approving', 'executing'))
    THEN
        RETURN 'OPEN';
    END IF;
    UPDATE savings."group" SET state = 'closed' WHERE id = p_group AND state = 'closing';
    RETURN 'OK';
END;
$$;

-- What the calendar does to one group: invitations and forming end; dues arise, turn late
-- with their fee; a rotation is asked for; old requests expire and are asked again; the
-- group goes to closing. Answers what to tell, as a list.
CREATE FUNCTION savings.tick(
    p_group uuid, p_today text, p_forming bigint, p_invitation bigint, p_hours bigint
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    g savings."group";
    today date := p_today::date;
    step interval;
    told jsonb := '[]';
    d record;
    n integer;
    k integer;
    collected bigint;
    full_amount bigint;
    receiver uuid;
    cover boolean;
    fresh uuid;
BEGIN
    SELECT x.* INTO g FROM savings."group" AS x WHERE x.id = p_group FOR UPDATE;
    IF g.state = 'forming' THEN
        IF g.created_at + make_interval(days => p_forming::int) <= transaction_timestamp() THEN
            UPDATE savings."group" SET state = 'cancelled' WHERE savings."group".id = p_group;
            RETURN jsonb_build_array(jsonb_build_object('kind', 'state',
                'state', 'cancelled'))::text;
        END IF;
        UPDATE savings.member SET state = 'declined'
        WHERE group_id = p_group AND state = 'invited'
            AND invited_at + make_interval(days => p_invitation::int) <= transaction_timestamp();
        IF FOUND THEN PERFORM savings.try_start(p_group); END IF;
        RETURN told::text;
    END IF;
    IF g.state = 'closing' THEN
        -- A share-out that expired or failed is asked for again.
        UPDATE savings.group_request SET state = 'expired'
        WHERE group_id = p_group AND state = 'approving'
            AND expires_at <= transaction_timestamp();
        IF NOT EXISTS (SELECT FROM savings.group_request AS r WHERE r.group_id = p_group
            AND r.state IN ('approving', 'executing')) THEN
            PERFORM savings.begin_closing(p_group, p_hours);
        END IF;
        RETURN told::text;
    END IF;
    IF g.state <> 'active' THEN RETURN told::text; END IF;
    UPDATE savings.group_request SET state = 'expired'
    WHERE group_id = p_group AND state = 'approving' AND expires_at <= transaction_timestamp();
    -- A refund that was refused, expired or failed is asked for again (SAV-050, SAV-051).
    FOR d IN SELECT m.party_id FROM savings.member AS m
        WHERE m.group_id = p_group AND m.state IN ('leaving', 'expelled')
            AND NOT EXISTS (SELECT FROM savings.group_request AS r WHERE r.group_id = p_group
                AND r.kind = 'refund' AND r.receiver_party_id = m.party_id
                AND r.held_of IS NULL AND r.state IN ('approving', 'executing', 'paid'))
        ORDER BY m.party_id
    LOOP
        PERFORM savings.settle_leaver(p_group, d.party_id, p_hours);
    END LOOP;
    step := CASE g.rules ->> 'period'
        WHEN 'SAVINGS_RULE_PERIOD_DAILY' THEN interval '1 day'
        WHEN 'SAVINGS_RULE_PERIOD_WEEKLY' THEN interval '7 days'
        ELSE interval '1 month' END;
    SELECT count(*) INTO n FROM savings.member AS m
    WHERE m.group_id = p_group AND m.position IS NOT NULL;
    FOR k IN 0..999 LOOP
        EXIT WHEN ((g.rules ->> 'startDate')::date + step * k)::date > today
            OR (g.kind = 'rotating' AND k >= n);
        CONTINUE WHEN EXISTS (SELECT FROM savings.group_due AS x
            WHERE x.group_id = p_group AND x.period = k);
        FOR d IN INSERT INTO savings.group_due (group_id, period, party_id, due, due_on)
            SELECT p_group, k, m.party_id,
                (g.rules -> 'contribution' ->> 'minorUnits')::bigint,
                ((g.rules ->> 'startDate')::date + step * k)::date
            FROM savings.member AS m
            WHERE m.group_id = p_group AND (m.state = 'active'
                OR (m.state = 'leaving' AND g.kind = 'rotating'))
            RETURNING party_id, due
        LOOP
            told := told || jsonb_build_object('kind', 'due', 'party', d.party_id,
                'amount', d.due);
        END LOOP;
    END LOOP;
    FOR d IN UPDATE savings.group_due AS x SET state = 'late',
            late_fee = coalesce((g.rules -> 'lateFee' ->> 'minorUnits')::bigint, 0)
        WHERE x.group_id = p_group AND x.state = 'open'
            AND x.due_on + coalesce((g.rules ->> 'graceDays')::int, 0) < today
        RETURNING x.party_id, x.due + x.late_fee - x.paid AS rest
    LOOP
        told := told || jsonb_build_object('kind', 'missed', 'party', d.party_id,
            'amount', d.rest);
    END LOOP;
    IF g.kind = 'rotating' AND NOT g.frozen
        AND NOT EXISTS (SELECT FROM savings.group_request AS r WHERE r.group_id = p_group
            AND r.kind = 'rotation_payout' AND r.state IN ('approving', 'executing'))
    THEN
        receiver := savings.next_in_order(p_group);
        SELECT count(*) INTO k FROM savings.group_request AS r
        WHERE r.group_id = p_group AND r.kind = 'rotation_payout' AND r.state = 'paid';
        -- The period is complete, or its grace time has ended.
        IF receiver IS NOT NULL AND EXISTS (SELECT FROM savings.group_due AS x
                WHERE x.group_id = p_group AND x.period = k)
            AND NOT EXISTS (SELECT FROM savings.group_due AS x
                WHERE x.group_id = p_group AND x.period = k AND x.state = 'open')
        THEN
            cover := coalesce((g.rules ->> 'solidarityCover')::boolean, false);
            SELECT coalesce(sum(greatest(0, x.paid - x.late_fee)), 0), sum(x.due)
            INTO collected, full_amount FROM savings.group_due AS x
            WHERE x.group_id = p_group AND x.period = k;
            UPDATE savings.group_due
            SET state = CASE WHEN cover THEN 'covered' ELSE 'missed' END
            WHERE group_id = p_group AND period = k AND state = 'late';
            collected := least(savings.free_funds(p_group),
                CASE WHEN cover THEN full_amount ELSE collected END);
            IF collected > 0 THEN
                fresh := gen_random_uuid();
                PERFORM savings.add_request(fresh, p_group, 'rotation_payout', receiver,
                    collected, NULL, k, p_hours, 'rotation ' || fresh);
                told := told || jsonb_build_object('kind', 'requested', 'request', fresh,
                    'amount', collected);
            END IF;
        END IF;
    END IF;
    IF (g.rules ->> 'endDate')::date <= today OR (g.kind = 'rotating' AND n > 0
        AND savings.next_in_order(p_group) IS NULL AND NOT EXISTS (
            SELECT FROM savings.group_request AS r WHERE r.group_id = p_group
                AND r.state IN ('approving', 'executing')))
    THEN
        PERFORM savings.begin_closing(p_group, p_hours);
        told := told || jsonb_build_object('kind', 'state', 'state', 'closing');
    END IF;
    RETURN told::text;
END;
$$;

GRANT EXECUTE ON FUNCTION savings.leave_group(uuid, uuid, boolean, bigint),
    savings.follow_vote(uuid, bigint), savings.set_nominee(uuid, uuid, uuid),
    savings.member_died(uuid), savings.release_share(uuid, uuid, uuid, uuid, bigint, text),
    savings.set_frozen(uuid, boolean), savings.mark_dispute(uuid, boolean),
    savings.close_group(uuid), savings.tick(uuid, text, bigint, bigint, bigint)
    TO savings_write;
