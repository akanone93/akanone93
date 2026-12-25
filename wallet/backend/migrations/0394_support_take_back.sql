-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A result that was paid and then changed by an appeal is taken back by a second movement by
-- rule; the first movement is never changed (ADR W-0022).
ALTER TABLE support.dispute_money DROP CONSTRAINT dispute_money_act_check;
ALTER TABLE support.dispute_money ADD CONSTRAINT dispute_money_act_check CHECK (act IN
    ('reversal', 'refund', 'return', 'chargeback', 'adjustment', 'provisional_credit',
    'dispute_credit', 'take_back_provisional', 'take_back_credit', 'take_back_result'));
-- The customer is told before anything is taken back (SUP-065).
ALTER TABLE support.dispute_money ADD CONSTRAINT result_taken_back_after_notice
    CHECK (act <> 'take_back_result' OR state <> 'done' OR told_at IS NOT NULL);

CREATE OR REPLACE FUNCTION support.guard_dispute_money() RETURNS trigger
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
        SELECT coalesce(sum(CASE WHEN m.act = 'take_back_result' THEN -m.amount
                ELSE m.amount END), 0) INTO v_other
            FROM support.dispute_money AS m
            WHERE m.dispute_id = d.id AND m.state = 'done' AND m.act IN
                ('reversal', 'refund', 'return', 'chargeback', 'adjustment', 'take_back_result');
        IF d.state <> 'decided' OR NEW.act IS DISTINCT FROM d.result OR NEW.round <> d.round
            OR NEW.amount IS DISTINCT FROM d.result_amount - v_other THEN
            RAISE EXCEPTION 'only the decided result is carried out' USING ERRCODE = 'WC003';
        END IF;
        -- What was paid counts until it is known to be taken back.
        SELECT coalesce(sum(CASE WHEN m.act <> 'take_back_result' THEN m.amount
                WHEN m.state = 'done' THEN -m.amount ELSE 0 END), 0) INTO v_other
            FROM support.dispute_money AS m
            JOIN support.dispute AS x ON x.id = m.dispute_id
            WHERE x.movement_id = d.movement_id AND m.state <> 'refused' AND m.act IN
                ('reversal', 'refund', 'return', 'chargeback', 'adjustment', 'take_back_result');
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
    ELSIF NEW.act = 'take_back_result' THEN
        -- Exactly what was paid above the result that an appeal left.
        SELECT coalesce(sum(CASE WHEN m.act = 'take_back_result' THEN -m.amount
                ELSE m.amount END), 0) INTO v_other
            FROM support.dispute_money AS m
            WHERE m.dispute_id = d.id AND m.state = 'done' AND m.act IN
                ('reversal', 'refund', 'return', 'chargeback', 'adjustment', 'take_back_result');
        IF d.state <> 'decided' OR NEW.round <> d.round OR d.round < 2
            OR NEW.amount IS DISTINCT FROM v_other - d.result_amount THEN
            RAISE EXCEPTION 'only what an appeal took away is taken back'
                USING ERRCODE = 'WC003';
        END IF;
        v_other := 0;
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
CREATE OR REPLACE FUNCTION support.guard_dispute() RETURNS trigger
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
        SELECT coalesce(sum(CASE WHEN m.act = 'take_back_result' THEN -m.amount
                ELSE m.amount END), 0) INTO v_paid
            FROM support.dispute_money AS m
            WHERE m.dispute_id = NEW.id AND m.state = 'done' AND m.act IN
                ('reversal', 'refund', 'return', 'chargeback', 'adjustment', 'take_back_result');
        -- No second route while the first is unknown; only after an appeal is less granted
        -- than was paid, and then a second movement takes the difference back.
        IF (NEW.result_amount < v_paid AND OLD.round = 0)
            OR EXISTS (SELECT 1 FROM support.dispute_money AS m
                WHERE m.dispute_id = NEW.id AND m.act IN ('reversal', 'refund', 'return',
                        'chargeback', 'adjustment', 'take_back_result')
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
                    AND m.act IN ('reversal', 'refund', 'return', 'chargeback', 'adjustment',
                        'take_back_result')) THEN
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
