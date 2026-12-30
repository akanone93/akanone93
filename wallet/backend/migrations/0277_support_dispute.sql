-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Disputes (SUP-060 to 075, 091, 092): the case, its evidence, the money that the owner is
-- asked for and what still has to leave. The states follow §3.3 of the module document; what a
-- dispute was opened with is never changed. Advisory locks: 7502 one party, 7503 one movement.

CREATE TABLE support.dispute (
    id uuid PRIMARY KEY,
    number text NOT NULL CHECK (number ~ '^[0-9A-HJKMNP-TV-Z]{11}$'),
    owner text NOT NULL CHECK (owner <> ''),
    party_id uuid NOT NULL,
    opened_by text,
    movement_id uuid NOT NULL,
    other_party_id uuid,
    source text NOT NULL CHECK (source IN ('customer', 'system', 'card')),
    kind text NOT NULL CHECK (kind IN ('not_me', 'wrong_amount', 'twice', 'not_received',
        'not_delivered', 'failed_but_charged', 'wrong_receiver', 'no_cash_from_agent',
        'cash_wrong_at_agent', 'goods_or_service', 'refund_missing', 'atm_no_cash')),
    -- The answers to the questions of the kind, sealed.
    answers bytea,
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3,4}$'),
    movement_at timestamptz NOT NULL,
    window_days integer NOT NULL CHECK (window_days BETWEEN 30 AND 540),
    longest_days integer NOT NULL CHECK (longest_days > 0),
    business_days boolean NOT NULL,
    state text NOT NULL CHECK (state IN ('opened', 'collecting', 'waiting_other_side',
        'deciding', 'decided', 'appealed', 'closed')),
    opened_at timestamptz NOT NULL,
    created_at timestamptz NOT NULL,
    due_at timestamptz NOT NULL CHECK (due_at > opened_at),
    -- The new date that the customer is told when the longest time has passed (SUP-075).
    new_due_at timestamptz CHECK (new_due_at > due_at),
    other_time interval CHECK (other_time BETWEEN interval '24 hours' AND interval '14 days'),
    other_due_at timestamptz,
    other_accepts boolean,
    -- `liability.creditDays` and `creditMax` as they stood at the opening (SUP-091).
    credit_ask_at timestamptz,
    credit_due_at timestamptz,
    credit_max bigint CHECK (credit_max >= 0),
    -- The most the customer bears for the time of the report (SUP-092).
    borne_max bigint CHECK (borne_max >= 0),
    after_report boolean NOT NULL,
    -- Cash at an agent: the records of both sides are needed (SUP-073).
    at_agent boolean NOT NULL,
    provisional_max bigint CHECK (provisional_max > 0),
    provisional_due_at timestamptz,
    round integer NOT NULL,
    result text CHECK (result IN ('reversal', 'refund', 'return', 'chargeback', 'adjustment',
        'delivered', 'refused', 'withdrawn')),
    result_amount bigint,
    reason_code text,
    decided_by text,
    decided_second text,
    decided_at timestamptz,
    -- `support.fourEyesAmount` when it was decided.
    four_eyes_above bigint,
    appeal_window interval CHECK (appeal_window BETWEEN interval '14 days' AND interval '90 days'),
    execution_due_at timestamptz,
    overdue_at timestamptz,
    execution_raised_at timestamptz,
    credit_asked_at timestamptz,
    credit_late_at timestamptz,
    provisional_alerted_at timestamptz,
    closed_at timestamptz,
    queue_item text NOT NULL CHECK (queue_item <> ''),
    -- What the system prepares for staff to approve (SUP-071).
    prepared_result text CHECK (prepared_result = 'reversal'),
    -- The dispute of `cards` that this one follows (SUP-074).
    card_dispute_ref text CHECK (char_length(card_dispute_ref) BETWEEN 1 AND 100),
    step_by text NOT NULL CHECK (step_by <> ''),
    step_reason text,
    cause_id uuid NOT NULL,
    CHECK (other_party_id IS DISTINCT FROM party_id),
    CHECK (NOT after_report OR borne_max = 0),
    CHECK (result_amount IS NULL OR result_amount BETWEEN 0 AND amount),
    CHECK (result IS NULL OR result IN ('delivered', 'withdrawn')
        OR (result = 'refused') = (result_amount = 0)),
    CHECK (state <> 'decided' OR (result IS NOT NULL AND result_amount IS NOT NULL
        AND reason_code IS NOT NULL AND decided_at IS NOT NULL AND decided_by IS NOT NULL
        AND appeal_window IS NOT NULL)),
    -- A second person above the limit and always for `not_me` (SUP-067).
    CHECK (decided_by IS NULL OR (decided_second IS DISTINCT FROM decided_by
        AND (decided_second IS NOT NULL
            OR (kind <> 'not_me' AND coalesce(amount <= four_eyes_above, false))))),
    -- The results of each kind (§15).
    CHECK (result IS NULL OR result IN ('refused', 'withdrawn') OR CASE kind
        WHEN 'not_me' THEN result IN ('reversal', 'return', 'chargeback', 'adjustment')
        WHEN 'wrong_amount' THEN result IN ('reversal', 'refund', 'adjustment')
        WHEN 'twice' THEN result IN ('reversal', 'refund', 'chargeback')
        WHEN 'not_received' THEN result IN ('return', 'reversal', 'adjustment')
        WHEN 'not_delivered' THEN result IN ('delivered', 'reversal', 'refund')
        WHEN 'failed_but_charged' THEN result IN ('reversal', 'adjustment')
        WHEN 'wrong_receiver' THEN result IN ('return', 'reversal')
        WHEN 'no_cash_from_agent' THEN result IN ('reversal', 'adjustment')
        WHEN 'cash_wrong_at_agent' THEN result IN ('reversal', 'adjustment')
        WHEN 'goods_or_service' THEN result IN ('refund', 'chargeback')
        WHEN 'refund_missing' THEN result IN ('refund', 'chargeback')
        ELSE result IN ('chargeback', 'reversal', 'adjustment') END),
    CHECK (kind <> 'wrong_receiver' OR result IS DISTINCT FROM 'reversal'
        OR other_accepts IS TRUE),
    -- The customer bears no more than the cap, and nothing after the report (SUP-092).
    CHECK (kind <> 'not_me' OR decided_by IS NULL OR (result = 'refused' AND NOT after_report)
        OR coalesce(amount - result_amount <= coalesce(borne_max, 0), false)));
-- One movement has one dispute that is not closed (SUP-061).
CREATE UNIQUE INDEX dispute_open ON support.dispute (movement_id) WHERE state <> 'closed';
CREATE UNIQUE INDEX dispute_number ON support.dispute (number);
-- An event that comes again opens nothing again (SUP-071, 072, 074).
CREATE UNIQUE INDEX dispute_system ON support.dispute (movement_id, kind) WHERE source = 'system';
CREATE UNIQUE INDEX dispute_card ON support.dispute (card_dispute_ref);
CREATE INDEX dispute_movement ON support.dispute (movement_id);
CREATE INDEX dispute_owner ON support.dispute (owner, id DESC);
CREATE INDEX dispute_other ON support.dispute (other_party_id, id DESC);
CREATE INDEX dispute_party ON support.dispute (party_id, created_at);
CREATE INDEX dispute_collecting ON support.dispute (id) WHERE state = 'collecting';
CREATE INDEX dispute_waiting ON support.dispute (other_due_at)
    WHERE state = 'waiting_other_side';
CREATE INDEX dispute_decided ON support.dispute (decided_at) WHERE state = 'decided';
CREATE INDEX dispute_due ON support.dispute (due_at)
    WHERE state NOT IN ('decided', 'closed') AND overdue_at IS NULL;
CREATE INDEX dispute_credit ON support.dispute (credit_ask_at)
    WHERE state NOT IN ('decided', 'closed') AND credit_late_at IS NULL;
CREATE INDEX dispute_provisional ON support.dispute (provisional_due_at)
    WHERE state NOT IN ('decided', 'closed') AND provisional_alerted_at IS NULL;
SELECT kit.keep('support.dispute', 'passing');
-- A dispute is made only by the function below.
REVOKE INSERT, DELETE ON support.dispute FROM support_write;

CREATE TABLE support.dispute_evidence (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    dispute_id uuid NOT NULL REFERENCES support.dispute (id),
    kind text NOT NULL CHECK (kind ~ '^[a-z_]{1,40}$'),
    source text NOT NULL CHECK (source ~ '^[a-z][a-z_-]{1,30}$'),
    at timestamptz NOT NULL,
    reference text NOT NULL CHECK (char_length(reference) BETWEEN 1 AND 200),
    collected_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL);
CREATE INDEX evidence_dispute ON support.dispute_evidence (dispute_id);
SELECT kit.keep('support.dispute_evidence', 'passing');
REVOKE UPDATE, DELETE ON support.dispute_evidence FROM support_write;
CREATE TRIGGER guard BEFORE UPDATE ON support.dispute_evidence
    FOR EACH ROW EXECUTE FUNCTION support.guard_step();

-- What the owner of the money is asked for. One row for each act of a dispute and round: a
-- repeat asks for the same and never pays twice.
CREATE TABLE support.dispute_money (
    dispute_id uuid NOT NULL REFERENCES support.dispute (id),
    act text NOT NULL CHECK (act IN ('reversal', 'refund', 'return', 'chargeback', 'adjustment',
        'provisional_credit', 'dispute_credit', 'take_back_provisional', 'take_back_credit')),
    round integer NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    asked_by text,
    approved_by text,
    movement_id uuid,
    state text NOT NULL DEFAULT 'asked' CHECK (state IN ('asked', 'done', 'refused')),
    asked_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    -- The notice before a credit is taken back (SUP-065).
    told_at timestamptz,
    confirmed_at timestamptz,
    tried_at timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (dispute_id, act, round),
    CHECK (state <> 'done' OR movement_id IS NOT NULL),
    CHECK (act <> 'provisional_credit' OR (asked_by IS NOT NULL
        AND approved_by IS DISTINCT FROM asked_by AND (state <> 'done' OR approved_by IS NOT NULL))),
    CHECK (act NOT IN ('take_back_provisional', 'take_back_credit') OR state <> 'done'
        OR told_at IS NOT NULL),
    CHECK (confirmed_at IS NULL OR state = 'done'));
CREATE INDEX money_open ON support.dispute_money (tried_at NULLS FIRST, asked_at)
    WHERE state = 'asked' OR (state = 'done' AND confirmed_at IS NULL);
CREATE INDEX money_movement ON support.dispute_money (movement_id);
SELECT kit.keep('support.dispute_money', 'passing');
REVOKE DELETE ON support.dispute_money FROM support_write;

-- What still has to reach staff, another part or a party.
CREATE TABLE support.dispute_outbox (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    dispute_id uuid NOT NULL REFERENCES support.dispute (id),
    kind text NOT NULL CHECK (kind IN ('queue', 'withdraw', 'protect', 'other_side', 'tell')),
    code text NOT NULL CHECK (code ~ '^[a-z_]{1,40}$'),
    priority text NOT NULL DEFAULT 'normal' CHECK (priority IN ('critical', 'high', 'normal')),
    attempts integer NOT NULL DEFAULT 0,
    delivered_at timestamptz,
    tried_at timestamptz,
    cause_id uuid NOT NULL);
CREATE INDEX dispute_outbox_waiting ON support.dispute_outbox (tried_at NULLS FIRST, (kind <> 'protect'), id)
    WHERE delivered_at IS NULL;
CREATE INDEX dispute_outbox_dispute ON support.dispute_outbox (dispute_id);
SELECT kit.keep('support.dispute_outbox', 'passing');
REVOKE DELETE ON support.dispute_outbox FROM support_write;

CREATE FUNCTION support.guard_dispute() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_paid bigint;
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.state <> 'closed' THEN
            RAISE EXCEPTION 'an open case is not deleted' USING ERRCODE = 'WC003';
        END IF;
        RETURN OLD;
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'opened' OR NEW.round <> 0 OR NEW.result IS NOT NULL
            OR NEW.decided_by IS NOT NULL OR NEW.new_due_at IS NOT NULL
            OR NEW.opened_at > transaction_timestamp() + interval '5 minutes'
            OR NEW.created_at <> transaction_timestamp() THEN
            RAISE EXCEPTION 'a dispute begins opened' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.source = 'customer'
            AND NEW.movement_at
                < transaction_timestamp() - make_interval(days => NEW.window_days) THEN
            RAISE EXCEPTION 'a dispute is opened within its window' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.number, NEW.owner, NEW.party_id, NEW.opened_by, NEW.movement_id,
            NEW.other_party_id, NEW.source, NEW.kind, NEW.answers, NEW.amount, NEW.currency,
            NEW.movement_at, NEW.window_days, NEW.longest_days, NEW.business_days, NEW.opened_at,
            NEW.created_at, NEW.due_at, NEW.other_time, NEW.credit_ask_at, NEW.credit_due_at, NEW.credit_max,
            NEW.borne_max, NEW.after_report, NEW.at_agent, NEW.provisional_max, NEW.provisional_due_at)
        IS DISTINCT FROM
        (OLD.id, OLD.number, OLD.owner, OLD.party_id, OLD.opened_by, OLD.movement_id,
            OLD.other_party_id, OLD.source, OLD.kind, OLD.answers, OLD.amount, OLD.currency,
            OLD.movement_at, OLD.window_days, OLD.longest_days, OLD.business_days, OLD.opened_at,
            OLD.created_at, OLD.due_at, OLD.other_time, OLD.credit_ask_at, OLD.credit_due_at, OLD.credit_max,
            OLD.borne_max, OLD.after_report, OLD.at_agent, OLD.provisional_max, OLD.provisional_due_at) THEN
        RAISE EXCEPTION 'what a dispute was opened with and its dates stay'
            USING ERRCODE = 'WC003';
    END IF;
    IF NEW.prepared_result IS DISTINCT FROM OLD.prepared_result
        OR (OLD.card_dispute_ref IS NOT NULL
            AND NEW.card_dispute_ref IS DISTINCT FROM OLD.card_dispute_ref) THEN
        RAISE EXCEPTION 'what was prepared and the card dispute stay' USING ERRCODE = 'WC003';
    END IF;
    IF (OLD.new_due_at IS NOT NULL AND NEW.new_due_at IS DISTINCT FROM OLD.new_due_at)
        OR (OLD.overdue_at IS NOT NULL AND NEW.overdue_at IS DISTINCT FROM OLD.overdue_at)
        OR (NEW.other_due_at IS DISTINCT FROM OLD.other_due_at AND OLD.other_due_at IS NOT NULL)
        OR (NEW.other_accepts IS DISTINCT FROM OLD.other_accepts
            AND (OLD.other_accepts IS NOT NULL OR OLD.state <> 'waiting_other_side')) THEN
        RAISE EXCEPTION 'a date or a statement of a dispute stays' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'closed' THEN
        RAISE EXCEPTION 'closed is final' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> 'decided' AND NOT (NEW.state = 'closed' AND OLD.state <> 'decided') THEN
        IF (NEW.result, NEW.result_amount, NEW.reason_code, NEW.decided_by, NEW.decided_second,
                NEW.decided_at, NEW.four_eyes_above, NEW.appeal_window, NEW.round)
            IS DISTINCT FROM (OLD.result, OLD.result_amount, OLD.reason_code, OLD.decided_by,
                OLD.decided_second, OLD.decided_at, OLD.four_eyes_above, OLD.appeal_window,
                OLD.round) THEN
            RAISE EXCEPTION 'a result is set only by a decision' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    IF NEW.state = OLD.state THEN
        IF OLD.state = 'decided' AND (NEW.result, NEW.result_amount, NEW.reason_code,
                NEW.decided_by, NEW.decided_second, NEW.decided_at, NEW.four_eyes_above,
                NEW.appeal_window, NEW.round, NEW.execution_due_at)
            IS DISTINCT FROM (OLD.result, OLD.result_amount, OLD.reason_code, OLD.decided_by,
                OLD.decided_second, OLD.decided_at, OLD.four_eyes_above, OLD.appeal_window,
                OLD.round, OLD.execution_due_at) THEN
            RAISE EXCEPTION 'a decision stays' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (OLD.state, NEW.state) NOT IN (
        ('opened', 'collecting'), ('collecting', 'waiting_other_side'),
        ('collecting', 'deciding'), ('waiting_other_side', 'deciding'), ('deciding', 'decided'),
        ('decided', 'appealed'), ('appealed', 'deciding'), ('decided', 'closed'),
        ('opened', 'closed'), ('collecting', 'closed'), ('waiting_other_side', 'closed'),
        ('deciding', 'closed')) THEN
        RAISE EXCEPTION 'a dispute does not go from % to %', OLD.state, NEW.state
            USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'waiting_other_side' THEN
        IF NEW.other_party_id IS NULL OR NEW.other_time IS NULL THEN
            RAISE EXCEPTION 'there is no other side to hear' USING ERRCODE = 'WC003';
        END IF;
        NEW.other_due_at := transaction_timestamp() + NEW.other_time;
    ELSIF NEW.state = 'decided' THEN
        IF NEW.round <> OLD.round + 1 OR EXISTS (SELECT 1 FROM support.case_step AS s
                WHERE s.subject_id = NEW.id AND s.step IN ('decided', 'approved')
                    AND s.actor IN (NEW.decided_by, NEW.decided_second)) THEN
            RAISE EXCEPTION 'who decided before does not decide again' USING ERRCODE = 'WC003';
        END IF;
        SELECT coalesce(sum(m.amount), 0) INTO v_paid FROM support.dispute_money AS m
            WHERE m.dispute_id = NEW.id AND m.state = 'done' AND m.act IN
                ('reversal', 'refund', 'return', 'chargeback', 'adjustment');
        -- No second route while the first is unknown, and nothing paid is taken away here.
        IF NEW.result_amount < v_paid OR EXISTS (SELECT 1 FROM support.dispute_money AS m
                WHERE m.dispute_id = NEW.id AND m.act IN
                    ('reversal', 'refund', 'return', 'chargeback', 'adjustment')
                    AND (m.state = 'asked' OR (m.state = 'done' AND m.confirmed_at IS NULL))) THEN
            RAISE EXCEPTION 'the result carried out so far stands in the way'
                USING ERRCODE = 'WC003';
        END IF;
        NEW.decided_at := transaction_timestamp();
    ELSIF NEW.state = 'appealed' THEN
        IF (OLD.decided_at + OLD.appeal_window > transaction_timestamp()) IS NOT TRUE
            OR EXISTS (SELECT 1 FROM support.case_step AS s WHERE s.subject_id = NEW.id
                AND s.step = 'appealed' AND s.reason = NEW.step_reason) THEN
            RAISE EXCEPTION 'a side appeals once and in time' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.state = 'closed' THEN
        IF OLD.state = 'decided' THEN
            IF (OLD.decided_at + OLD.appeal_window <= transaction_timestamp()) IS NOT TRUE
                OR EXISTS (SELECT 1 FROM support.dispute_money AS m WHERE m.dispute_id = NEW.id
                    AND (m.state <> 'done' OR m.confirmed_at IS NULL)
                    AND m.act IN ('reversal', 'refund', 'return', 'chargeback', 'adjustment')) THEN
                RAISE EXCEPTION 'a dispute closes when carried out and after the appeal window'
                    USING ERRCODE = 'WC003';
            END IF;
        ELSIF (NEW.result IN ('withdrawn', 'delivered') AND OLD.round = 0
                AND NEW.round = 0 AND NEW.decided_by IS NULL) IS NOT TRUE THEN
            RAISE EXCEPTION 'only withdrawn or delivered closes without a decision'
                USING ERRCODE = 'WC003';
        END IF;
        NEW.closed_at := transaction_timestamp();
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE OR DELETE ON support.dispute
    FOR EACH ROW EXECUTE FUNCTION support.guard_dispute();

CREATE FUNCTION support.note_dispute_step() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' OR NEW.state <> OLD.state THEN
        INSERT INTO support.case_step (subject_id, subject_kind, step, actor, reason)
        VALUES (NEW.id, 'dispute', NEW.state, NEW.step_by, NEW.step_reason);
        IF NEW.state = 'decided' AND NEW.decided_second IS NOT NULL THEN
            INSERT INTO support.case_step (subject_id, subject_kind, step, actor)
            VALUES (NEW.id, 'dispute', 'approved', NEW.decided_second);
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER note_step AFTER INSERT OR UPDATE OF state ON support.dispute
    FOR EACH ROW EXECUTE FUNCTION support.note_dispute_step();

-- Money moves only as the dispute allows it, and never more than the movement.
CREATE FUNCTION support.guard_dispute_money() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d support.dispute;
    v_other bigint;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF (NEW.dispute_id, NEW.act, NEW.round, NEW.amount, NEW.asked_by, NEW.asked_at)
                IS DISTINCT FROM
                (OLD.dispute_id, OLD.act, OLD.round, OLD.amount, OLD.asked_by, OLD.asked_at)
            OR (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id)
            OR (OLD.approved_by IS NOT NULL AND NEW.approved_by IS DISTINCT FROM OLD.approved_by)
            OR (OLD.told_at IS NOT NULL AND NEW.told_at IS DISTINCT FROM OLD.told_at)
            OR (OLD.confirmed_at IS NOT NULL
                AND NEW.confirmed_at IS DISTINCT FROM OLD.confirmed_at)
            OR (NEW.state <> OLD.state AND OLD.state <> 'asked') THEN
            RAISE EXCEPTION 'what was asked and answered stays' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.state <> 'asked' OR NEW.movement_id IS NOT NULL OR NEW.approved_by IS NOT NULL
        OR NEW.confirmed_at IS NOT NULL OR NEW.told_at IS NOT NULL THEN
        RAISE EXCEPTION 'money is first asked for' USING ERRCODE = 'WC003';
    END IF;
    SELECT x.* INTO d FROM support.dispute AS x WHERE x.id = NEW.dispute_id FOR UPDATE;
    PERFORM pg_advisory_xact_lock(7503, hashtext(d.movement_id::text));
    IF NEW.act IN ('reversal', 'refund', 'return', 'chargeback', 'adjustment') THEN
        SELECT coalesce(sum(m.amount), 0) INTO v_other FROM support.dispute_money AS m
            WHERE m.dispute_id = d.id AND m.state = 'done' AND m.act IN
                ('reversal', 'refund', 'return', 'chargeback', 'adjustment');
        IF d.state <> 'decided' OR NEW.act IS DISTINCT FROM d.result OR NEW.round <> d.round
            OR NEW.amount IS DISTINCT FROM d.result_amount - v_other THEN
            RAISE EXCEPTION 'only the decided result is carried out' USING ERRCODE = 'WC003';
        END IF;
        SELECT coalesce(sum(m.amount), 0) INTO v_other FROM support.dispute_money AS m
            JOIN support.dispute AS x ON x.id = m.dispute_id
            WHERE x.movement_id = d.movement_id AND m.state <> 'refused' AND m.act IN
                ('reversal', 'refund', 'return', 'chargeback', 'adjustment');
    ELSIF NEW.act IN ('provisional_credit', 'dispute_credit') THEN
        IF d.state IN ('decided', 'closed') OR d.round <> 0 OR NEW.round <> 0 THEN
            RAISE EXCEPTION 'a credit comes before the decision' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.act = 'provisional_credit'
            AND (NEW.amount <= d.provisional_max) IS NOT TRUE THEN
            RAISE EXCEPTION 'no provisional credit of this amount' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.act = 'dispute_credit' AND (d.kind IN ('not_me', 'failed_but_charged')
                AND d.credit_due_at <= transaction_timestamp()
                AND NEW.amount <= d.credit_max) IS NOT TRUE THEN
            RAISE EXCEPTION 'no credit by rule' USING ERRCODE = 'WC003';
        END IF;
        SELECT coalesce(sum(m.amount), 0) INTO v_other FROM support.dispute_money AS m
            WHERE m.dispute_id = d.id AND m.state <> 'refused'
                AND m.act IN ('provisional_credit', 'dispute_credit');
    ELSE
        IF d.result IS NULL OR NOT EXISTS (SELECT 1 FROM support.dispute_money AS m
                WHERE m.dispute_id = d.id AND m.state = 'done' AND m.amount = NEW.amount
                    AND m.act = CASE NEW.act WHEN 'take_back_provisional'
                        THEN 'provisional_credit' ELSE 'dispute_credit' END) THEN
            RAISE EXCEPTION 'only a booked credit is taken back' USING ERRCODE = 'WC003';
        END IF;
        v_other := 0;
    END IF;
    IF v_other + NEW.amount > d.amount THEN
        RAISE EXCEPTION 'never more than the movement' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON support.dispute_money
    FOR EACH ROW EXECUTE FUNCTION support.guard_dispute_money();

-- One open dispute for a movement, also for two at once (SUP-061). Many of one party in a day
-- share one queue item and are never refused (SUP-090).
CREATE FUNCTION support.open_dispute(p_row jsonb, p_rate bigint,
    OUT outcome text, OUT open_number text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v support.dispute;
BEGIN
    v := jsonb_populate_record(NULL::support.dispute, p_row);
    PERFORM pg_advisory_xact_lock(7502, hashtext(v.party_id::text));
    PERFORM pg_advisory_xact_lock(7503, hashtext(v.movement_id::text));
    IF EXISTS (SELECT 1 FROM support.dispute AS d
            WHERE d.card_dispute_ref = v.card_dispute_ref)
        OR (v.source = 'system' AND EXISTS (SELECT 1 FROM support.dispute AS d
            WHERE d.movement_id = v.movement_id AND d.kind = v.kind AND d.source = 'system')) THEN
        outcome := 'had';
        RETURN;
    END IF;
    SELECT d.number INTO open_number FROM support.dispute AS d
        WHERE d.movement_id = v.movement_id AND d.state <> 'closed';
    IF FOUND THEN
        -- The card dispute follows the one that is open: one movement has one.
        UPDATE support.dispute SET card_dispute_ref = v.card_dispute_ref
            WHERE movement_id = v.movement_id AND state <> 'closed'
                AND card_dispute_ref IS NULL AND v.card_dispute_ref IS NOT NULL;
        outcome := 'open';
        RETURN;
    END IF;
    v.created_at := transaction_timestamp();
    v.state := 'opened';
    v.round := 0;
    v.queue_item := 'dsp:' || v.id;
    IF (SELECT count(*) FROM support.complaint AS c WHERE c.party_id = v.party_id
                AND c.created_at > transaction_timestamp() - interval '24 hours')
            + (SELECT count(*) FROM support.dispute AS d WHERE d.party_id = v.party_id
                AND d.created_at > transaction_timestamp() - interval '24 hours') >= p_rate THEN
        v.queue_item := 'rate:' || v.owner || ':'
            || to_char(transaction_timestamp() AT TIME ZONE 'UTC', 'YYYY-MM-DD');
    END IF;
    INSERT INTO support.dispute SELECT v.*;
    UPDATE support.dispute SET state = 'collecting' WHERE id = v.id;
    INSERT INTO support.dispute_outbox (dispute_id, kind, code)
    VALUES (v.id, 'queue', 'dispute_opened');
    outcome := 'done';
END;
$$;
GRANT EXECUTE ON FUNCTION support.open_dispute(jsonb, bigint) TO support_write;

CREATE INDEX dispute_group ON support.dispute (queue_item)
    WHERE state NOT IN ('decided', 'closed');
