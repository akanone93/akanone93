-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Repayment and what follows it: shorter terms (LND-070), cancellation (LND-071, 073),
-- repayments at a lender (LND-069).

-- A schedule after the first, with the one that it replaced.
CREATE TABLE lending.reschedule (
    loan_id text NOT NULL REFERENCES lending.loan (id),
    version integer NOT NULL CHECK (version > 1),
    cause text NOT NULL CHECK (cause IN ('prepayment', 'hardship', 'advance_due')),
    rows jsonb NOT NULL,
    replaced jsonb NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (loan_id, version)
);
SELECT kit.keep('lending.reschedule', 'history');

CREATE OR REPLACE FUNCTION lending.guard_loan() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'accepted' OR NEW.outstanding <> NEW.principal
            OR (NEW.interest_due, NEW.penalty_due, NEW.costs_due) <> (0, 0, 0)
            OR NEW.movement_id IS NOT NULL OR NEW.auto_state <> 'off' OR NOT EXISTS (
                SELECT 1 FROM lending.offer AS o
                    JOIN lending.application AS a ON a.id = o.application_id
                WHERE o.application_id = NEW.application_id AND o.version = NEW.offer_version
                    AND o.accepted_at IS NOT NULL AND a.state = 'accepted'
                    AND o.amount_minor = NEW.principal AND o.currency = NEW.currency
                    AND a.borrower = NEW.borrower AND a.payout_target = NEW.payout_target) THEN
            RAISE EXCEPTION 'a loan follows an accepted offer' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.application_id, NEW.offer_version, NEW.borrower, NEW.party_id,
            NEW.currency, NEW.principal, NEW.paid_out, NEW.total_cost, NEW.payout_target)
        IS DISTINCT FROM (OLD.id, OLD.application_id, OLD.offer_version, OLD.borrower,
            OLD.party_id, OLD.currency, OLD.principal, OLD.paid_out, OLD.total_cost,
            OLD.payout_target) THEN
        RAISE EXCEPTION 'what a loan is made of stays' USING ERRCODE = 'WC003';
    END IF;
    -- Balances change only from the trigger of an accrual or an allocation: a statement of
    -- its own is at the depth of one.
    IF pg_trigger_depth() < 2 AND (NEW.outstanding, NEW.interest_due, NEW.penalty_due,
            NEW.costs_due, NEW.accrued_to, NEW.period_fraction, NEW.period_posted,
            NEW.monthly_load)
        IS DISTINCT FROM (OLD.outstanding, OLD.interest_due, OLD.penalty_due, OLD.costs_due,
            OLD.accrued_to, OLD.period_fraction, OLD.period_posted, OLD.monthly_load) THEN
        RAISE EXCEPTION 'a balance follows a booked row' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
        ('accepted', 'disbursing'), ('disbursing', 'active'), ('disbursing', 'cancelled'),
        ('active', 'overdue'), ('restructured', 'overdue'), ('overdue', 'active'),
        ('overdue', 'restructured'), ('active', 'restructured'), ('active', 'repaid'),
        ('overdue', 'repaid'), ('restructured', 'repaid'), ('active', 'cancelled'),
        ('overdue', 'cancelled'), ('restructured', 'cancelled'), ('overdue', 'written_off'),
        ('restructured', 'written_off'), ('active', 'written_off'),
        ('written_off', 'cancelled')) THEN
        RAISE EXCEPTION 'no such change of state' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id THEN
        RAISE EXCEPTION 'a loan is paid out once' USING ERRCODE = 'WC003';
    END IF;
    -- A paid loan gets another schedule only from the row of a reschedule (LND-070, 092).
    IF OLD.disbursed_on IS NOT NULL AND (NEW.disbursed_on IS DISTINCT FROM OLD.disbursed_on
            OR (NEW.schedule IS DISTINCT FROM OLD.schedule AND pg_trigger_depth() < 2)) THEN
        RAISE EXCEPTION 'the schedule of a paid loan stays' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'disbursing' AND NEW.state = 'active' THEN
        NEW.accrued_to := NEW.disbursed_on;
    END IF;
    IF OLD.state = 'disbursing' AND NEW.state = 'cancelled' THEN
        NEW.outstanding := 0;
    END IF;
    NEW.version := OLD.version + 1;
    RETURN NEW;
END;
$$;

CREATE FUNCTION lending.apply_reschedule() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.loan;
BEGIN
    SELECT l.* INTO held FROM lending.loan AS l WHERE l.id = NEW.loan_id FOR UPDATE;
    NEW.version := 2 + (SELECT count(*) FROM lending.reschedule AS r
        WHERE r.loan_id = NEW.loan_id);
    NEW.replaced := held.schedule;
    -- The new rows repay exactly what was lent: what is paid stays paid.
    IF held.state NOT IN ('active', 'overdue', 'restructured')
        OR held.principal IS DISTINCT FROM
            (SELECT sum((r ->> 'principal')::bigint) FROM jsonb_array_elements(NEW.rows) AS r)
        OR EXISTS (SELECT 1 FROM jsonb_array_elements(NEW.rows) AS r
            WHERE (r ->> 'principal')::bigint < 0 OR (r ->> 'interest')::bigint < 0
                OR (r ->> 'fees')::bigint < 0) THEN
        RAISE EXCEPTION 'no such schedule' USING ERRCODE = 'WC003';
    END IF;
    UPDATE lending.loan SET schedule = NEW.rows WHERE id = NEW.loan_id;
    RETURN NEW;
END;
$$;
CREATE TRIGGER apply BEFORE INSERT ON lending.reschedule
    FOR EACH ROW EXECUTE FUNCTION lending.apply_reschedule();
ALTER TABLE lending.reschedule ENABLE ALWAYS TRIGGER apply;

-- A notice of cancellation with its quote (LND-071). The customer is told before the time to
-- return the money ends and after it (LND-073).
CREATE TABLE lending.cancellation (
    loan_id text NOT NULL REFERENCES lending.loan (id),
    notice_on date NOT NULL,
    return_by date NOT NULL,
    principal bigint NOT NULL CHECK (principal >= 0),
    fee_back bigint NOT NULL CHECK (fee_back >= 0),
    interest bigint NOT NULL CHECK (interest >= 0),
    total bigint NOT NULL CHECK (total > 0),
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'done', 'lapsed')),
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    told boolean NOT NULL DEFAULT false,
    told_after boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    PRIMARY KEY (loan_id, notice_on),
    CHECK (return_by > notice_on),
    CHECK (total = principal - fee_back + interest),
    CHECK ((state = 'done') = (movement_id IS NOT NULL))
);
CREATE UNIQUE INDEX cancellation_open ON lending.cancellation (loan_id) WHERE state = 'open';
CREATE INDEX cancellation_untold ON lending.cancellation (loan_id, notice_on)
    WHERE NOT told OR (state = 'lapsed' AND NOT told_after);
CREATE INDEX cancellation_due ON lending.cancellation (return_by) WHERE state = 'open';
SELECT kit.keep('lending.cancellation', 'state');

CREATE FUNCTION lending.guard_cancellation() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.loan;
    days integer;
BEGIN
    SELECT l.* INTO held FROM lending.loan AS l WHERE l.id = NEW.loan_id FOR UPDATE;
    IF TG_OP = 'INSERT' THEN
        SELECT o.cancellation_days INTO days FROM lending.offer AS o
        WHERE o.application_id = held.application_id AND o.version = held.offer_version;
        -- Within the period only, and no other cost than what is lent and used.
        IF NEW.state <> 'open' OR held.state NOT IN ('active', 'overdue')
            OR NEW.notice_on < held.disbursed_on OR NEW.notice_on - held.disbursed_on > days
            OR NEW.principal <> held.outstanding
            OR NEW.fee_back <> held.principal - held.paid_out
            OR NEW.interest < held.interest_due THEN
            RAISE EXCEPTION 'no such cancellation' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.loan_id, NEW.notice_on, NEW.return_by, NEW.fee_back)
            IS DISTINCT FROM (OLD.loan_id, OLD.notice_on, OLD.return_by, OLD.fee_back)
        OR NEW.principal > OLD.principal OR NEW.interest > OLD.interest
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN
            (('open', 'done'), ('open', 'lapsed'), ('lapsed', 'done')))
        OR (NEW.state = 'done' AND held.state NOT IN ('active', 'overdue')) THEN
        RAISE EXCEPTION 'a notice stays as given' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON lending.cancellation
    FOR EACH ROW EXECUTE FUNCTION lending.guard_cancellation();
ALTER TABLE lending.cancellation ENABLE ALWAYS TRIGGER guard;

ALTER TABLE lending.posting DROP CONSTRAINT posting_origin_check;
ALTER TABLE lending.posting ADD CONSTRAINT posting_origin_check
    CHECK (origin IN ('interest', 'fee', 'penalty', 'writeoff', 'cancel'));

-- The money is back: the loan ends, and the books get the interest of the quote and lose
-- what was charged beside it.
CREATE FUNCTION lending.follow_cancellation() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.loan;
    rest bigint;
BEGIN
    IF NEW.state = 'done' AND OLD.state <> 'done' THEN
        SELECT l.* INTO held FROM lending.loan AS l WHERE l.id = NEW.loan_id FOR UPDATE;
        rest := NEW.interest - held.interest_due - held.penalty_due - held.costs_due;
        UPDATE lending.loan SET state = 'cancelled', outstanding = 0, interest_due = 0,
            penalty_due = 0, costs_due = 0,
            auto_state = CASE WHEN auto_state = 'on' THEN 'ending' ELSE auto_state END
        WHERE id = NEW.loan_id;
        IF rest <> 0 THEN
            INSERT INTO lending.posting (loan_id, origin, number, account, amount)
            VALUES (NEW.loan_id, 'cancel', 1, 'income', rest);
        END IF;
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER follow AFTER UPDATE ON lending.cancellation
    FOR EACH ROW EXECUTE FUNCTION lending.follow_cancellation();
ALTER TABLE lending.cancellation ENABLE ALWAYS TRIGGER follow;

-- What is paid after a notice lessens what the notice still asks for.
CREATE FUNCTION lending.lessen_cancellation() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE lending.cancellation AS c SET
        principal = CASE WHEN v.total > 0 THEN v.principal ELSE c.principal END,
        interest = CASE WHEN v.total > 0 THEN v.interest ELSE c.interest END,
        total = CASE WHEN v.total > 0 THEN v.total ELSE c.total END,
        state = CASE WHEN v.total > 0 THEN c.state ELSE 'lapsed' END
    FROM (SELECT n.loan_id, n.notice_on,
            greatest(n.principal - NEW.principal, 0) AS principal,
            greatest(n.interest - NEW.interest, 0) AS interest,
            greatest(n.principal - NEW.principal, 0) - n.fee_back
                + greatest(n.interest - NEW.interest, 0) AS total
        FROM lending.cancellation AS n
        WHERE n.loan_id = NEW.loan_id AND n.state = 'open') AS v
    WHERE c.loan_id = v.loan_id AND c.notice_on = v.notice_on;
    RETURN NULL;
END;
$$;
CREATE TRIGGER lessen AFTER INSERT ON lending.allocation
    FOR EACH ROW EXECUTE FUNCTION lending.lessen_cancellation();
ALTER TABLE lending.allocation ENABLE ALWAYS TRIGGER lessen;

-- A repayment of a loan that a lender keeps: asked of it once, booked only when it has
-- accepted (LND-069).
CREATE TABLE lending.provider_repayment (
    movement_id text PRIMARY KEY CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    loan_id text NOT NULL REFERENCES lending.loan (id),
    amount bigint NOT NULL CHECK (amount > 0),
    state text NOT NULL DEFAULT 'sending' CHECK (state IN ('sending', 'accepted', 'refused')),
    reported boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
CREATE INDEX provider_repayment_open ON lending.provider_repayment (movement_id)
    WHERE NOT reported;
SELECT kit.keep('lending.provider_repayment', 'state');

CREATE FUNCTION lending.guard_provider_repayment() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.movement_id, NEW.loan_id, NEW.amount)
            IS DISTINCT FROM (OLD.movement_id, OLD.loan_id, OLD.amount)
        OR (OLD.state <> 'sending' AND NEW.state <> OLD.state)
        OR (NEW.reported AND NEW.state = 'sending') OR (OLD.reported AND NOT NEW.reported) THEN
        RAISE EXCEPTION 'the answer of the lender stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON lending.provider_repayment
    FOR EACH ROW EXECUTE FUNCTION lending.guard_provider_repayment();
ALTER TABLE lending.provider_repayment ENABLE ALWAYS TRIGGER guard;

-- Help with a loan (LND-090, 092): one open request a loan; an option is proposed by one
-- person, approved by a second and accepted by the customer.
CREATE TABLE lending.hardship (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    loan_id text NOT NULL REFERENCES lending.loan (id),
    reason_code text NOT NULL CHECK (char_length(reason_code) <= 128),
    note_ref text CHECK (char_length(note_ref) <= 128),
    state text NOT NULL DEFAULT 'requested'
        CHECK (state IN ('requested', 'proposed', 'agreed', 'refused', 'lapsed')),
    answer_by date NOT NULL,
    option_code text CHECK (option_code IN ('lower_instalments', 'pause', 'longer_term')),
    version integer CHECK (version > 1),
    outstanding bigint CHECK (outstanding > 0),
    rows jsonb,
    proposed_by text CHECK (proposed_by ~ '^stf_'),
    approved_by text CHECK (approved_by ~ '^stf_'),
    cause_id uuid NOT NULL,
    CHECK (approved_by <> proposed_by),
    CHECK (state <> 'proposed' OR (rows IS NOT NULL AND proposed_by IS NOT NULL
        AND option_code IS NOT NULL AND version IS NOT NULL AND outstanding IS NOT NULL)),
    CHECK (state <> 'agreed' OR approved_by IS NOT NULL)
);
CREATE UNIQUE INDEX hardship_open ON lending.hardship (loan_id)
    WHERE state IN ('requested', 'proposed');
CREATE INDEX hardship_deadline ON lending.hardship (answer_by)
    WHERE state IN ('requested', 'proposed');
SELECT kit.keep('lending.hardship', 'state');

CREATE FUNCTION lending.guard_hardship() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'requested' OR NEW.rows IS NOT NULL OR NEW.proposed_by IS NOT NULL
            OR NEW.approved_by IS NOT NULL THEN
            RAISE EXCEPTION 'help is first asked' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.loan_id) IS DISTINCT FROM (OLD.id, OLD.loan_id)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('requested', 'proposed'), ('requested', 'refused'), ('requested', 'lapsed'),
            ('proposed', 'agreed'), ('proposed', 'refused'), ('proposed', 'lapsed')))
        -- What was proposed is what is approved and accepted.
        OR (OLD.state <> 'requested' AND (NEW.rows, NEW.proposed_by, NEW.version,
                NEW.outstanding, NEW.option_code)
            IS DISTINCT FROM (OLD.rows, OLD.proposed_by, OLD.version, OLD.outstanding,
                OLD.option_code))
        OR (OLD.approved_by IS NOT NULL AND NEW.approved_by IS DISTINCT FROM OLD.approved_by)
        -- Accepted only after the second person approved, in a step of its own.
        OR (NEW.state = 'agreed' AND OLD.approved_by IS NULL) THEN
        RAISE EXCEPTION 'no such step of help' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON lending.hardship
    FOR EACH ROW EXECUTE FUNCTION lending.guard_hardship();
ALTER TABLE lending.hardship ENABLE ALWAYS TRIGGER guard;

-- The agreed schedule replaces the old one, which is kept beside it; no further penalty.
CREATE FUNCTION lending.follow_hardship() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.loan;
BEGIN
    IF NEW.state = 'agreed' AND OLD.state <> 'agreed' THEN
        SELECT l.* INTO held FROM lending.loan AS l WHERE l.id = NEW.loan_id FOR UPDATE;
        -- A payment since the proposal makes it another loan than the one approved.
        IF held.outstanding <> NEW.outstanding OR held.frozen THEN
            RAISE EXCEPTION 'the option no longer fits' USING ERRCODE = 'WC003';
        END IF;
        INSERT INTO lending.reschedule (loan_id, cause, rows)
        VALUES (NEW.loan_id, 'hardship', NEW.rows);
        UPDATE lending.loan SET state = 'restructured', penalty_stopped = true,
            review_reason = NULL WHERE id = NEW.loan_id;
    ELSIF NEW.state IN ('refused', 'lapsed') AND OLD.state <> NEW.state THEN
        UPDATE lending.loan SET review_reason = NULL
        WHERE id = NEW.loan_id AND review_reason = 'hardship';
    ELSE
        UPDATE lending.loan SET review_reason = 'hardship'
        WHERE id = NEW.loan_id AND review_reason IS NULL;
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER follow AFTER UPDATE ON lending.hardship
    FOR EACH ROW EXECUTE FUNCTION lending.follow_hardship();
ALTER TABLE lending.hardship ENABLE ALWAYS TRIGGER follow;

CREATE FUNCTION lending.queue_hardship() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE lending.loan SET review_reason = 'hardship'
    WHERE id = NEW.loan_id AND review_reason IS NULL;
    RETURN NULL;
END;
$$;
CREATE TRIGGER queue AFTER INSERT ON lending.hardship
    FOR EACH ROW EXECUTE FUNCTION lending.queue_hardship();
ALTER TABLE lending.hardship ENABLE ALWAYS TRIGGER queue;

-- A schedule after hardship stands only on an agreed request with these rows.
CREATE FUNCTION lending.guard_agreed_schedule() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.cause = 'hardship' AND NOT EXISTS (SELECT 1 FROM lending.hardship AS h
        WHERE h.loan_id = NEW.loan_id AND h.state = 'agreed' AND h.rows = NEW.rows) THEN
        RAISE EXCEPTION 'three agree to a new schedule' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER agreed BEFORE INSERT ON lending.reschedule
    FOR EACH ROW EXECUTE FUNCTION lending.guard_agreed_schedule();
ALTER TABLE lending.reschedule ENABLE ALWAYS TRIGGER agreed;

-- The share of a paid batch that repays a merchant advance (LND-102): once for each batch,
-- and with what is still on its way never more than is owed.
CREATE TABLE lending.batch_debit (
    loan_id text NOT NULL REFERENCES lending.loan (id),
    batch_id text NOT NULL CHECK (char_length(batch_id) BETWEEN 1 AND 64),
    amount bigint NOT NULL CHECK (amount > 0),
    state text NOT NULL DEFAULT 'sent' CHECK (state IN ('sent', 'done', 'failed')),
    cause_id uuid NOT NULL,
    PRIMARY KEY (loan_id, batch_id)
);
CREATE INDEX batch_debit_open ON lending.batch_debit (loan_id, batch_id) WHERE state = 'sent';
SELECT kit.keep('lending.batch_debit', 'state');

CREATE FUNCTION lending.guard_batch_debit() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.loan;
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT l.* INTO held FROM lending.loan AS l WHERE l.id = NEW.loan_id FOR UPDATE;
        IF NEW.state <> 'sent' OR held.auto_state <> 'on'
            OR held.state NOT IN ('active', 'overdue', 'restructured')
            OR NEW.amount > held.outstanding + held.interest_due + held.penalty_due
                + held.costs_due - (SELECT coalesce(sum(d.amount), 0)
                    FROM lending.batch_debit AS d
                    WHERE d.loan_id = NEW.loan_id AND d.state = 'sent') THEN
            RAISE EXCEPTION 'no such debit of a batch' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.loan_id, NEW.batch_id, NEW.amount) IS DISTINCT FROM
            (OLD.loan_id, OLD.batch_id, OLD.amount)
        OR (OLD.state <> 'sent' AND NEW.state <> OLD.state) THEN
        RAISE EXCEPTION 'a debit of a batch stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON lending.batch_debit
    FOR EACH ROW EXECUTE FUNCTION lending.guard_batch_debit();
ALTER TABLE lending.batch_debit ENABLE ALWAYS TRIGGER guard;
