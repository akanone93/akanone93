-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Write-off and fraud (LND-093, LND-094): each is one row signed by two persons, and the
-- database does with it everything that follows.
ALTER TABLE lending.loan ADD COLUMN claim_remaining bigint NOT NULL DEFAULT 0
    CHECK (claim_remaining >= 0);

ALTER TABLE lending.posting DROP CONSTRAINT posting_origin_check;
ALTER TABLE lending.posting ADD CONSTRAINT posting_origin_check
    CHECK (origin IN ('interest', 'fee', 'penalty', 'writeoff'));

CREATE TABLE lending.writeoff (
    loan_id text PRIMARY KEY REFERENCES lending.loan (id),
    amount bigint NOT NULL CHECK (amount > 0),
    reason text NOT NULL CHECK (char_length(reason) <= 128),
    staff text NOT NULL CHECK (staff ~ '^stf_'),
    second_staff text NOT NULL CHECK (second_staff ~ '^stf_'),
    cause_id uuid NOT NULL,
    CHECK (staff <> second_staff)
);
SELECT kit.keep('lending.writeoff', 'history');

CREATE TABLE lending.fraud (
    loan_id text PRIMARY KEY REFERENCES lending.loan (id),
    reason text NOT NULL CHECK (char_length(reason) <= 128),
    staff text NOT NULL CHECK (staff ~ '^stf_'),
    second_staff text NOT NULL CHECK (second_staff ~ '^stf_'),
    cause_id uuid NOT NULL,
    CHECK (staff <> second_staff)
);
SELECT kit.keep('lending.fraud', 'history');

-- What a person paid on a loan that was not theirs, to go back where it came from.
CREATE TABLE lending.refund (
    movement_id text PRIMARY KEY REFERENCES lending.allocation (movement_id),
    loan_id text NOT NULL REFERENCES lending.loan (id),
    amount bigint NOT NULL CHECK (amount > 0),
    source_ref text NOT NULL,
    returned boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
CREATE INDEX refund_open ON lending.refund (movement_id) WHERE NOT returned;
SELECT kit.keep('lending.refund', 'state');

CREATE FUNCTION lending.apply_writeoff() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.loan;
    claim bigint;
BEGIN
    SELECT l.* INTO held FROM lending.loan AS l WHERE l.id = NEW.loan_id FOR UPDATE;
    claim := held.outstanding + held.interest_due + held.penalty_due + held.costs_due;
    IF held.state NOT IN ('active', 'overdue', 'restructured') OR NEW.amount <> claim THEN
        RAISE EXCEPTION 'only the whole claim of a running loan' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER apply BEFORE INSERT ON lending.writeoff
    FOR EACH ROW EXECUTE FUNCTION lending.apply_writeoff();
ALTER TABLE lending.writeoff ENABLE ALWAYS TRIGGER apply;

CREATE FUNCTION lending.follow_writeoff() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE lending.loan SET state = 'written_off', claim_remaining = NEW.amount,
        auto_state = CASE WHEN auto_state = 'on' THEN 'ending' ELSE auto_state END
    WHERE id = NEW.loan_id;
    INSERT INTO lending.posting (loan_id, origin, number, account, amount)
    VALUES (NEW.loan_id, 'writeoff', 1, 'income', NEW.amount);
    RETURN NULL;
END;
$$;
CREATE TRIGGER follow AFTER INSERT ON lending.writeoff
    FOR EACH ROW EXECUTE FUNCTION lending.follow_writeoff();
ALTER TABLE lending.writeoff ENABLE ALWAYS TRIGGER follow;

CREATE FUNCTION lending.follow_fraud() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.loan;
    claim bigint;
BEGIN
    SELECT l.* INTO held FROM lending.loan AS l WHERE l.id = NEW.loan_id FOR UPDATE;
    IF held.state NOT IN ('active', 'overdue', 'restructured', 'written_off') THEN
        RAISE EXCEPTION 'no such loan can be cancelled' USING ERRCODE = 'WC003';
    END IF;
    claim := held.outstanding + held.interest_due + held.penalty_due + held.costs_due;
    UPDATE lending.loan SET state = 'cancelled', outstanding = 0, interest_due = 0,
        penalty_due = 0, costs_due = 0, claim_remaining = 0,
        auto_state = CASE WHEN auto_state = 'on' THEN 'ending' ELSE auto_state END
    WHERE id = NEW.loan_id;
    -- A claim that was written off has left the books already.
    IF held.state <> 'written_off' AND claim > 0 THEN
        INSERT INTO lending.posting (loan_id, origin, number, account, amount)
        VALUES (NEW.loan_id, 'writeoff', 1, 'income', claim);
    END IF;
    INSERT INTO lending.refund (movement_id, loan_id, amount, source_ref)
    SELECT a.movement_id, a.loan_id, a.amount - a.excess, a.source_ref
    FROM lending.allocation AS a WHERE a.loan_id = NEW.loan_id AND a.amount > a.excess;
    RETURN NULL;
END;
$$;
CREATE TRIGGER follow AFTER INSERT ON lending.fraud
    FOR EACH ROW EXECUTE FUNCTION lending.follow_fraud();
ALTER TABLE lending.fraud ENABLE ALWAYS TRIGGER follow;

-- A written off loan is reached, and left, only through its signed row.
CREATE FUNCTION lending.guard_signed() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state <> OLD.state AND (
        (NEW.state = 'written_off'
            AND NOT EXISTS (SELECT 1 FROM lending.writeoff AS w WHERE w.loan_id = NEW.id))
        OR (OLD.state = 'written_off'
            AND NOT EXISTS (SELECT 1 FROM lending.fraud AS f WHERE f.loan_id = NEW.id))) THEN
        RAISE EXCEPTION 'two persons sign this' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER signed BEFORE UPDATE ON lending.loan
    FOR EACH ROW EXECUTE FUNCTION lending.guard_signed();
ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER signed;

-- A payment after a write-off is divided like any other and lessens the claim.
CREATE OR REPLACE FUNCTION lending.apply_allocation() RETURNS trigger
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
        OR held.state NOT IN
            ('active', 'overdue', 'restructured', 'repaid', 'cancelled', 'written_off')
        OR (held.state IN ('repaid', 'cancelled') AND NEW.excess <> NEW.amount) THEN
        RAISE EXCEPTION 'nothing can be paid so' USING ERRCODE = 'WC003';
    END IF;
    -- A part above what is owed breaks a check of the loan.
    IF NEW.excess < NEW.amount THEN
        UPDATE lending.loan SET costs_due = held.costs_due - NEW.costs,
            penalty_due = held.penalty_due - NEW.penalty,
            interest_due = held.interest_due - NEW.interest,
            outstanding = held.outstanding - NEW.principal,
            claim_remaining = CASE WHEN held.state = 'written_off'
                THEN greatest(held.claim_remaining - (NEW.amount - NEW.excess), 0)
                ELSE held.claim_remaining END
        WHERE id = NEW.loan_id;
    END IF;
    RETURN NEW;
END;
$$;
