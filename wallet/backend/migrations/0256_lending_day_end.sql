-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The day-end: arrears, penalties, what is still to be posted, reminders, contacts and the
-- allowance (LND-080..087).
ALTER TABLE lending.loan
    ADD COLUMN frozen boolean NOT NULL DEFAULT false,
    ADD COLUMN penalty_stopped boolean NOT NULL DEFAULT false,
    ADD COLUMN paused_until date,
    ADD COLUMN day_done date,
    ADD COLUMN days_late integer NOT NULL DEFAULT 0 CHECK (days_late >= 0),
    ADD COLUMN arrears_class text CHECK (arrears_class IN
        ('late_1_30', 'late_31_60', 'late_61_90', 'late_90_plus')),
    ADD COLUMN review_reason text CHECK (review_reason ~ '^[a-z_]{1,40}$');
CREATE INDEX loan_running ON lending.loan (id)
    WHERE state IN ('active', 'overdue', 'restructured');

CREATE FUNCTION lending.guard_arrears() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (OLD.frozen AND NOT NEW.frozen) OR (OLD.penalty_stopped AND NOT NEW.penalty_stopped)
        OR (OLD.day_done IS NOT NULL AND (NEW.day_done IS NULL OR NEW.day_done < OLD.day_done))
        OR (NEW.frozen AND NEW.auto_state = 'on') THEN
        RAISE EXCEPTION 'what has stopped or was done stays' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state IN ('active', 'repaid', 'cancelled') THEN
        NEW.days_late := 0;
        NEW.arrears_class := NULL;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER arrears BEFORE UPDATE ON lending.loan
    FOR EACH ROW EXECUTE FUNCTION lending.guard_arrears();
ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER arrears;

CREATE FUNCTION lending.guard_frozen_accrual() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT NEW.correction
        AND (SELECT l.frozen FROM lending.loan AS l WHERE l.id = NEW.loan_id) THEN
        RAISE EXCEPTION 'interest has stopped' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER frozen BEFORE INSERT ON lending.accrual
    FOR EACH ROW EXECUTE FUNCTION lending.guard_frozen_accrual();
ALTER TABLE lending.accrual ENABLE ALWAYS TRIGGER frozen;

-- `total` is all that was ever charged and not taken back.
CREATE TABLE lending.penalty (
    loan_id text NOT NULL REFERENCES lending.loan (id),
    number integer NOT NULL CHECK (number > 0),
    business_date date NOT NULL,
    base bigint NOT NULL CHECK (base >= 0),
    cap bigint NOT NULL CHECK (cap >= 0),
    fraction numeric(39, 0) NOT NULL CHECK (fraction >= 0),
    amount bigint NOT NULL,
    total bigint NOT NULL CHECK (total >= 0),
    correction boolean NOT NULL,
    charity boolean NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (loan_id, number)
);
SELECT kit.keep('lending.penalty', 'history');

CREATE FUNCTION lending.apply_penalty() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.loan;
    last lending.penalty;
BEGIN
    SELECT l.* INTO held FROM lending.loan AS l WHERE l.id = NEW.loan_id FOR UPDATE;
    SELECT p.* INTO last FROM lending.penalty AS p WHERE p.loan_id = NEW.loan_id
        ORDER BY p.number DESC LIMIT 1;
    IF NEW.number <> coalesce(last.number, 0) + 1
        OR NEW.total <> coalesce(last.total, 0) + NEW.amount
        OR (NEW.correction AND NEW.amount > 0) THEN
        RAISE EXCEPTION 'penalties follow each other' USING ERRCODE = 'WC003';
    END IF;
    -- No penalty after a stop, in a pause, twice for a day, above the bound or on a penalty.
    IF NOT NEW.correction AND (held.state NOT IN ('active', 'overdue', 'restructured')
        OR held.frozen OR held.penalty_stopped OR NEW.business_date <= held.paused_until
        OR NEW.business_date <= last.business_date OR NEW.amount < 0
        OR (NEW.amount > 0 AND NEW.total > NEW.cap) OR NEW.cap > NEW.base
        OR NEW.base > held.outstanding + held.interest_due) THEN
        RAISE EXCEPTION 'no such penalty' USING ERRCODE = 'WC003';
    END IF;
    UPDATE lending.loan SET penalty_due = held.penalty_due + NEW.amount WHERE id = NEW.loan_id;
    RETURN NEW;
END;
$$;
CREATE TRIGGER apply BEFORE INSERT ON lending.penalty
    FOR EACH ROW EXECUTE FUNCTION lending.apply_penalty();
ALTER TABLE lending.penalty ENABLE ALWAYS TRIGGER apply;

-- What `movement` still has to book: written by the database with the row that charges it.
CREATE TABLE lending.posting (
    loan_id text NOT NULL REFERENCES lending.loan (id),
    origin text NOT NULL CHECK (origin IN ('interest', 'fee', 'penalty')),
    number integer NOT NULL,
    account text NOT NULL CHECK (account IN ('income', 'charity')),
    amount bigint NOT NULL CHECK (amount <> 0),
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'done', 'failed')),
    cause_id uuid NOT NULL,
    PRIMARY KEY (loan_id, origin, number)
);
CREATE INDEX posting_open ON lending.posting (loan_id, origin, number) WHERE state = 'open';
SELECT kit.keep('lending.posting', 'state');

CREATE FUNCTION lending.post_accrual() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO lending.posting (loan_id, origin, number, account, amount)
    SELECT NEW.loan_id, v.origin, NEW.number, 'income', v.amount
    FROM (VALUES ('interest', NEW.posted), ('fee', NEW.costs)) AS v (origin, amount)
    WHERE v.amount <> 0;
    RETURN NULL;
END;
$$;
CREATE TRIGGER post AFTER INSERT ON lending.accrual
    FOR EACH ROW EXECUTE FUNCTION lending.post_accrual();
ALTER TABLE lending.accrual ENABLE ALWAYS TRIGGER post;

CREATE FUNCTION lending.post_penalty() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.amount <> 0 THEN
        INSERT INTO lending.posting (loan_id, origin, number, account, amount)
        VALUES (NEW.loan_id, 'penalty', NEW.number,
            CASE WHEN NEW.charity THEN 'charity' ELSE 'income' END, NEW.amount);
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER post AFTER INSERT ON lending.penalty
    FOR EACH ROW EXECUTE FUNCTION lending.post_penalty();
ALTER TABLE lending.penalty ENABLE ALWAYS TRIGGER post;

CREATE TABLE lending.reminder (
    loan_id text NOT NULL REFERENCES lending.loan (id),
    anchor date NOT NULL,
    step integer NOT NULL CHECK (step BETWEEN -90 AND 365),
    sent boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    PRIMARY KEY (loan_id, anchor, step)
);
CREATE INDEX reminder_open ON lending.reminder (loan_id, anchor, step) WHERE NOT sent;
SELECT kit.keep('lending.reminder', 'state');

CREATE TABLE lending.contact (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    loan_id text NOT NULL REFERENCES lending.loan (id),
    staff text NOT NULL CHECK (staff ~ '^stf_'),
    kind text NOT NULL CHECK (kind IN ('call', 'visit', 'message')),
    outcome text NOT NULL CHECK (outcome IN
        ('reached', 'silent', 'promised', 'declined', 'unreachable')),
    note_ref text CHECK (char_length(note_ref) <= 128),
    reason text NOT NULL CHECK (char_length(reason) <= 128),
    made_at timestamptz NOT NULL DEFAULT now(),
    cause_id uuid NOT NULL
);
CREATE INDEX contact_loan ON lending.contact (loan_id);
SELECT kit.keep('lending.contact', 'history');

CREATE TABLE lending.allowance (
    business_date date NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    total bigint NOT NULL CHECK (total >= 0),
    change bigint NOT NULL,
    lines jsonb NOT NULL,
    state text NOT NULL CHECK (state IN ('open', 'held', 'booked', 'superseded')),
    released_by text,
    second_by text,
    cause_id uuid NOT NULL,
    PRIMARY KEY (business_date, currency),
    CHECK (released_by <> second_by)
);
CREATE INDEX allowance_currency ON lending.allowance (currency, business_date);
CREATE INDEX allowance_open ON lending.allowance (business_date, currency) WHERE state = 'open';
SELECT kit.keep('lending.allowance', 'state');

CREATE FUNCTION lending.guard_allowance() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.business_date, NEW.currency, NEW.total, NEW.change, NEW.lines)
        IS DISTINCT FROM (OLD.business_date, OLD.currency, OLD.total, OLD.change, OLD.lines)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN
            (('held', 'open'), ('held', 'superseded'), ('open', 'booked')))
        OR (OLD.state = 'held' AND NEW.state = 'open'
            AND (NEW.released_by IS NULL OR NEW.second_by IS NULL)) THEN
        RAISE EXCEPTION 'a held change needs two persons' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON lending.allowance
    FOR EACH ROW EXECUTE FUNCTION lending.guard_allowance();
ALTER TABLE lending.allowance ENABLE ALWAYS TRIGGER guard;
