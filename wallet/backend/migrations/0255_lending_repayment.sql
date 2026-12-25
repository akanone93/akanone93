-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Accruals, allocations and automatic debits (LND-060..066). Balances of a loan move only by
-- the triggers of these rows, under the lock of the loan. One allocation for a movement, one
-- accrual for a date, one debit for a slot and one open debit for a loan.

CREATE TABLE lending.accrual (
    loan_id text NOT NULL REFERENCES lending.loan (id),
    number integer NOT NULL,
    business_date date NOT NULL,
    correction boolean NOT NULL,
    base bigint NOT NULL CHECK (base >= 0),
    fraction numeric(39, 0) NOT NULL CHECK (fraction >= 0),
    posted bigint NOT NULL,
    costs bigint NOT NULL CHECK (costs >= 0),
    closes boolean NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (loan_id, number),
    CHECK (posted >= 0 OR correction)
);
CREATE UNIQUE INDEX accrual_one_a_date ON lending.accrual (loan_id, business_date)
    WHERE NOT correction;
SELECT kit.keep('lending.accrual', 'history');

CREATE FUNCTION lending.apply_accrual() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.loan;
BEGIN
    SELECT l.* INTO held FROM lending.loan AS l WHERE l.id = NEW.loan_id FOR UPDATE;
    IF held.state NOT IN ('active', 'overdue', 'restructured')
        OR (NOT NEW.correction AND NEW.business_date <= held.accrued_to) THEN
        RAISE EXCEPTION 'no interest for this day' USING ERRCODE = 'WC003';
    END IF;
    UPDATE lending.loan SET
        accrued_to = greatest(held.accrued_to, NEW.business_date),
        period_fraction = CASE WHEN NEW.closes THEN 0 ELSE NEW.fraction END,
        period_posted = CASE WHEN NEW.closes THEN 0 ELSE held.period_posted + NEW.posted END,
        interest_due = held.interest_due + NEW.posted,
        costs_due = held.costs_due + NEW.costs
    WHERE id = NEW.loan_id;
    RETURN NEW;
END;
$$;
CREATE TRIGGER apply BEFORE INSERT ON lending.accrual
    FOR EACH ROW EXECUTE FUNCTION lending.apply_accrual();
ALTER TABLE lending.accrual ENABLE ALWAYS TRIGGER apply;

CREATE TABLE lending.allocation (
    movement_id text PRIMARY KEY CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    loan_id text NOT NULL REFERENCES lending.loan (id),
    currency text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    costs bigint NOT NULL CHECK (costs >= 0),
    penalty bigint NOT NULL CHECK (penalty >= 0),
    interest bigint NOT NULL CHECK (interest >= 0),
    principal bigint NOT NULL CHECK (principal >= 0),
    excess bigint NOT NULL CHECK (excess >= 0),
    effective_date date NOT NULL,
    source_ref text NOT NULL,
    excess_returned boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    CHECK (costs + penalty + interest + principal + excess = amount)
);
CREATE INDEX allocation_loan ON lending.allocation (loan_id);
CREATE INDEX allocation_excess ON lending.allocation (movement_id)
    WHERE excess > 0 AND NOT excess_returned;
SELECT kit.keep('lending.allocation', 'state');

CREATE FUNCTION lending.apply_allocation() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.loan;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF to_jsonb(NEW) - 'excess_returned' <> to_jsonb(OLD) - 'excess_returned'
            OR (OLD.excess_returned AND NOT NEW.excess_returned) THEN
            RAISE EXCEPTION 'an allocation stays' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    SELECT l.* INTO held FROM lending.loan AS l WHERE l.id = NEW.loan_id FOR UPDATE;
    IF NEW.excess_returned OR held.currency <> NEW.currency
        OR held.state NOT IN ('active', 'overdue', 'restructured', 'repaid', 'cancelled')
        OR (held.state IN ('repaid', 'cancelled') AND NEW.excess <> NEW.amount) THEN
        RAISE EXCEPTION 'nothing can be paid so' USING ERRCODE = 'WC003';
    END IF;
    -- A part above what is owed breaks a check of the loan.
    IF NEW.excess < NEW.amount THEN
        UPDATE lending.loan SET costs_due = held.costs_due - NEW.costs,
            penalty_due = held.penalty_due - NEW.penalty,
            interest_due = held.interest_due - NEW.interest,
            outstanding = held.outstanding - NEW.principal
        WHERE id = NEW.loan_id;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER apply BEFORE INSERT OR UPDATE ON lending.allocation
    FOR EACH ROW EXECUTE FUNCTION lending.apply_allocation();
ALTER TABLE lending.allocation ENABLE ALWAYS TRIGGER apply;

CREATE TABLE lending.debit (
    loan_id text NOT NULL REFERENCES lending.loan (id),
    business_date date NOT NULL,
    slot integer NOT NULL CHECK (slot BETWEEN 0 AND 5),
    amount bigint NOT NULL CHECK (amount > 0),
    floor bigint NOT NULL CHECK (floor >= 0),
    state text NOT NULL CHECK (state IN ('sent', 'done', 'failed')),
    cause_id uuid NOT NULL,
    PRIMARY KEY (loan_id, business_date, slot)
);
CREATE UNIQUE INDEX debit_one_open ON lending.debit (loan_id) WHERE state = 'sent';
SELECT kit.keep('lending.debit', 'state');
