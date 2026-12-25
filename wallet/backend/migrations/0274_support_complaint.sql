-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Complaints (SUP-040 to SUP-051). The dates of a case are set once; the states follow §3.2 of
-- the module document; every step is added and none is changed. Steps and statements carry the
-- kind of the case, so that disputes can use them. Class of advisory lock: 7502 one party.

CREATE TABLE support.complaint (
    id uuid PRIMARY KEY,
    number text NOT NULL CHECK (number ~ '^[0-9A-HJKMNP-TV-Z]{11}$'),
    owner text NOT NULL CHECK (owner <> ''),
    party_id uuid NOT NULL,
    source text NOT NULL CHECK (source IN
        ('app', 'ussd', 'ops', 'agent', 'branch', 'letter', 'business')),
    category text NOT NULL CHECK (category <> ''),
    movement_id uuid,
    -- The user of a company who opened it (SUP-051).
    opened_by text,
    description bytea NOT NULL,
    previous_id uuid,
    confirmation_id uuid,
    about_staff text,
    about_team text,
    state text NOT NULL CHECK (state IN ('received', 'checking', 'waiting_customer',
        'escalated', 'answered', 'reopened', 'closed')),
    level integer NOT NULL DEFAULT 1 CHECK (level IN (1, 2)),
    received_at timestamptz NOT NULL,
    due_at timestamptz NOT NULL CHECK (due_at > received_at),
    unit text NOT NULL CHECK (unit IN ('business_days', 'calendar_days')),
    days integer NOT NULL CHECK (days > 0),
    team text NOT NULL CHECK (team <> ''),
    assignee text,
    outcome text CHECK (outcome IN ('upheld', 'partly', 'rejected', 'withdrawn')),
    reason_code text,
    root_cause text,
    answered_by text,
    answered_at timestamptz,
    answer_document text,
    -- `support.reopenWindow` as it stood when the complaint was answered (SUP-047).
    reopen_window interval CHECK (reopen_window BETWEEN interval '30 days' AND interval '90 days'),
    reopened_at timestamptz,
    reopen_due_at timestamptz,
    closed_at timestamptz,
    waiting_since timestamptz,
    claim_alerted_at timestamptz,
    late_alerted_at timestamptz,
    overdue_at timestamptz,
    overdue_alerted_at timestamptz,
    notice_sent_at timestamptz,
    compensation_movement_id uuid,
    -- Nothing: the queue item of its own; else the item that groups many of one party.
    queue_item text,
    step_by text NOT NULL CHECK (step_by <> ''),
    step_reason text,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    due timestamptz GENERATED ALWAYS AS (coalesce(reopen_due_at, due_at)) STORED,
    done boolean GENERATED ALWAYS AS (state IN ('answered', 'closed')) STORED,
    cause_id uuid NOT NULL,
    -- Who is complained about does not handle it (SUP-049).
    CHECK (about_staff IS NULL OR (assignee IS DISTINCT FROM about_staff
        AND answered_by IS DISTINCT FROM about_staff)),
    CHECK (about_team IS NULL OR team <> about_team),
    CHECK (state <> 'answered' OR (outcome IS NOT NULL AND reason_code IS NOT NULL
        AND root_cause IS NOT NULL AND answered_at IS NOT NULL AND reopen_window IS NOT NULL)),
    CHECK (state <> 'closed' OR (outcome IS NOT NULL AND root_cause IS NOT NULL
        AND closed_at IS NOT NULL)),
    CHECK ((reopen_due_at IS NULL) = (reopened_at IS NULL)));
CREATE UNIQUE INDEX complaint_number ON support.complaint (number);
CREATE UNIQUE INDEX complaint_open ON support.complaint (party_id, category, movement_id)
    NULLS NOT DISTINCT WHERE NOT done;
CREATE UNIQUE INDEX complaint_confirmation ON support.complaint (confirmation_id);
CREATE INDEX complaint_party ON support.complaint (party_id, created_at);
CREATE INDEX complaint_owner ON support.complaint (owner, done, id DESC);
CREATE INDEX complaint_due ON support.complaint (due, id);
CREATE INDEX complaint_working ON support.complaint (due) WHERE NOT done;
CREATE INDEX complaint_team ON support.complaint (team, due, id);
CREATE INDEX complaint_waiting ON support.complaint (waiting_since)
    WHERE state = 'waiting_customer';
CREATE INDEX complaint_answered ON support.complaint (answered_at) WHERE state = 'answered';
CREATE INDEX complaint_overdue ON support.complaint (overdue_at)
    WHERE overdue_at IS NOT NULL AND overdue_alerted_at IS NULL;
CREATE INDEX complaint_received ON support.complaint (received_at);
SELECT kit.keep('support.complaint', 'passing');
-- A complaint is made only by the function below, and deleted only by that of retention.
REVOKE INSERT, DELETE ON support.complaint FROM support_write;

CREATE TABLE support.case_step (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    subject_id uuid NOT NULL,
    subject_kind text NOT NULL CHECK (subject_kind IN ('complaint', 'dispute')),
    step text NOT NULL CHECK (step ~ '^[a-z_]{1,40}$'),
    actor text NOT NULL CHECK (actor <> ''),
    reason text,
    at timestamptz NOT NULL DEFAULT clock_timestamp(),
    cause_id uuid NOT NULL);
CREATE INDEX step_subject ON support.case_step (subject_id, step, actor);
SELECT kit.keep('support.case_step', 'passing');
REVOKE UPDATE, DELETE ON support.case_step FROM support_write;

CREATE TABLE support.case_statement (
    id uuid PRIMARY KEY,
    subject_id uuid NOT NULL,
    subject_kind text NOT NULL CHECK (subject_kind IN ('complaint', 'dispute')),
    -- `other`: the other side of a dispute.
    side text NOT NULL CHECK (side IN ('institution', 'customer', 'other')),
    kind text NOT NULL CHECK (kind IN ('answer', 'question', 'reply', 'reopen', 'claim',
        'appeal', 'decision')),
    body bytea NOT NULL,
    -- The body named in the country pack to which the customer may go (SUP-046).
    authority text CHECK (authority <> ''),
    at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    CHECK (kind <> 'answer' OR authority IS NOT NULL));
CREATE INDEX statement_subject ON support.case_statement (subject_id, at);
SELECT kit.keep('support.case_statement', 'passing');
REVOKE UPDATE, DELETE ON support.case_statement FROM support_write;

-- What still has to reach the queue of staff or be released to the customer.
CREATE TABLE support.case_outbox (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    complaint_id uuid NOT NULL REFERENCES support.complaint (id),
    kind text NOT NULL CHECK (kind IN ('queue', 'withdraw', 'release')),
    priority text NOT NULL CHECK (priority IN ('critical', 'high', 'normal')),
    reason text NOT NULL CHECK (reason <> ''),
    statement_id uuid REFERENCES support.case_statement (id),
    delivered_at timestamptz,
    -- What was tried longest ago goes first, so that stuck entries never hold up new ones.
    tried_at timestamptz,
    cause_id uuid NOT NULL,
    CHECK (kind <> 'release' OR statement_id IS NOT NULL));
CREATE INDEX outbox_waiting ON support.case_outbox (tried_at NULLS FIRST, id)
    WHERE delivered_at IS NULL;
CREATE INDEX outbox_complaint ON support.case_outbox (complaint_id);
SELECT kit.keep('support.case_outbox', 'passing');
REVOKE DELETE ON support.case_outbox FROM support_write;

CREATE FUNCTION support.guard_complaint() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.state <> 'closed' THEN
            RAISE EXCEPTION 'an open case is not deleted' USING ERRCODE = 'WC003';
        END IF;
        RETURN OLD;
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'received' OR NEW.level <> 1 OR NEW.reopened_at IS NOT NULL
            OR NEW.answered_at IS NOT NULL THEN
            RAISE EXCEPTION 'a complaint begins received' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.received_at > transaction_timestamp() + interval '5 minutes' THEN
            RAISE EXCEPTION 'a complaint is not received in the future' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.number, NEW.owner, NEW.party_id, NEW.source, NEW.category,
            NEW.movement_id, NEW.opened_by, NEW.description, NEW.previous_id, NEW.confirmation_id,
            NEW.received_at, NEW.due_at, NEW.unit, NEW.days, NEW.created_at)
        IS DISTINCT FROM
        (OLD.id, OLD.number, OLD.owner, OLD.party_id, OLD.source, OLD.category,
            OLD.movement_id, OLD.opened_by, OLD.description, OLD.previous_id, OLD.confirmation_id,
            OLD.received_at, OLD.due_at, OLD.unit, OLD.days, OLD.created_at) THEN
        RAISE EXCEPTION 'what was received and the date of answer stay' USING ERRCODE = 'WC003';
    END IF;
    IF (OLD.about_staff IS NOT NULL AND NEW.about_staff IS DISTINCT FROM OLD.about_staff)
        OR (OLD.about_team IS NOT NULL AND NEW.about_team IS DISTINCT FROM OLD.about_team)
        OR NEW.level < OLD.level THEN
        RAISE EXCEPTION 'who is complained about and the level stay' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'closed' AND (NEW.state, NEW.outcome, NEW.reason_code, NEW.root_cause)
        IS DISTINCT FROM (OLD.state, OLD.outcome, OLD.reason_code, OLD.root_cause) THEN
        RAISE EXCEPTION 'closed is final' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> 'reopened' OR OLD.state = 'reopened' THEN
        IF (NEW.reopened_at, NEW.reopen_due_at)
            IS DISTINCT FROM (OLD.reopened_at, OLD.reopen_due_at) THEN
            RAISE EXCEPTION 'the date of answer stays' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    IF NEW.state <> 'answered' OR OLD.state = 'answered' THEN
        IF (NEW.answered_at, NEW.answered_by, NEW.reopen_window)
            IS DISTINCT FROM (OLD.answered_at, OLD.answered_by, OLD.reopen_window) THEN
            RAISE EXCEPTION 'who answered and when stay' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    IF NEW.state = OLD.state THEN
        IF OLD.state = 'answered' AND (NEW.outcome, NEW.reason_code)
            IS DISTINCT FROM (OLD.outcome, OLD.reason_code) THEN
            RAISE EXCEPTION 'a released answer stays' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (OLD.state, NEW.state) NOT IN (
        ('received', 'checking'), ('reopened', 'checking'), ('checking', 'waiting_customer'),
        ('escalated', 'waiting_customer'), ('waiting_customer', 'checking'),
        ('received', 'escalated'), ('checking', 'escalated'),
        ('waiting_customer', 'escalated'), ('reopened', 'escalated'), ('checking', 'answered'),
        ('escalated', 'answered'), ('received', 'answered'), ('answered', 'reopened'),
        ('answered', 'closed'), ('received', 'closed'), ('checking', 'closed'),
        ('waiting_customer', 'closed'), ('escalated', 'closed'), ('reopened', 'closed')) THEN
        RAISE EXCEPTION 'a complaint does not go from % to %', OLD.state, NEW.state
            USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'answered' THEN
        IF NEW.answered_by IS NULL OR EXISTS (SELECT 1 FROM support.case_step AS s
                WHERE s.subject_id = NEW.id AND s.step = 'answered'
                    AND s.actor = NEW.answered_by) THEN
            RAISE EXCEPTION 'who answered before does not answer again' USING ERRCODE = 'WC003';
        END IF;
        NEW.answered_at := transaction_timestamp();
    ELSIF NEW.state = 'reopened' THEN
        IF OLD.reopened_at IS NOT NULL OR NEW.reopen_due_at IS NULL
            OR (OLD.answered_at > transaction_timestamp() - OLD.reopen_window) IS NOT TRUE THEN
            RAISE EXCEPTION 'a complaint is reopened once and in time' USING ERRCODE = 'WC003';
        END IF;
        NEW.reopened_at := transaction_timestamp();
    ELSIF NEW.state = 'closed' THEN
        IF OLD.state <> 'answered' AND NEW.outcome IS DISTINCT FROM 'withdrawn' THEN
            RAISE EXCEPTION 'only a withdrawn complaint closes unanswered'
                USING ERRCODE = 'WC003';
        END IF;
        NEW.closed_at := transaction_timestamp();
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE OR DELETE ON support.complaint
    FOR EACH ROW EXECUTE FUNCTION support.guard_complaint();

-- Every change of the state is a step: none can be made without one.
CREATE FUNCTION support.note_step() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' OR NEW.state <> OLD.state THEN
        INSERT INTO support.case_step (subject_id, subject_kind, step, actor, reason)
        VALUES (NEW.id, 'complaint', NEW.state, NEW.step_by, NEW.step_reason);
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER note_step AFTER INSERT OR UPDATE OF state ON support.complaint
    FOR EACH ROW EXECUTE FUNCTION support.note_step();

CREATE FUNCTION support.guard_step() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'the steps and words of a case stay' USING ERRCODE = 'WC003';
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON support.case_step
    FOR EACH ROW EXECUTE FUNCTION support.guard_step();
CREATE TRIGGER guard BEFORE UPDATE ON support.case_statement
    FOR EACH ROW EXECUTE FUNCTION support.guard_step();

-- One open complaint for a party, category and movement, also for two at once (SUP-043). A
-- legal right is never refused for the number of cases (SUP-090): many share one queue item.
CREATE FUNCTION support.open_complaint(
    p_id uuid, p_number text, p_owner text, p_party uuid, p_by text, p_source text,
    p_category text, p_movement uuid, p_description bytea, p_confirmation uuid,
    p_received timestamptz, p_due timestamptz, p_unit text, p_days integer, p_team text,
    p_rate bigint, OUT outcome text, OUT open_number text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_item text;
BEGIN
    PERFORM pg_advisory_xact_lock(7502, hashtext(p_party::text));
    SELECT c.number INTO open_number FROM support.complaint AS c WHERE c.party_id = p_party
        AND c.category = p_category AND c.movement_id IS NOT DISTINCT FROM p_movement
        AND NOT c.done LIMIT 1;
    IF FOUND THEN
        outcome := 'open';
        RETURN;
    END IF;
    IF EXISTS (SELECT 1 FROM support.complaint AS c WHERE c.confirmation_id = p_confirmation) THEN
        outcome := 'used';
        RETURN;
    END IF;
    -- The table of disputes comes with a later migration; both count (SUP-090).
    IF (SELECT count(*) FROM support.complaint AS c WHERE c.party_id = p_party
                AND c.created_at > transaction_timestamp() - interval '24 hours')
            + (SELECT count(*) FROM support.dispute AS d WHERE d.party_id = p_party
                AND d.created_at > transaction_timestamp() - interval '24 hours') >= p_rate THEN
        v_item := 'rate:' || p_owner || ':'
            || to_char(transaction_timestamp() AT TIME ZONE 'UTC', 'YYYY-MM-DD');
    END IF;
    INSERT INTO support.complaint (id, number, owner, party_id, source, category, movement_id,
        opened_by, description, previous_id, confirmation_id, state, received_at, due_at, unit, days, team,
        queue_item, step_by)
    VALUES (p_id, p_number, p_owner, p_party, p_source, p_category, p_movement,
        CASE WHEN p_by LIKE 'pty\_%' AND p_by <> p_owner THEN p_by END, p_description,
        (SELECT c.id FROM support.complaint AS c WHERE c.party_id = p_party
            AND c.category = p_category AND c.movement_id IS NOT DISTINCT FROM p_movement
            ORDER BY c.created_at DESC LIMIT 1),
        p_confirmation, 'received', p_received, p_due, p_unit, p_days, p_team, v_item, p_by);
    INSERT INTO support.case_outbox (complaint_id, kind, priority, reason)
    VALUES (p_id, 'queue', 'normal', 'complaint_received');
    outcome := 'done';
END;
$$;
GRANT EXECUTE ON FUNCTION support.open_complaint(uuid, text, text, uuid, text, text, text,
    uuid, bytea, uuid, timestamptz, timestamptz, text, integer, text, bigint) TO support_write;
